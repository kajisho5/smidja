//! Linux end-to-end benchmark. Both binaries use the same project and X server.
mod report;
mod soak;

use anyhow::{Context, Result, bail, ensure};
use report::{RUNS, Sample};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

const RATE: u32 = 48_000;

const PROJECT: &str = "mix.json";

struct Scenario {
    title: &'static str,
    tracks: usize,
    seconds: usize,
    plugins: Vec<PathBuf>,
    soak: Option<u64>,
}

impl Scenario {
    fn parse(args: &[std::ffi::OsString]) -> Result<Self> {
        let mut case = Self {
            title: "8 stereo tracks · 30 s",
            tracks: 8,
            seconds: 30,
            plugins: vec![],
            soak: None,
        };
        match args {
            [] => (),
            [kind] if kind == "standard" => (),
            [kind] if kind == "wide" => {
                case.title = "64 stereo tracks · 12 s";
                case.tracks = 64;
                case.seconds = 12;
            }
            [kind] if kind == "tracks128" || kind == "tracks256" => {
                (case.title, case.tracks) = if kind == "tracks128" {
                    ("128 stereo tracks · 12 s", 128)
                } else {
                    ("256 stereo tracks · 12 s", 256)
                };
                case.seconds = 12;
            }
            [kind, eq, comp] if kind == "fx" => {
                case.title = "8 stereo tracks × 4 CLAP inserts · 12 s";
                case.seconds = 12;
                case.plugins = vec![fs::canonicalize(eq)?, fs::canonicalize(comp)?];
            }
            [kind, time] if kind == "soak" => {
                let duration = time.to_str().context("invalid duration")?.parse()?;
                ensure!(
                    (100..=3600).contains(&duration) && duration % 10 == 0,
                    "soak seconds must be 100..3600 in steps of 10"
                );
                case.seconds = 65;
                case.soak = Some(duration);
            }
            _ => bail!(
                "expected standard, wide, tracks128, tracks256, fx EQ.clap COMP.clap or soak SECONDS"
            ),
        }
        Ok(case)
    }
}

fn project(reference: &Path, case: &Scenario) -> Result<Vec<f32>> {
    let mut create = Command::new(reference);
    create.args(["session-disk", PROJECT]);
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: RATE,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut sum = vec![0.0; RATE as usize * case.seconds * 2];
    let mut state = 91u32;
    // Keep even the worst-case sum below unity, with a power-of-two divisor.
    let divisor = 65536. * (case.tracks.max(64) / 64) as f32;
    for i in 0..case.tracks {
        let name = format!("track{i}.wav");
        let mut file = hound::WavWriter::create(&name, spec)?;
        // Distinct, deterministic noise. Powers of two keep the sum exact.
        for sample in &mut sum {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            let v = ((state >> 22) as i32 - 512) as f32 / divisor;
            file.write_sample(v)?;
            *sample += v;
        }
        file.finalize()?;
        create.arg(name);
    }
    ensure!(create.status()?.success(), "session-disk failed");
    if !case.plugins.is_empty() {
        insert_chain(reference, &case.plugins)?;
        let dry = sum;
        render(reference, &case.plugins)?;
        let mut output = hound::WavReader::open("output.wav")?;
        let wet: Vec<f32> = output.samples().collect::<Result<_, _>>()?;
        ensure!(
            wet.len() >= dry.len()
                && wet[..dry.len()] != dry
                && wet.iter().all(|x| x.is_finite())
                && wet.iter().any(|x| x.abs() > 0.001),
            "invalid reference FX render"
        );
        fs::remove_file("output.wav")?;
        return Ok(wet);
    }
    Ok(sum)
}

// Obtain real VOLUND product IDs, parameter values and hashes from the host.
// Replicate that exact four-slot chain across all tracks, with no bypasses.
fn insert_chain(exe: &Path, plugins: &[PathBuf]) -> Result<()> {
    let mut input = PROJECT.to_string();
    for (i, (param, value)) in [
        ("mid", "3"),
        ("threshold", "-52"),
        ("high", "-3"),
        ("threshold", "-58"),
    ]
    .iter()
    .enumerate()
    {
        let output = format!("insert{i}.json");
        let status = Command::new(exe)
            .args(["mix-chain", &input, &output, "track0", "add"])
            .arg(&plugins[i % 2])
            .args([param, value])
            .status()?;
        ensure!(status.success(), "FX insert {i} failed");
        input = output;
    }
    let mut doc: serde_json::Value = serde_json::from_slice(&fs::read(input)?)?;
    let nodes = doc["nodes"].as_array_mut().context("missing tracks")?;
    ensure!(nodes.len() == 8, "wrong track count");
    let chain = nodes[0]["after"].clone();
    ensure!(
        chain.as_array().is_some_and(|slots| slots.len() == 4),
        "missing FX"
    );
    for track in &mut nodes[1..] {
        track["after"] = chain.clone();
    }
    fs::write(PROJECT, serde_json::to_vec_pretty(&doc)?)?;
    Ok(())
}

fn render(exe: &Path, plugins: &[PathBuf]) -> Result<f64> {
    let start = Instant::now();
    let status = Command::new(exe)
        .args(["mix", PROJECT, "output.wav"])
        .args(plugins)
        .status()?;
    let ms = start.elapsed().as_secs_f64() * 1000.;
    ensure!(status.success(), "mix failed");
    Ok(ms)
}

fn export(exe: &Path, sum: &[f32], plugins: &[PathBuf]) -> Result<f64> {
    let ms = render(exe, plugins)?;
    let mut file = hound::WavReader::open("output.wav")?;
    let spec = file.spec();
    ensure!(
        spec.sample_rate == RATE && spec.channels == 2 && file.len() as usize == sum.len(),
        "unexpected output shape"
    );
    for (i, (actual, expected)) in file.samples::<f32>().zip(sum).enumerate() {
        ensure!(
            actual?.to_bits() == expected.to_bits(),
            "PCM differs at sample {i}"
        );
    }
    drop(file);
    fs::remove_file("output.wav")?;
    Ok(ms)
}

fn tool(program: &str, args: &[&str]) -> Result<Vec<u8>> {
    let out = Command::new(program).args(args).output()?;
    ensure!(
        out.status.success(),
        "{program} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(out.stdout)
}

// Read a single row crossing the orange playhead in the disk editor.
// Measuring window creation alone misses the cost of drawing the timeline.
fn cursor() -> Result<Option<usize>> {
    let row = tool(
        "import",
        &[
            "-silent",
            "-window",
            "root",
            "-crop",
            "1280x1+0+400",
            "-depth",
            "8",
            "rgb:-",
        ],
    )?;
    ensure!(row.len() == 1280 * 3, "expected 1280x900 Xvfb screen");
    Ok(row
        .as_chunks::<3>()
        .0
        .iter()
        .position(|p| *p == [255, 100, 65]))
}

fn ticks(pid: u32) -> Result<u64> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat"))?;
    // comm may contain spaces or ')'. The remaining fields start at #3.
    let mut fields = stat
        .rsplit_once(')')
        .context("missing comm")?
        .1
        .split_whitespace();
    let user: u64 = fields.nth(11).context("missing utime")?.parse()?;
    Ok(user + fields.next().context("missing stime")?.parse::<u64>()?)
}

fn usage(pid: u32, hz: f64, seconds: u64) -> Result<(f64, f64)> {
    let start = Instant::now();
    let t = ticks(pid)?;
    sleep(Duration::from_secs(seconds));
    let cpu = 100. * (ticks(pid)? - t) as f64 / hz / start.elapsed().as_secs_f64();
    let maps = fs::read_to_string(format!("/proc/{pid}/smaps_rollup"))?;
    let rss = maps
        .lines()
        .find_map(|s| s.strip_prefix("Rss:"))
        .and_then(|s| s.split_whitespace().next())
        .context("missing RSS")?
        .parse::<f64>()?;
    Ok((cpu, rss / 1024.))
}

struct Editor(Child);
impl Drop for Editor {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

fn open(exe: &Path, case: &Scenario) -> Result<(Editor, f64)> {
    open_editor(exe, case, false)
}

fn open_editor(exe: &Path, case: &Scenario, capture: bool) -> Result<(Editor, f64)> {
    let start = Instant::now();
    let mut command = Command::new(exe);
    if capture {
        command
            .env("SDL_AUDIODRIVER", "disk")
            .env("SDL_DISKAUDIOFILEIN", "in.f32")
            .env("SDL_DISKAUDIOFILE", "monitor.f32")
            .env("SDL_DISKAUDIODELAY", "10");
    }
    if case.soak.is_some() {
        command
            .env("SDL_AUDIODRIVER", "disk")
            .env("SDL_DISKAUDIOFILE", soak::FILE)
            .env("SDL_DISKAUDIODELAY", "10");
    }
    let mut editor = Editor(
        command
            .args(["studio", PROJECT])
            .args(&case.plugins)
            .stdin(Stdio::null())
            .spawn()?,
    );
    let pid = editor.0.id();
    while cursor()?.is_none() {
        ensure!(
            editor.0.try_wait()?.is_none(),
            "editor exited before drawing"
        );
        ensure!(start.elapsed().as_secs() < 20, "no playhead after 20s");
        sleep(Duration::from_millis(15));
    }
    let ready = start.elapsed().as_secs_f64() * 1000.;
    tool(
        "xdotool",
        &[
            "search",
            "--onlyvisible",
            "--pid",
            &pid.to_string(),
            "windowfocus",
        ],
    )?;
    sleep(Duration::from_millis(600));
    Ok((editor, ready))
}

fn measure(exe: &Path, hz: f64, sum: &[f32], case: &Scenario) -> Result<Sample> {
    let (editor, ready) = open(exe, case)?;
    let pid = editor.0.id();
    let (idle, idle_rss) = usage(pid, hz, 3)?;
    tool("xdotool", &["key", "space"])?;
    sleep(Duration::from_millis(600));
    let from = cursor()?.context("missing playhead at start")?;
    let (play, play_rss) = usage(pid, hz, 5)?;
    ensure!(cursor()?.is_some_and(|x| x > from + 80), "playhead stalled");
    stop(editor)?;
    Ok([
        ready,
        idle_rss,
        play_rss,
        idle,
        play,
        export(exe, sum, &case.plugins)?,
    ])
}

fn stop(editor: Editor) -> Result<()> {
    tool("xdotool", &["key", "space"])?;
    close(editor)
}

fn close(mut editor: Editor) -> Result<()> {
    tool("xdotool", &["key", "Escape"])?;
    let stop = Instant::now();
    loop {
        if let Some(status) = editor.0.try_wait()? {
            ensure!(status.success(), "editor failed to close");
            break;
        }
        ensure!(stop.elapsed().as_secs() < 5, "editor did not exit");
        sleep(Duration::from_millis(25));
    }
    Ok(())
}

fn saved_copy(editor: Editor) -> Result<serde_json::Value> {
    let copy = Path::new("mix-001.json");
    let start = Instant::now();
    while !copy.is_file() {
        ensure!(
            start.elapsed().as_secs() < 20,
            "edited session was not saved"
        );
        sleep(Duration::from_millis(50));
    }
    close(editor)?;
    let doc: serde_json::Value = serde_json::from_slice(&fs::read(copy)?)?;
    Ok(doc)
}

// Only exercise the virtual input. Manual runs must never open a real mic.
fn check_armed_recording(exe: &Path, case: &Scenario) -> Result<()> {
    ensure!(
        env::var("SDL_AUDIODRIVER").as_deref() == Ok("dummy"),
        "recording smoke test requires SDL dummy"
    );
    let original = fs::read(PROJECT)?;
    let before: serde_json::Value = serde_json::from_slice(&original)?;
    // Different samples on each of eight simulated inputs. Only pair 7/8 and input 2
    // should be stored. Unselected ones must not leak into either take.
    let frame: Vec<_> = (1..=8)
        .flat_map(|i| (i as f32 / 16.).to_ne_bytes())
        .collect();
    fs::write("in.f32", frame.repeat(5 * RATE as usize))?;
    let (editor, _) = open_editor(exe, case, true)?;
    tool(
        "xdotool",
        &[
            "key",
            "--delay",
            "110",
            "ctrl+g",
            "4",
            "Return",
            "ctrl+r",
            "ctrl+shift+4",
            "ctrl+j",
            "ctrl+g",
            "7",
            "Return",
            "ctrl+2",
            "ctrl+j",
            "ctrl+shift+j",
            "ctrl+End",
            "ctrl+i",
            "r",
        ],
    )?;
    sleep(Duration::from_millis(1400));
    tool("xdotool", &["key", "--delay", "150", "r", "z", "y", "s"])?;
    let doc = saved_copy(editor)?;
    let rows = doc["nodes"].as_array().context("missing recorded tracks")?;
    ensure!(
        rows.len() == case.tracks
            && rows
                .iter()
                .enumerate()
                .all(|(i, row)| i == 3 || i == 6 || row == &before["nodes"][i]),
        "armed recording changed other tracks"
    );
    for (i, pair) in [(3, [7, 8]), (6, [2, 2])] {
        let lanes = rows[i]["arrangement"]["lanes"]
            .as_array()
            .context("no recorded lanes")?;
        ensure!(
            lanes.len() == 2
                && lanes[1]["clips"][0]["frames"]
                    .as_u64()
                    .is_some_and(|n| n > 0)
                && rows[i]["arrangement"]["clips"][0] == lanes[1]["clips"][0],
            "missing recorded comp or backup"
        );
        let clip = &lanes[1]["clips"][0];
        let hash = clip["asset"]["sha256"]
            .as_str()
            .context("missing recording hash")?;
        let mut wav = hound::WavReader::open(format!("asset-{hash}.wav"))?;
        ensure!(
            wav.spec().channels == 2 && Some(wav.duration() as u64) == clip["frames"].as_u64(),
            "unexpected recording format or length"
        );
        for (side, v) in wav.samples::<f32>().enumerate() {
            ensure!(
                v? == pair[side % 2] as f32 / 16.,
                "recorded wrong input on track {}",
                i + 1
            );
        }
    }
    ensure!(
        rows[3]["arrangement"]["clips"][0]["frames"]
            == rows[6]["arrangement"]["clips"][0]["frames"],
        "input lengths diverged"
    );
    ensure!(
        fs::read(PROJECT)? == original,
        "recording changed original session"
    );
    println!(
        "Verified virtual recording from stereo 7/8 and mono 2 on armed tracks 4 and 7, undo, redo and save"
    );
    Ok(())
}

// This is outside the timing windows. Only the candidate has track navigation.
fn check_last_track(exe: &Path, case: &Scenario) -> Result<()> {
    let (editor, _) = open(exe, case)?;
    let original = fs::read(PROJECT)?;
    tool(
        "xdotool",
        &[
            "key",
            "--delay",
            "80",
            "ctrl+g",
            "9",
            "9",
            "9",
            "Return",
            "9",
            "8",
            "BackSpace",
            "9",
            "Return",
            "m",
            "ctrl+g",
            "1",
            "Escape",
            "ctrl+End",
            "Down",
            "z",
            "y",
            "s",
        ],
    )?;
    let doc = saved_copy(editor)?;
    let rows = doc["nodes"].as_array().context("missing tracks")?;
    ensure!(
        rows.len() == case.tracks
            && rows[..rows.len() - 1].iter().all(|n| n["level"] == 1.)
            && rows[rows.len() - 1]["level"] == 0.95,
        "wrong track or level after edit"
    );
    ensure!(
        rows.iter()
            .enumerate()
            .all(|(i, n)| n["arrangement"]["mute"].as_bool().unwrap_or(false) == (i == 98)),
        "jump to track 99 muted the wrong track"
    );
    ensure!(
        fs::read(PROJECT)? == original,
        "edit changed original session"
    );
    println!("Verified edit and save at track {}", case.tracks);
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [base, head, dest, options @ ..] = args.as_slice() else {
        bail!("performance BASE_EXE HEAD_EXE OUTPUT_DIR")
    };
    let case = Scenario::parse(options)?;
    let binaries = [fs::canonicalize(base)?, fs::canonicalize(head)?];
    fs::create_dir_all(dest)?;
    let dest = fs::canonicalize(dest)?;
    let hz: f64 = String::from_utf8(tool("getconf", &["CLK_TCK"])?)?
        .trim()
        .parse()?;
    ensure!(hz > 0., "invalid clock rate");
    let scratch = tempfile::tempdir()?;
    env::set_current_dir(scratch.path())?;
    let sum = project(&binaries[0], &case)?;
    if let Some(seconds) = case.soak {
        return soak::run(&binaries[1], hz, &case, &sum, seconds, &dest);
    }
    if case.tracks == 8
        && case.plugins.is_empty()
        && env::var("SDL_AUDIODRIVER").as_deref() == Ok("dummy")
    {
        check_armed_recording(&binaries[1], &case)?;
    }
    if case.tracks > 64 {
        check_last_track(&binaries[1], &case)?;
    }
    let mut rounds = [[[0.; 6]; 2]; RUNS];
    for exe in &binaries {
        export(exe, &sum, &case.plugins).context("warm-up export")?;
    }
    for (i, pair) in rounds.iter_mut().enumerate() {
        for j in [i % 2, 1 - i % 2] {
            let sample = measure(&binaries[j], hz, &sum, &case)
                .with_context(|| format!("round {} binary {j}", i + 1))?;
            println!("round {} binary {j} {sample:?}", i + 1);
            pair[j] = sample;
        }
    }
    report::write(
        &dest,
        case.title,
        &rounds.map(|r| r[0]),
        &rounds.map(|r| r[1]),
    )
}
