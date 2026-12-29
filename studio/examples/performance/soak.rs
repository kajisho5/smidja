//! Capture the actual SDL output, including loop boundaries and any dropouts.
use super::*;
use serde::Serialize;
use std::io::{BufReader, Read};

pub(super) const FILE: &str = "playback.f32";
const PERIOD: u64 = 10;
#[derive(Serialize)]
struct Point {
    elapsed_s: f64,
    cpu_percent: f64,
    rss_mib: f64,
    cursor_x: usize,
}

// SDL writes silence while paused. Ignore only leading/trailing silence.
// Once a frame differs, anything but uninterrupted silence is a failure.
fn verify(input: impl Read, expected: &[f32]) -> Result<u64> {
    let mut reader = BufReader::with_capacity(128 * 1024, input);
    let mut frames = 0u64;
    let mut trailing = 0;
    let mut data = [0; 8];
    let mut count = 0;
    loop {
        let n = reader.read(&mut data[count..])?;
        if n == 0 {
            ensure!(count == 0, "truncated SDL frame");
            break;
        }
        count += n;
        if count < 8 {
            continue;
        }
        count = 0;
        if frames == 0 && data == [0; 8] {
            continue;
        }
        let index = 2 * (frames as usize % (expected.len() / 2));
        if trailing > 0
            || data[..4] != expected[index].to_le_bytes()
            || data[4..] != expected[index + 1].to_le_bytes()
        {
            ensure!(
                data == [0; 8],
                "SDL PCM mismatch or dropout at frame {frames}"
            );
            // Allow driver padding on close, but not a silent final second.
            trailing += 1;
            ensure!(trailing < RATE, "audio ended before the editor stopped");
        } else {
            frames += 1;
        }
    }
    ensure!(frames > 0, "SDL capture is silent");
    Ok(frames)
}

fn median(mut v: [f64; 3]) -> f64 {
    v.sort_by(f64::total_cmp);
    v[1]
}

fn drift(series: &[Point], field: fn(&Point) -> f64) -> f64 {
    let end = series.len() - 3;
    median(std::array::from_fn(|i| field(&series[end + i])))
        - median(std::array::from_fn(|i| field(&series[1 + i])))
}

pub(super) fn run(
    exe: &Path,
    hz: f64,
    case: &Scenario,
    sum: &[f32],
    seconds: u64,
    dest: &Path,
) -> Result<()> {
    let (editor, _) = open(exe, case)?;
    tool("xdotool", &["key", "l", "space"])?;
    let start = Instant::now();
    let mut points = Vec::new();
    let mut last = None;
    for _ in 0..seconds / PERIOD {
        let (cpu_percent, rss_mib) = usage(editor.0.id(), hz, PERIOD)?;
        let cursor_x = cursor()?.context("playhead missing during soak")?;
        let elapsed_s = start.elapsed().as_secs_f64();
        let point = Point {
            elapsed_s,
            cpu_percent,
            rss_mib,
            cursor_x,
        };
        println!("{}", serde_json::to_string(&point)?);
        points.push(point);
        fs::write(
            dest.join("timeline.json"),
            serde_json::to_vec_pretty(&points)?,
        )?;
        ensure!(
            last != Some(cursor_x),
            "playhead stalled at {elapsed_s:.1}s"
        );
        last = Some(cursor_x);
    }
    stop(editor)?;
    let verified = verify(fs::File::open(FILE)?, sum);
    let rise = drift(&points, |p| p.rss_mib);
    let cpu = drift(&points, |p| p.cpu_percent);
    let audio_s = verified.as_ref().copied().unwrap_or_default() as f64 / RATE as f64;
    let speed = audio_s / points.last().unwrap().elapsed_s;
    let ok = (0.90..=1.20).contains(&speed) && rise <= 16. && cpu <= 5.;
    let summary = format!(
        "## Continuous disk playback · {}\n\n8 tracks · 65 s loop · {seconds} s test · SDL disk\n\n| Metric | Result | Limit |\n|---|---:|---:|\n| RSS growth | {rise:+.2} MiB | +16 MiB |\n| CPU growth | {cpu:+.2} pp | +5 pp |\n| Verified audio / elapsed | {speed:.3} | 0.90–1.20 |\n\nVerified audio duration {audio_s:.2} s. See timeline.json for samples.\n",
        if ok { "OK" } else { "FAIL" }
    );
    println!("{summary}");
    fs::write(dest.join("summary.md"), summary)?;
    verified?;
    ensure!(ok, "soak exceeded the playback or resource budget");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checks_wrap_and_only_allows_silence_outside_playback() {
        let block = [0.5f32, -0.25, 0.125, 0.25];
        let bytes: Vec<_> = block.iter().flat_map(|s| s.to_le_bytes()).collect();
        let mut audio = vec![0; 8];
        audio.extend(&bytes);
        audio.extend(&bytes);
        audio.extend([0; 8]);
        assert_eq!(verify(audio.as_slice(), &block).unwrap(), 4);
        assert!(verify(&audio[..audio.len() - 1], &block).is_err());
        let mut silent_end = audio.clone();
        silent_end.extend(vec![0; RATE as usize * 8]);
        assert!(verify(silent_end.as_slice(), &block).is_err());
        audio[16..24].fill(0);
        assert!(verify(audio.as_slice(), &block).is_err());
        assert!(verify(&[0u8; 24][..], &block).is_err());
    }
    #[test]
    fn drift_ignores_startup_and_isolated_spikes() {
        let points: Vec<_> = [300., 10., 20., 10., 11., 12., 13., 35., 35., 30.]
            .into_iter()
            .map(|rss_mib| Point {
                rss_mib,
                elapsed_s: 0.,
                cpu_percent: 0.,
                cursor_x: 0,
            })
            .collect();
        assert_eq!(drift(&points, |p| p.rss_mib), 25.);
    }
}
