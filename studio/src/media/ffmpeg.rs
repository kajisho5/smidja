//! No paths or filter strings from the project cross this boundary.
use super::{Engine, Frame, RATE};
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs::File,
    io::{BufReader, BufWriter, Read, Seek, Write},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub(super) struct Ffmpeg;

// File-backed streams avoid blocking on full pipes. No user filenames are passed to FFmpeg.
fn run(args: &[&str], input: Stdio, limit: u64) -> Result<File> {
    let mut output = tempfile::tempfile()?;
    let mut child = Command::new("ffmpeg")
        .args(args)
        .stdin(input)
        .stdout(output.try_clone()?)
        .stderr(Stdio::null())
        .spawn()
        .context("start ffmpeg")?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "ffmpeg exited with {status}");
            break;
        }
        if start.elapsed() > Duration::from_secs(30) || output.metadata()?.len() > limit {
            let _ = child.kill();
            child.wait()?;
            bail!("ffmpeg exceeded time or output limit");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    ensure!(
        output.metadata()?.len() <= limit,
        "unexpected ffmpeg output length"
    );
    output.rewind()?;
    Ok(output)
}
impl Engine for Ffmpeg {
    fn id(&self) -> &'static str {
        "ffmpeg"
    }
    fn version(&self) -> Result<String> {
        let mut version = String::new();
        run(&["-version"], Stdio::null(), 65536)?.read_to_string(&mut version)?;
        let line = version.lines().next().context("empty ffmpeg version")?;
        ensure!(
            line.starts_with("ffmpeg version ") && line.len() <= 1024,
            "unexpected ffmpeg version"
        );
        Ok(line.to_owned())
    }
    fn gain(&self, selected: &mut [Frame], amplitude: f32) -> Result<()> {
        let mut raw = tempfile::tempfile()?;
        {
            let mut buf = BufWriter::new(&mut raw);
            for v in selected.iter().flatten() {
                buf.write_all(&v.to_le_bytes())?;
            }
            buf.flush()?;
        }
        raw.rewind()?;
        let bytes = selected.len() as u64 * 8;
        let result = run(
            &[
                "-nostdin",
                "-v",
                "error",
                "-f",
                "f32le",
                "-ar",
                &RATE.to_string(),
                "-ac",
                "2",
                "-i",
                "pipe:0",
                "-af",
                &format!("volume={amplitude}:precision=float"),
                "-f",
                "f32le",
                "pipe:1",
            ],
            raw.into(),
            bytes,
        )?;
        ensure!(result.metadata()?.len() == bytes, "short ffmpeg output");
        let mut reader = BufReader::new(result);
        for v in selected.iter_mut().flatten() {
            let mut b = [0; 4];
            reader.read_exact(&mut b)?;
            *v = f32::from_le_bytes(b);
        }
        Ok(())
    }
}

// Used only for explicit local imports. Do not give a demuxer a filename,
// playlist, network protocol or a path supplied by the session.
pub(super) fn import(data: &[u8]) -> Result<Vec<Frame>> {
    let mut f = tempfile::tempfile()?;
    f.write_all(data)?;
    f.rewind()?;
    let limit = (crate::audio::MAX_FRAMES * 8) as u64;
    let mut out = run(
        &[
            "-nostdin",
            "-v",
            "error",
            "-xerror",
            "-protocol_whitelist",
            "pipe",
            "-format_whitelist",
            "wav,flac,ogg,mp3",
            "-i",
            "pipe:0",
            "-map",
            "0:a:0",
            "-ac",
            "2",
            "-ar",
            "48000",
            "-f",
            "f32le",
            "pipe:1",
        ],
        f.into(),
        limit,
    )?;
    let mut buf = vec![];
    out.read_to_end(&mut buf)?;
    ensure!(
        !buf.is_empty() && buf.len().is_multiple_of(8),
        "empty or invalid audio"
    );
    buf.as_chunks::<8>()
        .0
        .iter()
        .map(|b| {
            let p = [
                f32::from_le_bytes(b[..4].try_into()?),
                f32::from_le_bytes(b[4..].try_into()?),
            ];
            ensure!(p.iter().all(|x| x.is_finite()), "nonfinite audio");
            Ok(p)
        })
        .collect()
}

/// A local video export backend. All paths used by the encoder are fixed
/// inside a private directory. Preserve the rendered stereo PCM verbatim.
pub(crate) fn video(
    src: &std::path::Path,
    out: &std::path::Path,
    layout: &str,
    captions: &str,
    plugins: &[&str],
) -> Result<()> {
    use crate::{mix::Mix, project};
    use std::{fs, path::Path};
    ensure!(
        !out.try_exists()?
            && out
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("mkv")),
        "choose a new .mkv file"
    );
    let (w, h, width, height, n) = match layout {
        "landscape" => (1280, 720, 800, 360, 2),
        "portrait" => (720, 1280, 400, 640, 4),
        _ => bail!("choose landscape or portrait"),
    };
    let parent = out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let dir = tempfile::tempdir_in(parent)?;
    if captions != "-" {
        let data = project::read_file(Path::new(captions), 1024 * 1024)?;
        std::str::from_utf8(&data)?;
        fs::write(dir.path().join("captions.srt"), data)?;
    }
    Mix::read(src)?.export(src, &dir.path().join("mix.wav"), plugins)?;
    let filter = format!(
        "[0:a]asetnsamples=n=1600:p=1,showwaves=s={width}x{height}:n={n}:mode=cline:colors=0x88e2bc|0xffb182:split_channels=1:draw=full,settb=1/30,setpts=N,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color=black,format=yuv420p[v]"
    );
    let mut cmd = Command::new("ffmpeg");
    cmd.current_dir(dir.path()).args([
        "-nostdin", "-v", "error", "-n", "-f", "wav", "-i", "mix.wav",
    ]);
    if captions != "-" {
        cmd.args([
            "-f",
            "srt",
            "-i",
            "captions.srt",
            "-map",
            "1:s:0",
            "-c:s",
            "srt",
            "-disposition:s:0",
            "default",
        ]);
    }
    let status = cmd
        .args([
            "-filter_complex",
            &filter,
            "-map",
            "[v]",
            "-map",
            "0:a:0",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "18",
            "-c:a",
            "copy",
            "video.mkv",
        ])
        .status()?;
    ensure!(status.success(), "waveform video export failed");
    fs::hard_link(dir.path().join("video.mkv"), out)?;
    Ok(())
}

/// One picture track, placed on a 30 fps grid. The media file must be
/// selected separately, never resolved from a project or edit list.
pub(crate) fn track(
    src: &std::path::Path,
    out: &std::path::Path,
    movie: &std::path::Path,
    edits: &std::path::Path,
    plugins: &[&str],
) -> Result<()> {
    use crate::{mix::Mix, project};
    use std::{fmt::Write as _, path::Path};
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct List {
        layout: String,
        clips: Vec<Cut>,
    }
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Cut {
        at: usize,
        offset: usize,
        frames: usize,
    }
    let list: List = serde_json::from_slice(&project::read_file(edits, 16384)?)?;
    ensure!(
        !out.try_exists()? && out.extension().is_some_and(|e| e == "mkv"),
        "choose a new MKV"
    );
    ensure!(
        (1..=32).contains(&list.clips.len()),
        "use 1..32 video clips"
    );
    let (w, h) = match list.layout.as_str() {
        "landscape" => (1280, 720),
        "portrait" => (720, 1280),
        _ => bail!("choose landscape or portrait"),
    };
    let mut cursor = 0;
    for c in &list.clips {
        ensure!(
            c.frames > 0
                && c.at >= cursor
                && c.at.saturating_add(c.frames) <= 324000
                && c.offset.saturating_add(c.frames) <= 324000,
            "bad video cut or overlap"
        );
        cursor = c.at + c.frames;
    }
    ensure!(
        movie.symlink_metadata()?.is_file(),
        "choose a local MKV or MP4"
    );
    let format = match movie.extension().and_then(|e| e.to_str()) {
        Some("mkv") => "matroska",
        Some("mp4") => "mov",
        _ => bail!("expected MKV or MP4"),
    };
    let parent = out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let dir = tempfile::tempdir_in(parent)?;
    let audio = dir.path().join("mix.wav");
    Mix::read(src)?.export(src, &audio, plugins)?;
    let duration = (hound::WavReader::open(&audio)?.duration() as usize).div_ceil(1600);
    ensure!(cursor <= duration, "video extends past master");
    let mut filter = format!(
        "color=c=black:s={w}x{h}:r=30,trim=end_frame={duration}[b0];[1:v:0]setpts=PTS-STARTPTS,fps=30,scale={w}:{h}:force_original_aspect_ratio=decrease:force_divisible_by=2,setsar=1,split={}",
        list.clips.len()
    );
    for i in 0..list.clips.len() {
        write!(filter, "[s{i}]")?;
    }
    for (i, c) in list.clips.iter().enumerate() {
        write!(
            filter,
            ";[s{i}]trim=start_frame={}:end_frame={},setpts=PTS-STARTPTS+{}/(30*TB)[c{i}];[b{i}][c{i}]overlay=(W-w)/2:(H-h)/2:eof_action=pass:repeatlast=0:enable='between(n,{},{})'[b{}]",
            c.offset,
            c.offset + c.frames,
            c.at,
            c.at,
            c.at + c.frames - 1,
            i + 1
        )?;
    }
    let status = Command::new("ffmpeg")
        .current_dir(dir.path())
        .args([
            "-nostdin",
            "-v",
            "error",
            "-n",
            "-f",
            "wav",
            "-i",
            "mix.wav",
            "-protocol_whitelist",
            "file",
            "-f",
            format,
            "-i",
        ])
        .arg(movie.canonicalize()?)
        .args([
            "-filter_complex",
            &filter,
            "-map",
            &format!("[b{}]", list.clips.len()),
            "-map",
            "0:a:0",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "18",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "copy",
            "track.mkv",
        ])
        .status()?;
    ensure!(status.success(), "video track export failed");
    std::fs::hard_link(dir.path().join("track.mkv"), out)?;
    Ok(())
}
