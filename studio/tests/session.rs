//! Each command opens the project from disk in a fresh process.
use hound::{SampleFormat, WavSpec, WavWriter};
use serde_json::Value;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::TempDir;

fn input(path: &Path, n: usize, edge: bool) {
    let mut w = WavWriter::create(
        path,
        WavSpec {
            channels: 2,
            sample_rate: 48000,
            bits_per_sample: 24,
            sample_format: SampleFormat::Int,
        },
    )
    .unwrap();
    for i in 0..n {
        let value: i32 = if edge && i == n - 1 { 1_000_000 } else { 0 };
        w.write_sample(value).unwrap();
        w.write_sample(-value).unwrap();
    }
    w.finalize().unwrap();
}

struct Lab {
    dir: TempDir,
}
impl Lab {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        input(&dir.path().join("a.wav"), 1025, false);
        input(&dir.path().join("b.wav"), 1025, true);
        Self { dir }
    }
    fn run(&self, args: &[&str], ok: bool) -> Output {
        let o = Command::new(env!("CARGO_BIN_EXE_smidja"))
            .args(args)
            .current_dir(self.dir.path())
            .output()
            .unwrap();
        assert_eq!(
            o.status.success(),
            ok,
            "{args:?} {} {}",
            String::from_utf8_lossy(&o.stderr),
            String::from_utf8_lossy(&o.stdout)
        );
        o
    }
    fn file(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }
    fn json(&self, args: &[&str], ok: bool) -> Value {
        serde_json::from_slice(&self.run(args, ok).stdout).unwrap()
    }
}

#[test]
fn compare_rejects_an_outside_frame() {
    let l = Lab::new();
    let diff = l.json(&["compare", "a.wav", "b.wav", "0", "1024"], false);
    assert_eq!(diff["first_outside"], 1024);
    assert_eq!(diff["different_frames"], 1);
    l.run(&["compare", "a.wav", "b.wav", "1024", "1025"], true);
    l.run(&["compare", "a.wav", "b.wav", "1025", "1024"], false);
}

#[test]
fn compare_rejects_bad_inputs() {
    let l = Lab::new();
    input(&l.file("short.wav"), 1024, true);
    l.run(&["compare", "a.wav", "short.wav"], false);
    fs::write(l.file("broken.wav"), b"not audio").unwrap();
    l.run(&["compare", "a.wav", "broken.wav"], false);
}

fn root() -> PathBuf {
    PathBuf::from(env::var_os("VOLUND_ROOT").expect("set VOLUND_ROOT to trusted build"))
}
fn gain() -> String {
    root()
        .join("examples/plain-gain/build/Plain Gain.clap")
        .display()
        .to_string()
}
fn blade() -> String {
    root()
        .join("examples/first-blade/build/First Blade.clap")
        .display()
        .to_string()
}

#[test]
#[ignore = "requires locally built VOLUND"]
fn revisions_and_protected_ranges() {
    let l = Lab::new();
    let g = &gain();
    l.run(&["new", "song", g, "a.wav", "a.wav", "a.wav"], true);
    assert_eq!(
        l.json(&["info", "song"], true)["media_sha256"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    l.run(&["render", "song", g, "base.wav"], true);
    l.run(&["replace", "song", "0", g, "2", "b.wav"], true);
    l.run(&["render", "song", g, "reply.wav"], true);
    let d = l.json(&["compare", "base.wav", "reply.wav", "1025", "2050"], true);
    assert_eq!(d["different_frames"], 1);
    assert_eq!(d["first_difference"], 2049);
    l.run(&["gain", "song", "1", g, "-6"], true);
    l.run(&["render", "song", g, "down.wav"], true);
    l.run(&["compare", "reply.wav", "down.wav"], false);
    l.run(&["restore", "song", "2", "1"], true);
    l.run(&["render", "song", g, "undo.wav"], true);
    l.run(&["compare", "reply.wav", "undo.wav"], true);
    l.run(&["restore", "song", "3", "2"], true);
    l.run(&["render", "song", g, "redo.wav"], true);
    l.run(&["compare", "down.wav", "redo.wav"], true);
    l.run(&["render", "song", g, "original.wav", "0"], true);
    l.run(&["compare", "base.wav", "original.wav"], true);
}

#[test]
#[ignore = "requires locally built VOLUND"]
fn invalid_changes_leave_no_output() {
    let l = Lab::new();
    let g = &gain();
    l.run(&["new", "song", g, "a.wav", "missing.wav"], false);
    assert!(!l.file("song").exists());
    l.run(&["new", "song", g, "a.wav"], true);
    let manifest = l.file("song/song.json");
    let old = fs::read(&manifest).unwrap();
    l.run(&["gain", "song", "1", g, "-6"], false);
    l.run(&["gain", "song", "0", g, "NaN"], false);
    l.run(&["restore", "song", "0", "1"], false);
    l.run(&["new", "song", g, "b.wav"], false);
    l.run(&["render", "song", &blade(), "bad.wav"], false);
    l.run(&["render", "song", g, "b.wav"], false);
    assert_eq!(fs::read(&manifest).unwrap(), old);
    let mut doc: Value = serde_json::from_slice(&old).unwrap();
    let asset = l.file(&format!(
        "song/asset-{}.wav",
        doc["media_sha256"][0].as_str().unwrap()
    ));
    doc["snapshots"][0]["bytes"][0] = 255.into();
    fs::write(&manifest, serde_json::to_vec(&doc).unwrap()).unwrap();
    l.run(&["render", "song", g, "bad.wav"], false);
    fs::write(&manifest, old).unwrap();
    fs::copy(l.file("b.wav"), asset).unwrap();
    l.run(&["render", "song", g, "bad.wav"], false);
    assert!(!l.file("bad.wav").exists());
}

fn reference(l: &Lab, example: &str, params: &[&str], file: &str) {
    let result = Command::new(root().join("target/release/volund"))
        .current_dir(root().join("examples").join(example))
        .args(["listen", "--input"])
        .arg(l.file("b.wav"))
        .arg("--out")
        .arg(l.file("reference"))
        .arg("--json")
        .arg("--set")
        .args(params)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stdout)
    );
    l.run(&["compare", "reference/b.wav", file], true);
}

#[test]
#[ignore = "requires locally built VOLUND"]
fn direct_gain_matches_volund() {
    let l = Lab::new();
    let g = &gain();
    l.run(&["new", "song", g, "b.wav"], true);
    l.run(&["gain", "song", "0", g, "-6"], true);
    l.run(&["render", "song", g, "edited.wav"], true);
    reference(&l, "plain-gain", &["gain=-6"], "edited.wav");
}

#[test]
#[ignore = "requires locally built VOLUND"]
fn blade_filter_tail_extends_beyond_the_clip() {
    let l = Lab::new();
    let g = &blade();
    l.run(&["new", "song", g, "a.wav"], true);
    for (parent, key, value) in [
        ("0", "drive", "22"),
        ("1", "tone", "5600"),
        ("2", "output", "-15"),
        ("3", "shape", "Hard"),
    ] {
        l.run(&["param", "song", parent, g, key, value], true);
    }
    l.run(&["render", "song", g, "base.wav"], true);
    let saved = fs::read(l.file("song/song.json")).unwrap();
    let err = l.run(&["replace", "song", "4", g, "1", "b.wav"], false);
    assert!(String::from_utf8_lossy(&err.stderr).contains("1025"));
    assert_eq!(saved, fs::read(l.file("song/song.json")).unwrap());
    assert_eq!(fs::read_dir(l.file("song")).unwrap().count(), 2);
    l.run(&["replace", "song", "4", g, "1", "b.wav", "4800"], true);
    l.run(&["render", "song", g, "edited.wav"], true);
    let d = l.json(&["compare", "base.wav", "edited.wav", "0", "1025"], false);
    assert_eq!(d["first_outside"], 1025);
    reference(
        &l,
        "first-blade",
        &["drive=22", "tone=5600", "volund.output=-15", "shape=Hard"],
        "edited.wav",
    );
    l.run(&["restore", "song", "5", "4"], true);
    l.run(&["render", "song", g, "undo.wav"], true);
    l.run(&["compare", "base.wav", "undo.wav"], true);
}

#[test]
#[ignore = "requires locally built VOLUND"]
fn non_aligned_blocks_and_mid_tail_start() {
    let l = Lab::new();
    for (name, g) in [("gain", gain()), ("blade", blade())] {
        l.run(&["new", name, &g, "b.wav", "a.wav"], true);
        let full = format!("{name}.wav");
        let short = format!("{name}-short.wav");
        let part = format!("{name}-part.wav");
        l.run(&["render", name, &g, &full], true);
        l.run(&["render", name, &g, &short, "0", "127"], true);
        l.run(&["compare", &full, &short], true);
        l.run(
            &["render", name, &g, &part, "0", "63", "1025", "1071"],
            true,
        );
        let read = |file: &str| {
            hound::WavReader::open(l.file(file))
                .unwrap()
                .samples::<f32>()
                .map(|x| x.unwrap().to_bits())
                .collect::<Vec<_>>()
        };
        let actual = read(&part);
        assert_eq!(actual, read(&full)[2050..2142]);
        if name == "blade" {
            assert!(actual.iter().any(|x| f32::from_bits(*x) != 0.));
        }
        l.run(&["render", name, &g, "invalid.wav", "0", "0"], false);
        assert!(!l.file("invalid.wav").exists());
    }
}

fn late() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/late")
}

#[test]
#[ignore = "requires VOLUND and forged fixtures/late"]
fn compensation_preserves_direct_and_echo() {
    let l = Lab::new();
    let p = late().join("build/SMIDJA Late.clap");
    let g = p.to_str().unwrap();
    l.run(&["new", "song", g, "b.wav"], true);
    l.run(&["render", "song", g, "full.wav", "0", "127"], true);
    let read = |file: &str| {
        hound::WavReader::open(l.file(file))
            .unwrap()
            .samples::<f32>()
            .map(|x| x.unwrap())
            .collect::<Vec<_>>()
    };
    let full = read("full.wav");
    assert_eq!(full.len(), 2 * (1025 + 12000));
    let expected = 1_000_000.0 / 8_388_608.0;
    for (i, frame) in full.as_chunks::<2>().0.iter().copied().enumerate() {
        let v = match i {
            1024 => expected,
            13024 => expected * 0.25,
            _ => 0.0,
        };
        assert_eq!(frame, [v, -v], "at {i}");
    }
    l.run(
        &["render", "song", g, "tail.wav", "0", "63", "13000", "13025"],
        true,
    );
    assert_eq!(read("tail.wav"), full[26000..]);
    let r = Command::new(root().join("target/release/volund"))
        .current_dir(late())
        .args(["listen", "--input"])
        .arg(l.file("b.wav"))
        .arg("--out")
        .arg(l.file("ref"))
        .arg("--json")
        .output()
        .unwrap();
    assert!(r.status.success());
    l.run(&["compare", "ref/b.wav", "full.wav"], true);
}

fn fixture(name: &str, product: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("fixtures/{name}/build/SMIDJA {product}.clap"))
        .display()
        .to_string()
}
fn samples(path: PathBuf) -> Vec<f32> {
    hound::WavReader::open(path)
        .unwrap()
        .into_samples()
        .collect::<Result<_, _>>()
        .unwrap()
}

#[test]
#[ignore = "requires VOLUND and forged fixtures/late"]
fn compensated_bus_send_and_pinned_revision() {
    let l = Lab::new();
    let g = &gain();
    let late = &fixture("late", "Late");
    l.run(&["new", "dry", g, "b.wav"], true);
    l.run(&["new", "wet", late, "b.wav"], true);
    l.run(&["mix-new", "mix.json", "dry", "wet"], true);
    let file = l.file("mix.json");
    let mut m: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    m["nodes"][0]["sends"] = serde_json::json!([{"to":"return","level":0.5}]);
    m["nodes"][1]["output"] = "return".into();
    m["nodes"].as_array_mut().unwrap().push(serde_json::json!({"id":"return","source":"bus","level":0.5,"output":"master","sends":[],"sidechain":null}));
    fs::write(&file, m.to_string()).unwrap();
    l.run(&["mix", "mix.json", "mix.wav", g], false);
    l.run(&["mix", "mix.json", "mix.wav", g, late], true);
    let frames = samples(l.file("mix.wav"));
    let x = 1_000_000. / 8388608.;
    assert_eq!(frames.len(), 13025 * 2);
    assert_eq!(&frames[2048..2050], &[x * 1.75, -x * 1.75]);
    assert_eq!(frames[13024 * 2], x * 0.125);
    assert_eq!(frames.iter().filter(|&&v| v != 0.).count(), 4);
    l.run(&["gain", "dry", "0", g, "-6"], true);
    assert_eq!(fs::read(&file).unwrap(), m.to_string().as_bytes());
    m["nodes"].as_array_mut().unwrap().reverse();
    fs::write(&file, m.to_string()).unwrap();
    l.run(&["mix", "mix.json", "again.wav", late, g], true);
    assert_eq!(
        fs::read(l.file("mix.wav")).unwrap(),
        fs::read(l.file("again.wav")).unwrap()
    );
    m["nodes"][2]["source"]["track"]["revision"] = 1.into();
    fs::write(&file, m.to_string()).unwrap();
    l.run(&["mix", "mix.json", "updated.wav", g, late], true);
    let d = l.json(&["compare", "mix.wav", "updated.wav", "1024", "1025"], true);
    assert_eq!(d["different_frames"], 1);
    m["nodes"][2]["source"]["track"]["project"] = 0.into();
    fs::write(&file, m.to_string()).unwrap();
    l.run(&["mix", "mix.json", "bad.wav", g, late], false);
    assert!(!l.file("bad.wav").exists());
}

#[test]
#[ignore = "requires forged fixtures/late and fixtures/duck"]
fn compensated_sidechain_respects_track_offsets_and_never_leaks() {
    let l = Lab::new();
    let duck = &fixture("duck", "Duck");
    let late = &fixture("late", "Late");
    l.run(&["new", "key", late, "b.wav"], true);
    l.run(&["new", "main", duck, "b.wav"], true);
    l.run(&["mix-new", "mix.json", "main", "key"], true);
    let file = l.file("mix.json");
    let mut m: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    m["nodes"][0]["sidechain"] = "key".into();
    m["nodes"][1]["output"] = Value::Null;
    m["nodes"][1]["source"]["track"]["start"] = 31.into();
    let x = 1_000_000f32 / 8388608.;
    for (start, out, want) in [(31, "sync.wav", x / (1. + 4. * x)), (32, "miss.wav", x)] {
        m["nodes"][0]["source"]["track"]["start"] = start.into();
        fs::write(&file, m.to_string()).unwrap();
        l.run(&["mix", "mix.json", out, duck, late], true);
        let frames = samples(l.file(out));
        assert_eq!(frames.len(), (1025 + start) * 2);
        assert_eq!(frames.iter().filter(|&&v| v != 0.).count(), 2);
        assert!((frames[frames.len() - 2] - want).abs() < 1e-7);
    }
}

#[cfg(feature = "desktop")]
#[test]
#[ignore = "requires VOLUND, desktop build"]
fn native_screens_leave_real_mix_unchanged() {
    let l = Lab::new();
    let g = &gain();
    l.run(&["new", "dry", g, "b.wav"], true);
    l.run(&["mix-new", "mix.json", "dry"], true);
    let saved = fs::read(l.file("mix.json")).unwrap();
    l.run(&["mix", "mix.json", "a-out.wav", g], true);
    let mut screens = std::collections::HashSet::new();
    for view in ["Timeline", "Console", "Wire"] {
        let png = format!("{view}.png");
        let args = ["snapshot", "mix.json", view, &png, g];
        l.run(&args, true);
        l.run(&args, false);
        let data = fs::read(l.file(&png)).unwrap();
        assert!(data.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(screens.insert(data));
    }
    assert_eq!(saved, fs::read(l.file("mix.json")).unwrap());
    l.run(&["mix", "mix.json", "b-out.wav", g], true);
    l.run(&["compare", "a-out.wav", "b-out.wav"], true);
}

#[test]
fn media_replay_guards_source_reference_and_plan() {
    let l = Lab::new();
    let original = fs::read(l.file("b.wav")).unwrap();
    let args = [
        "media-gain",
        "native",
        "b.wav",
        "take",
        "1024",
        "1025",
        "0.5",
    ];
    let receipt = l.json(&args, true);
    assert_eq!(receipt["plan"]["gain"]["start"], 1024);
    assert_eq!(samples(l.file("take/take.wav"))[2048], 500000. / 8388608.);
    l.run(&args, false);
    assert_eq!(original, fs::read(l.file("b.wav")).unwrap());
    for (engine, start, end, gain) in [
        ("unknown", "0", "1", "1"),
        ("native", "1", "0", "1"),
        ("native", "0", "1026", "1"),
        ("native", "0", "1", "NaN"),
    ] {
        l.run(
            &["media-gain", engine, "b.wav", "bad", start, end, gain],
            false,
        );
    }
    l.run(&["media-replay", "native", "a.wav", "take", "bad"], false);
    let replay = ["media-replay", "native", "b.wav", "take", "bad"];
    let mut changed = receipt.clone();
    changed["plan"]["gain"]["amplitude"] = 0.25.into();
    fs::write(l.file("take/receipt.json"), changed.to_string()).unwrap();
    let err = l.run(&replay, false);
    assert!(String::from_utf8_lossy(&err.stderr).contains("changed PCM"));
    fs::write(l.file("take/receipt.json"), receipt.to_string()).unwrap();
    fs::copy(l.file("a.wav"), l.file("take/take.wav")).unwrap();
    l.run(&replay, false);
    assert!(!l.file("bad").exists());
}

#[test]
#[ignore = "requires FFmpeg and VOLUND Plain Gain"]
fn swap_media_engine_then_adopt_and_restore_take() {
    let l = Lab::new();
    let g = &gain();
    let original = fs::read(l.file("b.wav")).unwrap();
    let ff = l.json(
        &["media-gain", "ffmpeg", "b.wav", "ff", "101", "1025", "0.5"],
        true,
    );
    let output = Command::new(env!("CARGO_BIN_EXE_smidja"))
        .current_dir(l.dir.path())
        .env("PATH", "")
        .args(["media-replay", "native", "b.wav", "ff", "rust"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let built_in: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(ff["plan"], built_in["plan"]);
    assert_eq!(ff["output_pcm_sha256"], built_in["output_pcm_sha256"]);
    assert_ne!(ff["engine"], built_in["engine"]);
    l.run(&["compare", "ff/take.wav", "rust/take.wav"], true);
    l.run(&["new", "song", g, "b.wav"], true);
    l.run(&["mix-new", "mix.json", "song"], true);
    let routes = fs::read(l.file("mix.json")).unwrap();
    l.run(&["render", "song", g, "before.wav"], true);
    l.run(&["replace", "song", "0", g, "1", "rust/take.wav"], true);
    l.run(&["render", "song", g, "after.wav"], true);
    let diff = l.json(&["compare", "before.wav", "after.wav", "101", "1025"], true);
    assert_eq!(diff["different_frames"], 1);
    l.run(&["restore", "song", "1", "0"], true);
    l.run(&["render", "song", g, "restored.wav"], true);
    l.run(&["compare", "before.wav", "restored.wav"], true);
    assert_eq!(original, fs::read(l.file("b.wav")).unwrap());
    assert_eq!(routes, fs::read(l.file("mix.json")).unwrap());
}

#[cfg(feature = "desktop")]
#[test]
#[ignore = "requires VOLUND, forged fixtures and dummy SDL audio"]
fn realtime_clap_matches_offline_before_monitor_limit() {
    assert_eq!(env::var("SDL_AUDIODRIVER").as_deref(), Ok("dummy"));
    let l = Lab::new();
    for (name, plugin) in [
        ("gain", gain()),
        ("blade", blade()),
        ("late", fixture("late", "Late")),
    ] {
        l.run(&["new", name, &plugin, "b.wav"], true);
        let rev = if name == "gain" {
            l.run(&["gain", name, "0", &plugin, "-6"], true);
            "1"
        } else {
            "0"
        };
        let live = format!("{name}-live.wav");
        let bounced = format!("{name}-bounce.wav");
        let report = l.json(&["live", name, &plugin, rev, &live], true);
        assert!(report["blocks"].as_u64().unwrap() > 2);
        if name == "late" {
            assert_eq!(report["timing"]["latency_frames"], 137);
            assert_eq!(report["frames"], 13025);
        }
        l.run(&["render", name, &plugin, &bounced, rev], true);
        l.run(&["compare", &live, &bounced], true);
        l.run(&["live", name, &plugin, rev, &live], false);
    }
}

#[cfg(feature = "desktop")]
#[test]
#[ignore = "requires desktop, dummy SDL audio, VOLUND and both fixtures"]
fn live_graph_matches_offline_for_offset_bus_send_and_key() {
    assert_eq!(env::var("SDL_AUDIODRIVER").as_deref(), Ok("dummy"));
    let l = Lab::new();
    let g = &gain();
    let late = &fixture("late", "Late");
    let duck = &fixture("duck", "Duck");
    for (name, effect) in [("key", late), ("dry", g), ("lead", duck)] {
        l.run(&["new", name, effect, "b.wav"], true);
    }
    l.run(&["mix-new", "mix.json", "lead", "dry", "key"], true);
    let file = l.file("mix.json");
    let mut mix: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    mix["nodes"][0]["sidechain"] = "aux".into();
    mix["nodes"][1]["sends"] = serde_json::json!([{"to":"aux","level":0.25}]);
    mix["nodes"][2]["output"] = "aux".into();
    mix["nodes"][2]["source"]["track"]["start"] = 31.into();
    mix["nodes"].as_array_mut().unwrap().push(serde_json::json!({"id":"aux","source":"bus","level":0.5,"output":"master","sends":[],"sidechain":null}));
    for (offset, label) in [(31, "hit"), (32, "miss"), (1300, "after")] {
        mix["nodes"][0]["source"]["track"]["start"] = offset.into();
        fs::write(&file, mix.to_string()).unwrap();
        let bounced = format!("{label}.wav");
        let live = format!("{label}-live.wav");
        l.run(&["mix", "mix.json", &bounced, g, duck, late], true);
        let stats = l.json(&["live-mix", "mix.json", &live, late, g, duck], true);
        assert_eq!(stats["frames"], 13056);
        l.run(&["compare", &live, &bounced], true);
        assert_eq!(fs::read(&file).unwrap(), mix.to_string().as_bytes());
    }
    mix["nodes"][2]["sidechain"] = "dry".into();
    fs::write(&file, mix.to_string()).unwrap();
    l.run(&["live-mix", "mix.json", "bad.wav", g, duck, late], false);
    assert!(!l.file("bad.wav").exists());
}

#[test]
fn align_recording_keeps_original_and_rejects_bad_calibration() {
    let l = Lab::new();
    let dir = l.file("recording");
    fs::create_dir(&dir).unwrap();
    input(&dir.join("take.wav"), 1162, true);
    let original = fs::read(dir.join("take.wav")).unwrap();
    let receipt = dir.join("receipt.json");
    let mut info = serde_json::json!({"source":"test-in","rate":48000,"requested_frames":1162,"recorded_frames":1162,"end_reason":"complete","input_stalls":[]});
    fs::write(&receipt, info.to_string()).unwrap();
    let mut p = l.json(&["calibrate", "b.wav", "recording", "profile.json"], true);
    assert_eq!(p["delay_frames"], 137);
    let aligned = l.json(
        &["align-recording", "recording", "profile.json", "aligned"],
        true,
    );
    assert_eq!(aligned["frames"], 1025);
    assert_eq!(
        samples(l.file("aligned/take.wav"))[2048],
        1000000. / 8388608.
    );
    assert_eq!(fs::read(dir.join("take.wav")).unwrap(), original);
    l.run(
        &["align-recording", "aligned", "profile.json", "twice"],
        false,
    );
    l.run(&["calibrate", "a.wav", "recording", "bad.json"], false);
    let args = ["align-recording", "recording", "profile.json", "bad"];
    info["input_stalls"] = serde_json::json!([{"before_frame":100,"wait_ms":123}]);
    fs::write(&receipt, info.to_string()).unwrap();
    l.run(&args, false);
    info["input_stalls"] = serde_json::json!([]);
    info["source"] = "other".into();
    fs::write(&receipt, info.to_string()).unwrap();
    l.run(&args, false);
    p["source"] = "other".into();
    p["delay_frames"] = 138.into();
    fs::write(l.file("profile.json"), p.to_string()).unwrap();
    l.run(&args, false);
    assert!(!l.file("bad").exists());
    assert!(!l.file("bad.json").exists());
}

#[test]
fn calibration_pulse_is_unique_and_low_level() {
    let l = Lab::new();
    l.run(&["calibration-pulse", "pulse.wav"], true);
    let pulse = samples(l.file("pulse.wav"));
    assert_eq!(pulse.len(), 96000);
    assert_eq!(pulse[24_000..24_002], [0.125; 2]);
    assert_eq!(pulse.iter().filter(|&&v| v != 0.).count(), 2);
}

#[test]
fn level_copy_preserves_routes_and_source_and_never_overwrites() {
    let l = Lab::new();
    let m = serde_json::json!({"version":1,"nodes":[
        {"id":"wet","source":{"track":{"project":42,"revision":3,"start":737}},"level":1.0,"output":"master","sends":[{"to":"bus","level":0.5}],"sidechain":null},
        {"id":"bus","source":"bus","level":1.0,"output":"master","sends":[],"sidechain":null}]});
    fs::write(l.file("mix.json"), m.to_string()).unwrap();
    let args = ["mix-level", "mix.json", "changed.json", "bus", "0.25"];
    l.run(&args, true);
    l.run(&args, false);
    assert_eq!(
        fs::read(l.file("mix.json")).unwrap(),
        m.to_string().as_bytes()
    );
    let mut want = m;
    want["nodes"][1]["level"] = 0.25.into();
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(l.file("changed.json")).unwrap()).unwrap(),
        want
    );
    for (id, level) in [
        ("wet", "-1"),
        ("bus", "4.1"),
        ("other", "0"),
        ("wet", "nan"),
    ] {
        l.run(&["mix-level", "mix.json", "bad.json", id, level], false);
    }
    assert!(!l.file("bad.json").exists());
}

fn instrument(slug: &str, name: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("plugins/{slug}/build/SMIDJA {name}.clap"))
        .display()
        .to_string()
}

#[test]
#[ignore = "requires VOLUND, compressor and EQ"]
fn swap_changes_only_insert_and_original_recalls_exact_state() {
    let l = Lab::new();
    let gain = &gain();
    let comp = &instrument("compressor", "Compressor");
    let eq = &instrument("eq", "EQ");
    l.run(&["new", "voice", gain, "b.wav"], true);
    l.run(&["gain", "voice", "0", gain, "-3"], true);
    l.run(&["mix-new", "mix.json", "voice"], true);
    let saved = fs::read(l.file("voice/song.json")).unwrap();
    l.run(&["mix", "mix.json", "before.wav", gain], true);
    l.run(
        &[
            "mix-insert",
            "mix.json",
            "comp.json",
            "voice",
            comp,
            "threshold",
            "-48",
            "attack",
            "0.1",
        ],
        true,
    );
    l.run(&["mix", "comp.json", "wrong.wav", gain], false);
    l.run(&["mix", "comp.json", "comp.wav", comp], true);
    let peak = samples(l.file("comp.wav"))[2048];
    assert!(peak > 0. && peak < 1_000_000. / 8388608.);
    l.run(
        &[
            "mix-insert",
            "comp.json",
            "eq.json",
            "voice",
            eq,
            "mid",
            "9",
            "frequency",
            "1600",
            "q",
            "2",
        ],
        true,
    );
    l.run(&["mix", "eq.json", "eq.wav", eq], true);
    assert!(
        samples(l.file("eq.wav"))[2050..]
            .iter()
            .any(|v| v.abs() > 0.00001)
    );
    l.run(
        &[
            "mix-insert",
            "eq.json",
            "again.json",
            "voice",
            eq,
            "mid",
            "-5",
        ],
        true,
    );
    let m: Value = serde_json::from_slice(&fs::read(l.file("again.json")).unwrap()).unwrap();
    assert_eq!(m["nodes"][0]["insert"]["values"]["frequency"], 1600.);
    l.run(
        &[
            "mix-insert",
            "again.json",
            "reset.json",
            "voice",
            "original",
        ],
        true,
    );
    l.run(&["mix", "reset.json", "reset.wav", gain], true);
    assert_eq!(
        fs::read(l.file("before.wav")).unwrap(),
        fs::read(l.file("reset.wav")).unwrap()
    );
    assert_eq!(fs::read(l.file("voice/song.json")).unwrap(), saved);
    assert_eq!(
        fs::read(l.file("mix.json")).unwrap(),
        fs::read(l.file("reset.json")).unwrap()
    );
    for (param, value) in [("q", "0"), ("mid", "19"), ("low", "NaN"), ("missing", "0")] {
        l.run(
            &[
                "mix-insert",
                "mix.json",
                "bad.json",
                "voice",
                eq,
                param,
                value,
            ],
            false,
        );
    }
    assert!(!l.file("bad.json").exists());
}

#[test]
#[ignore = "requires VOLUND, duck and both SMIDJA inserts"]
fn replacement_preserves_key_and_rejects_incompatible_ports() {
    let l = Lab::new();
    let g = &gain();
    let duck = &fixture("duck", "Duck");
    let comp = &instrument("compressor", "Compressor");
    let eq = &instrument("eq", "EQ");
    l.run(&["new", "voice", duck, "b.wav"], true);
    l.run(&["new", "key", g, "a.wav"], true);
    l.run(&["mix-new", "mix.json", "voice", "key"], true);
    let path = l.file("mix.json");
    let mut m: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    m["nodes"][0]["sidechain"] = "key".into();
    m["nodes"][1]["output"] = Value::Null;
    fs::write(&path, m.to_string()).unwrap();
    l.run(&["mix-insert", "mix.json", "bad.json", "voice", eq], false);
    assert!(!l.file("bad.json").exists());
    l.run(
        &[
            "mix-insert",
            "mix.json",
            "comp.json",
            "voice",
            comp,
            "threshold",
            "-50",
            "attack",
            "0.1",
        ],
        true,
    );
    l.run(&["mix", "comp.json", "keyed.wav", g, comp], true);
    assert_eq!(samples(l.file("keyed.wav"))[2048], 1_000_000. / 8388608.);
    assert_eq!(fs::read(path).unwrap(), m.to_string().as_bytes());
}

#[test]
#[ignore = "requires gain, compressor, EQ and delayed fixture"]
fn serial_chain_reorders_repeated_processors_and_restores_song() {
    let l = Lab::new();
    let gain = &gain();
    let comp = &instrument("compressor", "Compressor");
    let eq = &instrument("eq", "EQ");
    let echo = &fixture("late", "Late");
    l.run(&["new", "voice", gain, "b.wav"], true);
    l.run(&["mix-new", "mix.json", "voice"], true);
    let edit = |src: &str, dst: &str, args: &[&str], ok| {
        let mut c = vec!["mix-chain", src, dst, "voice"];
        c.extend_from_slice(args);
        l.run(&c, ok);
    };
    edit(
        "mix.json",
        "a.json",
        &["add", comp, "threshold", "-40", "attack", "0.1"],
        true,
    );
    edit("a.json", "b.json", &["add", eq, "mid", "10"], true);
    edit(
        "b.json",
        "c.json",
        &["set", "3", eq, "frequency", "2100"],
        true,
    );
    edit("c.json", "d.json", &["move", "3", "2"], true);
    for (mix, wav) in [("c.json", "c.wav"), ("d.json", "d.wav")] {
        l.run(&["mix", mix, wav, comp, eq, gain], true);
    }
    assert_ne!(samples(l.file("c.wav")), samples(l.file("d.wav")));
    for args in [
        &["move", "1", "2"][..],
        &["remove", "0"],
        &["set", "4", eq],
        &["set", "2", eq, "q", "0"],
    ] {
        edit("d.json", "bad.json", args, false);
        assert!(!l.file("bad.json").exists());
    }
    edit("d.json", "e.json", &["add", echo], true);
    edit("e.json", "f.json", &["add", echo], true);
    edit("f.json", "g.json", &["add", eq, "low", "-4"], true);
    l.run(&["mix", "g.json", "missing.wav", comp, eq, gain], false);
    l.run(&["mix", "g.json", "ref.wav", comp, eq, gain, echo], true);
    #[cfg(feature = "desktop")]
    {
        l.run(
            &[
                "snapshot",
                "g.json",
                "FX:voice:6",
                "rack.png",
                comp,
                eq,
                gain,
                echo,
            ],
            true,
        );
        l.run(
            &["seek-check", "g.json", "26301", comp, eq, gain, echo],
            true,
        );
        l.run(
            &["live-mix", "g.json", "live.wav", comp, eq, gain, echo],
            true,
        );
        assert_eq!(samples(l.file("ref.wav")), samples(l.file("live.wav")));
    }
    edit("g.json", "h.json", &["remove", "6"], true);
    edit("h.json", "i.json", &["clear"], true);
    assert_eq!(
        fs::read(l.file("mix.json")).unwrap(),
        fs::read(l.file("i.json")).unwrap()
    );
}

#[test]
#[ignore = "requires VOLUND, late, compressor and EQ"]
fn bus_chain_preserves_direct_send_nested_returns_and_key() {
    let l = Lab::new();
    let (gain, eq, comp, late) = (
        &gain(),
        &instrument("eq", "EQ"),
        &instrument("compressor", "Compressor"),
        &fixture("late", "Late"),
    );
    l.run(&["new", "pulse", gain, "b.wav"], true);
    l.run(&["new", "voice", comp, "b.wav"], true);
    l.run(&["mix-new", "base.json", "pulse", "voice"], true);
    let mut m: Value = serde_json::from_slice(&fs::read(l.file("base.json")).unwrap()).unwrap();
    m["nodes"][0]["sends"] = serde_json::json!([{"to":"aux","level":0.5}]);
    m["nodes"][1]["sidechain"] = "aux".into();
    for (id, to) in [("aux", "return"), ("return", "master")] {
        m["nodes"].as_array_mut().unwrap().push(serde_json::json!({"id":id,"source":"bus","level":1.0,"output":to,"sends":[],"sidechain":null}));
    }
    fs::write(l.file("mix.json"), m.to_string()).unwrap();
    l.run(
        &["mix-chain", "mix.json", "a.json", "aux", "add", late],
        true,
    );
    l.run(
        &[
            "mix-chain",
            "a.json",
            "b.json",
            "return",
            "add",
            eq,
            "mid",
            "8",
        ],
        true,
    );
    l.run(
        &["mix-chain", "b.json", "c.json", "return", "add", late],
        true,
    );
    l.run(&["mix", "c.json", "out.wav", gain, eq, late, comp], true);
    let data = samples(l.file("out.wav"));
    assert_eq!(data.len(), (1025 + 4800 + 24000 + 24000) * 2);
    assert!(data[..2048].iter().all(|x| *x == 0.));
    assert!(data[2048] > 0.2);
    assert!(data[2 * (1024 + 12000)] > 0.);
    #[cfg(feature = "desktop")]
    {
        l.run(
            &[
                "snapshot",
                "c.json",
                "FX:return:2",
                "bus.png",
                gain,
                eq,
                late,
                comp,
            ],
            true,
        );
        l.run(
            &["live-mix", "c.json", "live.wav", gain, eq, late, comp],
            true,
        );
        assert_eq!(data, samples(l.file("live.wav")));
        l.run(&["seek-check", "c.json", "888", gain, eq, late, comp], true);
    }
    l.run(&["mix-chain", "a.json", "back.json", "aux", "clear"], true);
    let restored: Value = serde_json::from_slice(&fs::read(l.file("back.json")).unwrap()).unwrap();
    assert_eq!(restored, m);
}

#[test]
#[ignore = "requires late, EQ and compressor"]
fn bypass_skips_plugin_latency_and_keeps_slot_settings() {
    let l = Lab::new();
    let late = &fixture("late", "Late");
    let eq = &instrument("eq", "EQ");
    let comp = &instrument("compressor", "Compressor");
    l.run(&["new", "dry", late, "b.wav"], true);
    l.run(&["mix-new", "m.json", "dry"], true);
    let edit = |src: &str, dst: &str, args: &[&str]| {
        let mut cmd = vec!["mix-chain", src, dst, "dry"];
        cmd.extend_from_slice(args);
        l.run(&cmd, true);
    };
    edit("m.json", "d.json", &["bypass", "1", "on"]);
    l.run(&["mix", "d.json", "dry.wav"], true);
    assert_eq!(samples(l.file("dry.wav")).len(), 2050);
    edit("d.json", "e.json", &["add", eq, "high", "5"]);
    edit("e.json", "c.json", &["add", comp, "threshold", "-32"]);
    edit("c.json", "f.json", &["bypass", "2", "on"]);
    edit("f.json", "g.json", &["move", "2", "3"]);
    l.run(&["mix", "g.json", "noeq.wav", comp], true);
    edit("g.json", "h.json", &["bypass", "3", "off"]);
    edit("h.json", "i.json", &["move", "3", "2"]);
    assert_eq!(
        fs::read(l.file("c.json")).unwrap(),
        fs::read(l.file("i.json")).unwrap()
    );
    #[cfg(feature = "desktop")]
    {
        l.run(&["live-mix", "g.json", "live.wav", comp], true);
        assert_eq!(samples(l.file("noeq.wav")), samples(l.file("live.wav")));
    }
}

#[test]
#[ignore = "requires VOLUND and EQ"]
fn automation_follows_slot_and_rejects_invalid_edits() {
    let l = Lab::new();
    let eq = &instrument("eq", "EQ");
    l.run(&["new", "dry", eq, "b.wav"], true);
    l.run(&["mix-new", "m.json", "dry"], true);
    l.run(&["mix-chain", "m.json", "a.json", "dry", "add", eq], true);
    let edit = |src: &str, dst: &str, op: &[&str], ok| {
        let mut cmd = vec!["mix-auto", src, dst, "dry"];
        cmd.extend_from_slice(op);
        l.run(&cmd, ok);
    };
    for op in [
        &["trim", "set", "10", "nan"][..],
        &["2.low", "set", "15", "20"],
        &["2.low", "remove", "117"],
        &["1.low", "set", "7", "1"],
        &["3.low", "set", "14", "3"],
        &["trim", "set", "99999999", "1"],
    ] {
        edit("a.json", "bad.json", op, false);
    }
    assert!(!l.file("bad.json").exists());
    edit("a.json", "b.json", &["2.low", "set", "111", "-6"], true);
    edit("b.json", "c.json", &["2.low", "set", "111", "6"], true);
    l.run(&["mix-chain", "c.json", "d.json", "dry", "add", eq], true);
    l.run(
        &["mix-chain", "d.json", "e.json", "dry", "move", "2", "3"],
        true,
    );
    let m: Value = serde_json::from_slice(&fs::read(l.file("e.json")).unwrap()).unwrap();
    assert_eq!(
        m["nodes"][0]["after"][1]["automation"]["low"],
        serde_json::json!([{"frame":111,"value":6.0}])
    );
    edit("c.json", "f.json", &["2.low", "remove", "111"], true);
    assert_eq!(
        fs::read(l.file("a.json")).unwrap(),
        fs::read(l.file("f.json")).unwrap()
    );
}

#[test]
fn local_audio_round_trip_and_non_destructive_edits() {
    let l = Lab::new();
    l.run(&["session", "mix.json", "b.wav", "a.wav"], true);
    l.run(&["session", "mix.json", "b.wav"], false);
    fs::remove_file(l.file("b.wav")).unwrap();
    l.run(&["mix", "mix.json", "original.wav"], true);
    l.run(
        &[
            "mix-edit",
            "mix.json",
            "split.json",
            "b",
            "split",
            "1",
            "500",
        ],
        true,
    );
    l.run(&["mix", "split.json", "same.wav"], true);
    l.run(&["compare", "original.wav", "same.wav"], true);
    for args in [
        &["move", "2", "499"][..],
        &["split", "1", "500"],
        &["trim", "1", "10", "501"],
        &["move", "1", "18446744073709551615"],
        &["pan", "NaN"],
        &["mute", "maybe"],
    ] {
        let mut cmd = vec!["mix-edit", "split.json", "bad.json", "b"];
        cmd.extend_from_slice(args);
        l.run(&cmd, false);
        assert!(!l.file("bad.json").exists());
    }
    l.run(
        &[
            "mix-edit",
            "split.json",
            "move.json",
            "b",
            "move",
            "2",
            "2000",
        ],
        true,
    );
    l.run(
        &[
            "mix-edit",
            "move.json",
            "trim.json",
            "b",
            "trim",
            "2",
            "2500",
            "2525",
        ],
        true,
    );
    l.run(
        &[
            "mix-edit",
            "trim.json",
            "repeat.json",
            "b",
            "duplicate",
            "2",
        ],
        true,
    );
    l.run(
        &["mix-edit", "repeat.json", "pan.json", "b", "pan", "-1"],
        true,
    );
    l.run(&["mix", "pan.json", "pan.wav"], true);
    let mut reader = hound::WavReader::open(l.file("pan.wav")).unwrap();
    assert_eq!(reader.duration(), 2550);
    for (i, s) in reader.samples::<f32>().enumerate() {
        assert_eq!(
            s.unwrap(),
            if i == 2524 * 2 || i == 2549 * 2 {
                1_000_000. / 8388608.
            } else {
                0.
            }
        );
    }
    l.run(
        &["mix-edit", "pan.json", "mono.json", "b", "delete", "3"],
        true,
    );
    l.run(
        &["mix-edit", "mono.json", "muted.json", "b", "mute", "on"],
        true,
    );
    l.run(&["mix", "muted.json", "silent.wav"], true);
    let mut silent = hound::WavReader::open(l.file("silent.wav")).unwrap();
    assert_eq!(silent.duration(), 2525);
    assert!(silent.samples::<f32>().all(|v| v.unwrap() == 0.));
    l.run(
        &["mix-edit", "repeat.json", "reset.json", "b", "reset"],
        true,
    );
    l.run(&["mix", "reset.json", "reset.wav"], true);
    l.run(&["compare", "original.wav", "reset.wav"], true);
    #[cfg(feature = "desktop")]
    l.run(&["seek-check", "pan.json", "2501"], true);
    let mix: Value = serde_json::from_slice(&fs::read(l.file("mix.json")).unwrap()).unwrap();
    let sha = mix["nodes"][0]["source"]["audio"]["sha256"]
        .as_str()
        .unwrap();
    fs::copy(l.file("a.wav"), l.file(&format!("asset-{sha}.wav"))).unwrap();
    l.run(&["mix", "mix.json", "bad.wav"], false);
    assert!(!l.file("bad.wav").exists());
}
#[test]
#[ignore = "requires VOLUND Plain Gain"]
fn pinned_project_clip_edits_preserve_original_and_routing() {
    let l = Lab::new();
    let gain = &gain();
    l.run(&["new", "dry", gain, "a.wav", "b.wav"], true);
    l.run(&["mix-new", "mix.json", "dry"], true);
    let before = fs::read(l.file("dry/song.json")).unwrap();
    l.run(
        &[
            "mix-edit",
            "mix.json",
            "copy.json",
            "dry",
            "move",
            "2",
            "2000",
        ],
        true,
    );
    l.run(&["mix", "copy.json", "long.wav", gain], true);
    let mut result = hound::WavReader::open(l.file("long.wav")).unwrap();
    // Plain Gain advertises another 100 ms of tail after the last clip.
    assert_eq!(result.duration(), 3025 + 4800);
    let nonzero: Vec<_> = result
        .samples::<f32>()
        .enumerate()
        .filter_map(|(i, s)| (s.unwrap() != 0.).then_some(i))
        .collect();
    assert_eq!(nonzero, [3024 * 2, 3024 * 2 + 1]);
    l.run(
        &["mix-edit", "copy.json", "restored.json", "dry", "reset"],
        true,
    );
    assert_eq!(
        fs::read(l.file("mix.json")).unwrap(),
        fs::read(l.file("restored.json")).unwrap()
    );
    assert_eq!(fs::read(l.file("dry/song.json")).unwrap(), before);
}

#[test]
fn tempo_metadata_leaves_pcm_and_prior_session_untouched() {
    let l = Lab::new();
    l.run(&["session", "song.json", "b.wav"], true);
    let original = fs::read(l.file("song.json")).unwrap();
    l.run(
        &["mix-grid", "song.json", "new.json", "137", "7/8", "4"],
        true,
    );
    let data: Value = serde_json::from_slice(&fs::read(l.file("new.json")).unwrap()).unwrap();
    assert_eq!(
        data["grid"],
        serde_json::json!({"bpm":137,"beats":7,"unit":8,"snap":4})
    );
    l.run(&["mix", "new.json", "new.wav"], true);
    l.run(&["mix", "song.json", "prior.wav"], true);
    l.run(&["compare", "new.wav", "prior.wav"], true);
    for (bpm, meter, snap) in [
        ("0", "3/4", "1"),
        ("401", "2/4", "0"),
        ("90", "7/3", "2"),
        ("80", "0/4", "1"),
        ("64", "4/4", "3"),
    ] {
        l.run(
            &["mix-grid", "song.json", "bad.json", bpm, meter, snap],
            false,
        );
    }
    assert!(!l.file("bad.json").exists());
    l.run(
        &["mix-grid", "new.json", "reset.json", "120", "4/4", "0"],
        true,
    );
    assert_eq!(original, fs::read(l.file("reset.json")).unwrap());
    assert_eq!(original, fs::read(l.file("song.json")).unwrap());
}
#[test]
fn fades_and_ripple_crossfade_are_reversible() {
    let l = Lab::new();
    let mut f = WavWriter::create(
        l.file("tone.wav"),
        WavSpec {
            channels: 1,
            sample_rate: 48000,
            bits_per_sample: 32,
            sample_format: SampleFormat::Float,
        },
    )
    .unwrap();
    for v in [1., 1., 1., 1., 1., -1., -1., -1., -1., -1., 0.5, 0.5] {
        f.write_sample(v as f32).unwrap();
    }
    f.finalize().unwrap();
    let read = |name: &str| {
        hound::WavReader::open(l.file(name))
            .unwrap()
            .samples::<f32>()
            .step_by(2)
            .map(Result::unwrap)
            .collect::<Vec<_>>()
    };
    l.run(&["session", "raw.json", "tone.wav"], true);
    l.run(
        &[
            "mix-edit",
            "raw.json",
            "fade.json",
            "tone",
            "fade",
            "1",
            "3",
            "3",
        ],
        true,
    );
    l.run(&["mix", "fade.json", "fade.wav"], true);
    let f = read("fade.wav");
    assert_eq!(&f[..3], &[0., 0.5, 1.]);
    assert_eq!(&f[9..], &[-1., 0.25, 0.]);
    l.run(
        &["mix-edit", "raw.json", "a.json", "tone", "split", "1", "5"],
        true,
    );
    l.run(
        &["mix-edit", "a.json", "b.json", "tone", "split", "2", "10"],
        true,
    );
    l.run(
        &[
            "mix-edit",
            "b.json",
            "x.json",
            "tone",
            "crossfade",
            "1",
            "3",
        ],
        true,
    );
    l.run(&["mix", "x.json", "x.wav"], true);
    assert_eq!(read("x.wav"), [1., 1., 1., 0., -1., -1., -1., 0.5, 0.5]);
    l.run(
        &[
            "mix-edit", "x.json", "bad.json", "tone", "fade", "1", "0", "3",
        ],
        false,
    );
    l.run(
        &["mix-edit", "x.json", "bad.json", "tone", "move", "2", "4"],
        false,
    );
    l.run(
        &[
            "mix-edit",
            "x.json",
            "bad.json",
            "tone",
            "crossfade",
            "1",
            "5",
        ],
        false,
    );
    assert!(!l.file("bad.json").exists());
    l.run(
        &[
            "mix-edit",
            "x.json",
            "back.json",
            "tone",
            "crossfade",
            "1",
            "0",
        ],
        true,
    );
    assert_eq!(
        fs::read(l.file("b.json")).unwrap(),
        fs::read(l.file("back.json")).unwrap()
    );
}

#[test]
fn midi_roundtrip_velocity_tempo_and_export() {
    let l = Lab::new();
    l.run(&["midi-new", "new.json", "Keys"], true);
    l.run(
        &[
            "midi-edit",
            "new.json",
            "held.json",
            "Keys",
            "add",
            "960",
            "960",
            "69",
            "110",
        ],
        true,
    );
    l.run(
        &[
            "midi-edit",
            "held.json",
            "bad.json",
            "Keys",
            "add",
            "1200",
            "960",
            "69",
            "90",
        ],
        false,
    );
    l.run(
        &[
            "midi-edit",
            "held.json",
            "bad.json",
            "Keys",
            "set",
            "1",
            "1200",
            "960",
            "128",
            "64",
        ],
        false,
    );
    assert!(!l.file("bad.json").exists());
    l.run(&["midi-add", "held.json", "pair.json", "Low"], true);
    l.run(
        &[
            "midi-edit",
            "pair.json",
            "bass.json",
            "Low",
            "voice",
            "bass",
        ],
        true,
    );
    l.run(
        &[
            "midi-edit",
            "bass.json",
            "played.json",
            "Low",
            "add",
            "960",
            "480",
            "45",
            "89",
        ],
        true,
    );
    l.run(
        &["mix-grid", "played.json", "final.json", "137", "7/8", "1"],
        true,
    );
    l.run(&["midi-export", "final.json", "notes.mid"], true);
    l.run(&["midi-export", "held.json", "notes.mid"], false);
    l.run(&["session", "copy.json", "notes.mid"], true);
    let json: Value = serde_json::from_slice(&fs::read(l.file("copy.json")).unwrap()).unwrap();
    assert_eq!(json["grid"]["bpm"], 137);
    assert_eq!(json["grid"]["beats"], 7);
    assert_eq!(json["grid"]["unit"], 8);
    assert_eq!(json["nodes"][1]["source"]["midi"]["voice"], "bass");
    l.run(&["mix", "copy.json", "copy.wav"], true);
    l.run(&["mix", "final.json", "final.wav"], true);
    l.run(&["compare", "copy.wav", "final.wav"], true);
    let pcm = samples(l.file("copy.wav"));
    assert!(pcm[..2 * 21022].iter().all(|x| *x == 0.));
    assert!(pcm[2 * 21022..2 * 42044].iter().any(|x| x.abs() > 0.1));
    assert!(pcm[2 * 42044..].iter().all(|x| *x == 0.));
    l.run(
        &["midi-edit", "held.json", "gone.json", "Keys", "delete", "1"],
        true,
    );
    l.run(&["mix", "gone.json", "empty.wav"], true);
    assert!(samples(l.file("empty.wav")).iter().all(|x| *x == 0.));
    #[cfg(feature = "desktop")]
    l.run(&["seek-check", "copy.json", "24567"], true);
}
#[test]
fn midi_maps_multiple_tempos_and_rejects_truncated_input() {
    let l = Lab::new();
    // type 0, PPQ 96, two tempos
    let data=b"MThd\0\0\0\x06\0\0\0\x01\0\x60MTrk\0\0\0\x1a\0\xff\x51\x03\x07\xa1\x20\0\x90\x3c\x40\x60\xff\x51\x03\x0f\x42\x40\0\x80\x3c\0\0\xff\x2f\0";
    fs::write(l.file("bad.mid"), data).unwrap();
    l.run(&["session", "map.json", "bad.mid"], true);
    let mix: Value = serde_json::from_slice(&fs::read(l.file("map.json")).unwrap()).unwrap();
    assert_eq!(mix["grid"]["changes"][0]["bpm"], 60);
    assert_eq!(mix["grid"]["changes"][0]["tick"], 960);
    fs::write(l.file("bad.mid"), &data[..18]).unwrap();
    l.run(&["session", "new.json", "bad.mid"], false);
    assert!(!l.file("new.json").exists());
}

#[test]
fn midi_type_zero_ppq_conversion_velocity_zero_and_running_status() {
    let l = Lab::new();
    // Two attacks of the same key at PPQ 96, using velocity zero as note-off.
    let smf=b"MThd\0\0\0\x06\0\0\0\x01\0\x60MTrk\0\0\0\x11\0\x92\x45\x40\x60\x45\0\0\x45\x30\x30\x45\0\0\xff\x2f\0";
    fs::write(l.file("test.mid"), smf).unwrap();
    l.run(&["session", "song.json", "a.wav"], true);
    l.run(
        &["mix-grid", "song.json", "grid.json", "90", "3/4", "1"],
        true,
    );
    l.run(&["midi-import", "grid.json", "plus.json", "test.mid"], true);
    let data: Value = serde_json::from_slice(&fs::read(l.file("plus.json")).unwrap()).unwrap();
    assert_eq!(data["grid"]["bpm"], 90);
    let notes = &data["nodes"][1]["source"]["midi"]["notes"];
    assert_eq!(notes[0]["channel"], 2);
    assert_eq!(notes[0]["len"], 960);
    assert_eq!(notes[1]["at"], 960);
    assert_eq!(notes[1]["len"], 480);
    l.run(&["mix", "plus.json", "out.wav"], true);
    assert_eq!(samples(l.file("out.wav")).len(), 48000 * 2);
}

#[test]
fn midi_quantize_and_transpose_keep_durations_and_reject_collisions() {
    let l = Lab::new();
    l.run(&["midi-new", "start.json", "M"], true);
    l.run(
        &[
            "midi-edit",
            "start.json",
            "one.json",
            "M",
            "add",
            "417",
            "100",
            "66",
            "91",
        ],
        true,
    );
    l.run(
        &[
            "midi-edit",
            "one.json",
            "two.json",
            "M",
            "add",
            "604",
            "100",
            "66",
            "91",
        ],
        true,
    );
    l.run(
        &["midi-edit", "two.json", "bad.json", "M", "quantize"],
        false,
    );
    l.run(
        &["midi-edit", "one.json", "bad.json", "M", "transpose", "62"],
        false,
    );
    assert!(!l.file("bad.json").exists());
    l.run(
        &["midi-edit", "one.json", "snap.json", "M", "quantize"],
        true,
    );
    l.run(
        &[
            "midi-edit",
            "snap.json",
            "lower.json",
            "M",
            "transpose",
            "-12",
        ],
        true,
    );
    let data: Value = serde_json::from_slice(&fs::read(l.file("lower.json")).unwrap()).unwrap();
    let note = &data["nodes"][0]["source"]["midi"]["notes"][0];
    assert_eq!(note["key"], 54);
    assert_eq!(note["at"], 480);
    assert_eq!(note["len"], 100);
    assert_eq!(note["velocity"], 91);
}

#[test]
fn pedal_bend_roundtrip_and_invalid_events() {
    let l = Lab::new();
    l.run(&["midi-new", "a.json", "M"], true);
    l.run(
        &[
            "midi-edit",
            "a.json",
            "b.json",
            "M",
            "add",
            "0",
            "480",
            "69",
            "96",
        ],
        true,
    );
    for (kind, ch, value) in [
        ("bend", "0", "8192"),
        ("bend", "0", "-8193"),
        ("pedal", "16", "64"),
        ("pedal", "0", "128"),
    ] {
        l.run(
            &["midi-edit", "b.json", "bad.json", "M", kind, "0", ch, value],
            false,
        );
        assert!(!l.file("bad.json").exists());
    }
    for (src, dest, kind, t, value) in [
        ("b", "c", "pedal", "10", "127"),
        ("c", "d", "bend", "520", "-8192"),
        ("d", "e", "bend", "600", "8191"),
        ("e", "f", "pedal", "960", "0"),
    ] {
        l.run(
            &[
                "midi-edit",
                &format!("{src}.json"),
                &format!("{dest}.json"),
                "M",
                kind,
                t,
                "0",
                value,
            ],
            true,
        );
    }
    l.run(&["midi-export", "f.json", "take.mid"], true);
    l.run(&["session", "read.json", "take.mid"], true);
    l.run(&["mix", "read.json", "read.wav"], true);
    l.run(&["mix", "f.json", "take.wav"], true);
    l.run(&["compare", "read.wav", "take.wav"], true);
    l.run(
        &[
            "midi-edit",
            "f.json",
            "minus.json",
            "M",
            "remove-control",
            "2",
        ],
        true,
    );
    l.run(&["mix", "minus.json", "minus.wav"], true);
    assert_ne!(
        std::fs::read(l.file("minus.wav")).unwrap(),
        std::fs::read(l.file("take.wav")).unwrap()
    );
}

#[test]
fn disk_mix_matches_buffered_across_edits_and_refuses_modified_assets() {
    let l = Lab::new();
    let mut w = WavWriter::create(
        l.file("pulse.wav"),
        WavSpec {
            channels: 1,
            sample_rate: 48000,
            bits_per_sample: 16,
            sample_format: SampleFormat::Int,
        },
    )
    .unwrap();
    for i in 0..54031 {
        w.write_sample((i % 9500) as i16).unwrap();
    }
    w.finalize().unwrap();
    for (name, cmd) in [("ram", "session"), ("disk", "session-disk")] {
        l.run(&[cmd, &format!("{name}.json"), "pulse.wav", "b.wav"], true);
        let mut f = format!("{name}.json");
        for (i, args) in [
            &["split", "1", "16384"][..],
            &["crossfade", "1", "200"],
            &["fade", "2", "0", "567"],
            &["pan", "0.25"],
        ]
        .iter()
        .enumerate()
        {
            let dest = format!("{name}-{i}.json");
            let mut command = vec!["mix-edit", &f, &dest, "pulse"];
            command.extend_from_slice(args);
            l.run(&command, true);
            f = dest;
        }
        l.run(&["mix", &f, &format!("{name}.wav")], true);
    }
    l.run(&["compare", "ram.wav", "disk.wav"], true);
    l.run(
        &[
            "disk-extract",
            "disk-3.json",
            "window.wav",
            "16192",
            "16572",
        ],
        true,
    );
    let subset = |file: &str| {
        hound::WavReader::open(l.file(file))
            .unwrap()
            .samples::<f32>()
            .map(Result::unwrap)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        subset("window.wav"),
        subset("ram.wav")[16192 * 2..16572 * 2]
    );
    let doc: Value = serde_json::from_slice(&fs::read(l.file("disk.json")).unwrap()).unwrap();
    let hash = doc["nodes"][0]["source"]["audio"]["sha256"]
        .as_str()
        .unwrap();
    fs::write(l.file(&format!("asset-{hash}.wav")), b"changed").unwrap();
    l.run(&["mix", "disk.json", "broken.wav"], false);
    assert!(!l.file("broken.wav").exists());
}
#[test]
fn score_import_ties_voices_tempo_overdub_and_archive() {
    use std::io::Write;
    let l = Lab::new();
    let score = r#"<?xml version="1.0"?>
<!DOCTYPE score-partwise PUBLIC "-//Recordare//DTD MusicXML 4.0 Partwise//EN" "http://www.musicxml.org/dtds/partwise.dtd">
<score-partwise version="4.0"><part-list><score-part id="P1"><part-name>Keys</part-name></score-part></part-list>
<part id="P1"><measure number="1"><attributes><divisions>8</divisions><time><beats>2</beats><beat-type>4</beat-type></time></attributes>
<direction><sound tempo="120"/></direction>
<note><pitch><step>C</step><octave>4</octave></pitch><duration>16</duration><tie type="start"/></note>
<note><chord/><pitch><step>E</step><octave>4</octave></pitch><duration>16</duration></note>
<backup><duration>16</duration></backup>
<note><rest/><duration>8</duration></note>
<note><pitch><step>G</step><octave>4</octave></pitch><duration>8</duration><voice>2</voice></note>
</measure><measure number="2"><direction><direction-type><metronome><beat-unit>quarter</beat-unit><per-minute>60</per-minute></metronome></direction-type></direction>
<note><pitch><step>C</step><octave>4</octave></pitch><duration>8</duration><tie type="stop"/></note><forward><duration>8</duration></forward>
</measure></part></score-partwise>"#;
    fs::write(l.file("score.musicxml"), score).unwrap();
    l.run(&["musicxml-import", "score.musicxml", "score.json"], true);
    let mut zip = zip::ZipWriter::new(fs::File::create(l.file("score.mxl")).unwrap());
    for (key, data) in [
        (
            "META-INF/container.xml",
            r#"<container><rootfiles><rootfile full-path="score.xml"/></rootfiles></container>"#,
        ),
        ("score.xml", score),
    ] {
        zip.start_file(key, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(data.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    l.run(&["session", "packed.json", "score.mxl"], true);
    let data = fs::read(l.file("score.json")).unwrap();
    assert_eq!(data, fs::read(l.file("packed.json")).unwrap());
    let doc: Value = serde_json::from_slice(&data).unwrap();
    let notes = &doc["nodes"][0]["source"]["midi"]["notes"];
    assert_eq!(notes[0]["len"], 2880);
    assert_eq!(notes[1]["key"], 64);
    assert_eq!(notes[2]["at"], 960);
    assert_eq!(doc["grid"]["changes"][0]["tick"], 1920);
    l.run(&["midi-export", "score.json", "score.mid"], true);
    l.run(&["session", "reopened.json", "score.mid"], true);
    l.run(&["mix", "score.json", "score.wav"], true);
    assert_eq!(
        hound::WavReader::open(l.file("score.wav"))
            .unwrap()
            .duration(),
        144000
    );
    l.run(&["mix", "reopened.json", "reopened.wav"], true);
    l.run(&["compare", "score.wav", "reopened.wav"], true);
    l.run(
        &[
            "midi-overdub",
            "score.json",
            "layered.json",
            "Keys",
            "score.mid",
        ],
        true,
    );
    let doc: Value = serde_json::from_slice(&fs::read(l.file("layered.json")).unwrap()).unwrap();
    let notes = doc["nodes"][0]["source"]["midi"]["notes"]
        .as_array()
        .unwrap();
    assert_eq!(notes.len(), 6);
    assert_ne!(notes[0]["channel"], notes[1]["channel"]);
    l.run(
        &["mix-tempo", "score.json", "steady.json", "1920", "remove"],
        true,
    );
    l.run(&["mix", "steady.json", "steady.wav"], true);
    assert_eq!(
        hound::WavReader::open(l.file("steady.wav"))
            .unwrap()
            .duration(),
        96000
    );
    for bad in [
        score.replace("<divisions>8", "<divisions>0"),
        score.replace("stop", "start"),
        score.replace("<part-list>", "<!ENTITY x 'foo'><part-list>"),
        score.replace("<forward>", "<backup>"),
    ] {
        fs::write(l.file("bad.xml"), bad).unwrap();
        l.run(&["session", "bad.json", "bad.xml"], false);
        assert!(!l.file("bad.json").exists());
    }
}

#[cfg(feature = "desktop")]
#[test]
fn loopback_calibration_keeps_previous_profile_on_silence() {
    let l = Lab::new();
    let profile = l.file("profile.json");
    let raw = l.file("input.raw");
    let calibrate = || {
        Command::new(env!("CARGO_BIN_EXE_smidja"))
            .arg("latency-auto")
            .current_dir(l.dir.path())
            .env("SDL_AUDIODRIVER", "disk")
            .env("SDL_DISKAUDIOFILEIN", &raw)
            .env("SDL_DISKAUDIOFILE", l.file("output.raw"))
            .env("SDL_DISKAUDIODELAY", "5")
            .env("SMIDJA_LATENCY_PROFILE", &profile)
            .output()
            .unwrap()
    };
    let mut data = vec![0u8; 96000 * 4];
    for frame in [12000, 36000, 60000] {
        let i = (frame + 735) * 4;
        data[i..i + 4].copy_from_slice(&0.125f32.to_ne_bytes());
    }
    fs::write(&raw, &data).unwrap();
    let result = calibrate();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let saved = fs::read(&profile).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&saved).unwrap()["delay"],
        735
    );
    data.fill(0);
    fs::write(&raw, &data).unwrap();
    assert!(!calibrate().status.success());
    assert_eq!(saved, fs::read(&profile).unwrap());
}

#[test]
fn disk_midi_seeks_in_held_bent_note_at_three_hours() {
    let l = Lab::new();
    let last = 20_736_000;
    l.run(&["midi-new", "ram.json", "Keys"], true);
    let mut doc: Value = serde_json::from_slice(&fs::read(l.file("ram.json")).unwrap()).unwrap();
    doc["version"] = 2.into();
    fs::write(l.file("disk.json"), doc.to_string()).unwrap();
    for (name, offset) in [("short", 0), ("end", last - 1920)] {
        let mut src = "disk.json".to_owned();
        for (i, (kind, tick, channel, val)) in [
            ("add", 0, "960", "60"),
            ("pedal", 700, "0", "127"),
            ("bend", 800, "0", "4096"),
            ("bend", 1200, "0", "-3100"),
            ("pedal", 1900, "0", "0"),
        ]
        .into_iter()
        .enumerate()
        {
            let dst = format!("{name}{i}.json");
            let t = (offset + tick).to_string();
            let mut args = vec!["midi-edit", &src, &dst, "Keys", kind, &t, channel, val];
            if i == 0 {
                args.push("88");
            }
            l.run(&args, true);
            src = dst;
        }
        let from = offset * 25 + 26_777;
        l.run(
            &[
                "disk-extract",
                &src,
                &format!("{name}.wav"),
                &from.to_string(),
                &(from + 20000).to_string(),
            ],
            true,
        );
    }
    l.run(&["compare", "short.wav", "end.wav"], true);
    assert!(samples(l.file("end.wav")).iter().any(|v| *v != 0.));
    l.run(
        &[
            "midi-edit",
            "end4.json",
            "past.json",
            "Keys",
            "length",
            &(last + 1).to_string(),
        ],
        false,
    );
    l.run(
        &[
            "midi-edit",
            "ram.json",
            "too.json",
            "Keys",
            "length",
            &last.to_string(),
        ],
        false,
    );
    l.run(&["midi-export", "end4.json", "long.mid"], true);
    l.run(&["session-disk", "back.json", "long.mid"], true);
    l.run(
        &[
            "disk-extract",
            "back.json",
            "round.wav",
            "518378777",
            "518398777",
        ],
        true,
    );
    l.run(&["compare", "end.wav", "round.wav"], true);
}

#[test]
#[ignore = "requires EQ, compressor and delayed fixture"]
fn disk_score_with_bus_automation_and_latency_matches_ram() {
    let l = Lab::new();
    let eq = &instrument("eq", "EQ");
    let comp = &instrument("compressor", "Compressor");
    let late = &fixture("late", "Late");
    fs::write(
        l.file("score.musicxml"),
        include_bytes!("../examples/tempo.musicxml"),
    )
    .unwrap();
    l.run(&["session", "ram.json", "score.musicxml", "b.wav"], true);
    let mut doc: Value = serde_json::from_slice(&fs::read(l.file("ram.json")).unwrap()).unwrap();
    doc["nodes"][0]["output"] = "Group".into();
    doc["nodes"][1]["output"] = "Group".into();
    doc["nodes"].as_array_mut().unwrap().push(serde_json::json!({"id":"Group","source":"bus","level":0.8,"output":"master","sends":[],"sidechain":null}));
    fs::write(l.file("group.json"), doc.to_string()).unwrap();
    l.run(
        &[
            "mix-chain",
            "group.json",
            "a.json",
            "Keys",
            "add",
            eq,
            "mid",
            "4",
        ],
        true,
    );
    l.run(
        &[
            "mix-chain",
            "a.json",
            "b.json",
            "Keys",
            "add",
            comp,
            "threshold",
            "-31",
        ],
        true,
    );
    l.run(
        &["mix-chain", "b.json", "c.json", "Group", "add", late],
        true,
    );
    l.run(
        &[
            "mix-auto", "c.json", "ref.json", "Keys", "2.mid", "set", "101010", "-6",
        ],
        true,
    );
    let mut doc: Value = serde_json::from_slice(&fs::read(l.file("ref.json")).unwrap()).unwrap();
    doc["version"] = 2.into();
    fs::write(l.file("disk.json"), doc.to_string()).unwrap();
    l.run(&["mix", "ref.json", "ref.wav", eq, comp, late], true);
    l.run(&["mix", "disk.json", "bad.wav", eq, comp], false);
    assert!(!l.file("bad.wav").exists());
    l.run(&["mix", "disk.json", "disk.wav", eq, comp, late], true);
    l.run(&["compare", "ref.wav", "disk.wav"], true);
    l.run(
        &[
            "disk-extract",
            "disk.json",
            "seek.wav",
            "127699",
            "223409",
            eq,
            comp,
            late,
        ],
        true,
    );
    l.run(
        &["disk-extract", "ref.wav", "slice.wav", "127699", "223409"],
        true,
    );
    l.run(&["compare", "seek.wav", "slice.wav"], true);
}

#[test]
fn scoped_score_tools_match_manual_edits_and_restore_with_conflict_detection() {
    use std::{io::Write, process::Stdio};
    let l = Lab::new();
    fs::write(
        l.file("exercise.musicxml"),
        include_bytes!("../examples/tempo.musicxml"),
    )
    .unwrap();
    l.run(
        &["session-disk", "track.json", "exercise.musicxml", "a.wav"],
        true,
    );
    l.run(
        &[
            "midi-edit",
            "track.json",
            "base.json",
            "Keys",
            "add",
            "5000",
            "300",
            "89",
            "65",
        ],
        true,
    );
    let original = fs::read(l.file("base.json")).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_smidja"))
        .current_dir(l.dir.path())
        .args(["score-mcp", "base.json", "Keys", "1", "1", "requests"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let lines = [
        (
            "initialize",
            serde_json::json!({"protocolVersion":"2025-03-26"}),
        ),
        ("tools/list", serde_json::json!({})),
        (
            "tools/call",
            serde_json::json!({"name":"score_read","arguments":{}}),
        ),
        (
            "tools/call",
            serde_json::json!({"name":"score_preview","arguments":{"operation":"add","args":["4000","200","71","80"]}}),
        ),
        (
            "tools/call",
            serde_json::json!({"name":"score_preview","arguments":{"operation":"set","args":["1","0","1920","60","60"]}}),
        ),
        (
            "tools/call",
            serde_json::json!({"name":"score_apply","arguments":{}}),
        ),
    ];
    for (id, (method, params)) in lines.into_iter().enumerate() {
        writeln!(
            input,
            "{}",
            serde_json::json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
        )
        .unwrap();
    }
    drop(input);
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success());
    let results: Vec<_> = String::from_utf8(result.stdout)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str::<Value>(s).unwrap()["result"].clone())
        .collect();
    assert_eq!(results[0]["protocolVersion"], "2025-03-26");
    assert_eq!(results[1]["tools"].as_array().unwrap().len(), 3);
    let projection: Value =
        serde_json::from_str(results[2]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(projection["part"]["notes"].as_array().unwrap().len(), 3);
    assert!(projection["grid"]["changes"].is_null());
    assert_eq!(results[3]["isError"], true);
    assert_eq!(results[4]["isError"], false);
    assert_eq!(results[5]["isError"], true);
    assert!(!l.file("requests/proposal-01").exists());
    let patch = "requests/proposal-02/patch.json";
    l.run(
        &[
            "score-preview",
            "base.json",
            "Keys",
            "1",
            "1",
            "local",
            "set",
            "1",
            "0",
            "1920",
            "60",
            "60",
        ],
        true,
    );
    assert_eq!(
        fs::read(l.file("local/patch.json")).unwrap(),
        fs::read(l.file(patch)).unwrap()
    );
    let rms = |f| {
        let x = samples(l.file(f));
        (x.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / x.len() as f64).sqrt()
    };
    assert!((rms("local/before.wav") - rms("local/after.wav")).abs() < 1e-6);
    l.run(&["score-apply", "base.json", patch, "accepted.json"], true);
    l.run(&["score-apply", "accepted.json", patch, "bad.json"], false);
    l.run(
        &[
            "midi-edit",
            "base.json",
            "manual.json",
            "Keys",
            "set",
            "1",
            "0",
            "1920",
            "60",
            "60",
        ],
        true,
    );
    assert_eq!(
        fs::read(l.file("accepted.json")).unwrap(),
        fs::read(l.file("manual.json")).unwrap()
    );
    l.run(&["score-revert", "accepted.json", patch, "undo.json"], true);
    assert_eq!(fs::read(l.file("undo.json")).unwrap(), original);
    assert_eq!(fs::read(l.file("base.json")).unwrap(), original);
}

#[test]
fn practice_steps_keep_sources_and_routes_unchanged() {
    let l = Lab::new();
    fs::write(
        l.file("exercise.musicxml"),
        include_bytes!("../examples/tempo.musicxml"),
    )
    .unwrap();
    l.run(
        &["session-disk", "track.json", "exercise.musicxml", "a.wav"],
        true,
    );
    let before = fs::read(l.file("track.json")).unwrap();
    l.run(
        &[
            "practice",
            "track.json",
            "Keys",
            "2",
            "2",
            "study",
            "2拍目を確認",
        ],
        true,
    );
    let p: Value =
        serde_json::from_slice(&fs::read(l.file("study/practice.json")).unwrap()).unwrap();
    assert_eq!(p["grid"]["bpm"], 56);
    assert_eq!(p["grid"]["changes"][0]["bpm"], 68);
    assert_eq!(p["grid"]["changes"][1]["bpm"], 80);
    assert_eq!(
        p["nodes"][0]["source"]["midi"]["notes"]
            .as_array()
            .unwrap()
            .len(),
        9
    );
    l.run(&["mix", "study/practice.json", "again.wav"], true);
    l.run(&["compare", "study/practice.wav", "again.wav"], true);
    l.run(
        &["practice", "track.json", "Keys", "0", "1", "bad", "memo"],
        false,
    );
    l.run(
        &["practice", "track.json", "Keys", "1", "1", "study", "memo"],
        false,
    );
    assert_eq!(fs::read(l.file("track.json")).unwrap(), before);
}

#[test]
fn rpp_stems_preserve_pcm_and_report_unsupported_fields() {
    let l = Lab::new();
    l.run(&["session", "source.json", "a.wav", "b.wav"], true);
    l.run(
        &[
            "mix-edit",
            "source.json",
            "split.json",
            "a",
            "split",
            "1",
            "417",
        ],
        true,
    );
    l.run(
        &[
            "mix-edit",
            "split.json",
            "moved.json",
            "a",
            "move",
            "2",
            "42427",
        ],
        true,
    );
    l.run(
        &["mix-level", "moved.json", "gain.json", "b", "0.375"],
        true,
    );
    l.run(&["rpp-export", "gain.json", "source.rpp"], true);
    l.run(&["rpp-import", "source.rpp", "back.json"], true);
    l.run(&["mix", "gain.json", "before.wav"], true);
    l.run(&["mix", "back.json", "after.wav"], true);
    l.run(&["compare", "before.wav", "after.wav"], true);
    let text = fs::read_to_string(l.file("source.rpp")).unwrap();
    for bad in [
        text.replace("FILE \"asset-", "FILE \"../asset-"),
        text.replace("LOOP 0", "LOOP 1"),
        text.replace("<TRACK", "<TRACK\n    <FXCHAIN"),
    ] {
        fs::write(l.file("bad.rpp"), bad).unwrap();
        assert!(
            String::from_utf8(l.run(&["rpp-import", "bad.rpp", "bad.json"], false).stderr)
                .unwrap()
                .contains("Error:")
        );
        assert!(!l.file("bad.json").exists());
    }
    l.run(
        &["mix-edit", "source.json", "pan.json", "a", "pan", "0.2"],
        true,
    );
    l.run(&["rpp-export", "pan.json", "bad.rpp2"], false);
}
#[test]
fn review_checks_block_boundaries_and_binds_decision_to_previews() {
    let l = Lab::new();
    input(&l.file("pre.wav"), 32769, false);
    input(&l.file("post.wav"), 32769, true);
    let ok = l.json(&["compare", "pre.wav", "post.wav", "32768", "32769"], true);
    assert_eq!(ok["first_difference"], 32768);
    l.run(
        &["review", "pre.wav", "post.wav", "32768", "32769", "safe"],
        true,
    );
    l.run(&["decide", "safe", "accept", "last frame only"], true);
    l.run(&["decide", "safe", "reject", "changed mind"], false);
    l.run(
        &["review", "pre.wav", "post.wav", "0", "32768", "spill"],
        false,
    );
    l.run(&["decide", "spill", "accept", "bad"], false);
    l.run(&["decide", "spill", "reject", "outside range"], true);
    l.run(
        &["review", "pre.wav", "post.wav", "32768", "32769", "other"],
        true,
    );
    fs::write(l.file("other/after.wav"), b"changed").unwrap();
    l.run(&["decide", "other", "accept", "bad"], false);
}

#[test]
fn share_preflight_respects_source_permissions_and_verifies_offline_render() {
    let l = Lab::new();
    l.run(&["session-disk", "track.json", "a.wav", "b.wav"], true);
    l.run(&["share-plan", "track.json", "grant.json"], true);
    let mut grant: Value =
        serde_json::from_slice(&fs::read(l.file("grant.json")).unwrap()).unwrap();
    let publish = |doc: &Value, path: &str, ok| {
        fs::write(l.file("grant.json"), doc.to_string()).unwrap();
        l.run(&["share", "track.json", "grant.json", path], ok);
    };
    publish(&grant, "denied", false);
    grant["mix_distribution"] = true.into();
    grant["title"] = "<script>unexpected()</script>".into();
    grant["credit"] = "テスト".into();
    grant["terms"] = "test only".into();
    publish(&grant, "listen", true);
    assert!(!l.file("listen/session.json").exists());
    assert_eq!(fs::read_dir(l.file("listen")).unwrap().count(), 3);
    let html = fs::read_to_string(l.file("listen/index.html")).unwrap();
    assert!(!html.contains("<script>"));
    grant["project_distribution"] = true.into();
    publish(&grant, "denied", false);
    assert!(!l.file("denied").exists());
    for allow in grant["complete_wav_files"]
        .as_object_mut()
        .unwrap()
        .values_mut()
    {
        *allow = true.into();
    }
    publish(&grant, "editable", true);
    l.run(&["mix", "editable/session.json", "copy.wav"], true);
    l.run(&["compare", "editable/mix.wav", "copy.wav"], true);
    grant["session_sha256"] = "old".into();
    publish(&grant, "stale", false);
    assert!(!l.file("stale").exists());
}

#[test]
#[ignore = "requires FFmpeg with libx264 and ffprobe"]
fn waveform_videos_have_matching_timestamps_and_verbatim_pcm() {
    let l = Lab::new();
    input(&l.file("short.wav"), 96000, true);
    l.run(&["session-disk", "show.json", "short.wav"], true);
    l.run(&["mix", "show.json", "mix.wav"], true);
    fs::write(
        l.file("cue.srt"),
        "1\n00:00:00,000 --> 00:00:01,000\nSMIDJA\n",
    )
    .unwrap();
    for (aspect, w, h) in [("portrait", 720, 1280), ("landscape", 1280, 720)] {
        let out = format!("{aspect}.mkv");
        l.run(&["video", "show.json", &out, aspect, "cue.srt"], true);
        let meta = Command::new("ffprobe")
            .current_dir(l.dir.path())
            .args([
                "-v",
                "error",
                "-of",
                "json",
                "-show_entries",
                "stream=codec_name,start_time,width,height:frame=pts_time,media_type",
                &out,
            ])
            .output()
            .unwrap();
        assert!(meta.status.success());
        let doc: Value = serde_json::from_slice(&meta.stdout).unwrap();
        let streams = doc["streams"].as_array().unwrap();
        for name in ["subrip", "h264", "pcm_f32le"] {
            let s = streams.iter().find(|s| s["codec_name"] == name).unwrap();
            assert_eq!(s["start_time"], "0.000000");
            if name == "h264" {
                assert_eq!(s["width"], w);
                assert_eq!(s["height"], h);
            }
        }
        let frames = doc["frames"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["media_type"] == "video")
            .collect::<Vec<_>>();
        assert_eq!(frames.len(), 60);
        for (i, f) in frames.iter().enumerate() {
            let t: f64 = f["pts_time"].as_str().unwrap().parse().unwrap();
            assert!((t - i as f64 / 30.).abs() <= 0.00051);
        }
        let wav = format!("{aspect}.wav");
        assert!(
            Command::new("ffmpeg")
                .current_dir(l.dir.path())
                .args([
                    "-v", "error", "-i", &out, "-map", "0:a:0", "-c:a", "copy", &wav
                ])
                .status()
                .unwrap()
                .success()
        );
        l.run(&["compare", "mix.wav", &wav], true);
        let cuts = serde_json::json!({"layout":aspect,"clips":[{"at":3,"offset":6,"frames":15},{"at":32,"offset":0,"frames":25}]});
        fs::write(l.file("cuts.json"), cuts.to_string()).unwrap();
        let movie = format!("cut-{out}");
        l.run(
            &["video-track", "show.json", &movie, &out, "cuts.json"],
            true,
        );
        let extracted = format!("cut-{wav}");
        let result = Command::new("ffmpeg")
            .current_dir(l.dir.path())
            .args([
                "-v", "error", "-i", &movie, "-map", "0:a:0", "-c:a", "copy", &extracted,
            ])
            .status()
            .unwrap();
        assert!(result.success());
        l.run(&["compare", "mix.wav", &extracted], true);
    }
}

#[test]
fn meter_map_follows_score_midi_practice_and_allowed_bars() {
    let l = Lab::new();
    let score = include_str!("../examples/tempo.musicxml");
    let (a, b) = score.split_once("<measure number=\"2\">").unwrap();
    let second = b.replace(
        "<note><rest/><duration>8</duration><type>half</type></note>",
        "<note><rest/><duration>2</duration><type>eighth</type></note>",
    );
    let score = format!(
        "{a}<measure number=\"2\"><attributes><time><beats>5</beats><beat-type>8</beat-type></time></attributes>{second}"
    );
    fs::write(l.file("change.musicxml"), score).unwrap();
    l.run(&["session", "m.json", "change.musicxml"], true);
    l.run(&["midi-export", "m.json", "m.mid"], true);
    l.run(&["session", "return.json", "m.mid"], true);
    for path in ["m.json", "return.json"] {
        let m: Value = serde_json::from_slice(&fs::read(l.file(path)).unwrap()).unwrap();
        assert_eq!(
            m["grid"]["meters"][0],
            serde_json::json!({"tick":3840,"beats":5,"unit":8})
        );
        assert_eq!(m["nodes"][0]["source"]["midi"]["length"], 6240);
    }
    l.run(
        &["practice", "m.json", "Keys", "1", "2", "study", "meter"],
        true,
    );
    let practice: Value =
        serde_json::from_slice(&fs::read(l.file("study/practice.json")).unwrap()).unwrap();
    assert_eq!(practice["grid"]["meters"][1]["tick"], 6240);
    assert_eq!(practice["grid"]["meters"][1]["beats"], 4);
    fs::write(
        l.file("steps.json"),
        r#"[["set","1","0","1920","60","60"],["set","2","0","1920","64","58"]]"#,
    )
    .unwrap();
    l.run(
        &[
            "score-recipe",
            "m.json",
            "Keys",
            "2",
            "2",
            "idea",
            "steps.json",
        ],
        true,
    );
    l.run(
        &["score-apply", "m.json", "idea/patch.json", "v.json"],
        true,
    );
    l.run(
        &["score-revert", "v.json", "idea/patch.json", "undo.json"],
        true,
    );
    assert_eq!(
        fs::read(l.file("m.json")).unwrap(),
        fs::read(l.file("undo.json")).unwrap()
    );
    for op in [r#"[["open","/tmp"]]"#, r#"[["add","2400","1","60","90"]]"#] {
        fs::write(l.file("bad.json"), op).unwrap();
        l.run(
            &[
                "score-recipe",
                "m.json",
                "Keys",
                "2",
                "2",
                "bad",
                "bad.json",
            ],
            false,
        );
        assert!(!l.file("bad").exists());
    }
}
#[test]
fn proof_distinguishes_routing_state_from_changed_audio_and_print_roundtrip() {
    let l = Lab::new();
    l.run(&["session", "m.json", "a.wav", "b.wav"], true);
    l.run(&["mix-proof", "m.json", "first.json", "-"], true);
    l.run(&["mix-proof", "m.json", "second.json", "first.json"], true);
    for (node, audio) in [("a", true), ("b", false)] {
        let mix = format!("mix-{node}.json");
        l.run(&["mix-level", "m.json", &mix, node, "0.5"], true);
        let o = l.run(
            &[
                "mix-proof",
                &mix,
                &format!("test-{node}.json"),
                "first.json",
            ],
            false,
        );
        let s = String::from_utf8(o.stdout).unwrap();
        assert!(s.contains(&format!("\"same_audio\":{audio}")));
        assert!(s.contains("\"same_project\":false"));
    }
    l.run(&["rpp-print", "mix-b.json", "render"], true);
    l.run(&["rpp-import", "render/print.rpp", "new.json"], true);
    l.run(&["mix", "new.json", "new.wav"], true);
    l.run(&["mix", "mix-b.json", "source.wav"], true);
    l.run(&["compare", "new.wav", "source.wav"], true);
}

#[test]
fn reaper_resave_accepts_empty_envelopes_but_not_points_or_item_changes() {
    let l = Lab::new();
    l.run(&["session-disk", "test.json", "a.wav", "b.wav"], true);
    l.run(&["rpp-export", "test.json", "stems.rpp"], true);
    let s = fs::read_to_string(l.file("stems.rpp"))
        .unwrap()
        .replace(
            "TEMPO 120 4 4",
            "TEMPO 120 4 4 0\n  <TEMPOENVEX\n    ACT 1 -1\n  >\n  MASTER_VOLUME 1 0 -1 -1 1",
        )
        .replace("NAME \"a\"", "NAME a")
        .replace(
            "FADEOUT 1 0 0 1 0 0 0",
            "FADEOUT 1 0 0 1 0 0 0 1 0 0 1 0 0\n      MUTE 0 0\n      PLAYRATE 1 1 0 -1 0 0.0025",
        );
    fs::write(l.file("new.rpp"), &s).unwrap();
    l.run(&["rpp-import", "new.rpp", "ok.json"], true);
    for bad in [
        s.replace("ACT 1 -1", "ACT 1 -1\n PT 1 99"),
        s.replace("MASTER_VOLUME 1", "MASTER_VOLUME 0.4"),
        s.replace("MUTE 0 0", "MUTE 1 1"),
        s.replace("PLAYRATE 1 1", "PLAYRATE 2 1"),
    ] {
        fs::write(l.file("new.rpp"), bad).unwrap();
        l.run(&["rpp-import", "new.rpp", "bad.json"], false);
        assert!(!l.file("bad.json").exists());
    }
}
#[test]
fn disk_proposals_keep_routes_and_audible_level_differences() {
    let l = Lab::new();
    l.run(&["session-disk", "song.json", "b.wav"], true);
    let original = fs::read(l.file("song.json")).unwrap();
    let write = |s| fs::write(l.file("steps.json"), s).unwrap();
    let preview = [
        "mix-preview",
        "song.json",
        "b",
        "0",
        "1025",
        "listen",
        "steps.json",
    ];
    for steps in [
        r#"[{"op":"level","value":0.5},{"op":"send","slot":1,"value":1}]"#,
        r#"[{"op":"mute","value":true,"path":"/tmp"}]"#,
        r#"[{"op":"pan","value":2}]"#,
    ] {
        write(steps);
        l.run(&preview, false);
        assert!(!l.file("listen").exists());
    }
    write(r#"[{"op":"level","value":0.7},{"op":"level","value":0.5}]"#);
    l.run(&preview, true);
    assert_ne!(
        fs::read(l.file("listen/before.wav")).unwrap(),
        fs::read(l.file("listen/after.wav")).unwrap()
    );
    let f = "listen/mix.patch.json";
    l.run(&["mix-apply", "song.json", f, "new.json"], true);
    l.run(&["mix-apply", "new.json", f, "stale.json"], false);
    l.run(&["mix-revert", "new.json", f, "back.json"], true);
    assert_eq!(fs::read(l.file("back.json")).unwrap(), original);
    let mut patch: Value = serde_json::from_slice(&fs::read(l.file(f)).unwrap()).unwrap();
    patch["undo"][0]["value"] = 0.into();
    fs::write(l.file(f), patch.to_string()).unwrap();
    l.run(&["mix-apply", "song.json", f, "wrong.json"], false);
}
#[test]
fn scan_requires_review_and_preserves_corrected_note() {
    let l = Lab::new();
    let png = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/scan.png");
    l.run(&["score-scan", png, "1", "page"], true);
    let draft = "page/draft.json";
    let mut doc: Value = serde_json::from_slice(&fs::read(l.file(draft)).unwrap()).unwrap();
    let args = ["score-import", draft, "ok.json", "score.json"];
    let save = |doc: &Value| fs::write(l.file("ok.json"), doc.to_string()).unwrap();
    assert_eq!(doc["bars"].as_array().unwrap().len(), 2);
    assert_eq!(doc["bars"][0]["notes"][0]["key"], 67);
    doc["bars"][0]["checked"] = true.into();
    save(&doc);
    l.run(&args, false);
    doc["bars"][1]["checked"] = true.into();
    doc["bars"][0]["notes"][0]["key"] = 68.into();
    let mut other = doc.clone();
    other["page_sha256"] = "other".into();
    save(&other);
    l.run(&args, false);
    save(&doc);
    l.run(&args, true);
    let song: Value = serde_json::from_slice(&fs::read(l.file("score.json")).unwrap()).unwrap();
    assert_eq!(song["nodes"][0]["source"]["midi"]["notes"][0]["key"], 68);
    assert_eq!(song["nodes"][0]["source"]["midi"]["notes"][1]["at"], 3840);
}
#[test]
fn trial_is_pinned_to_reviewed_permissions_and_uninstalls_without_editing() {
    let l = Lab::new();
    l.run(
        &[
            "session",
            "song.json",
            concat!(env!("CARGO_MANIFEST_DIR"), "/examples/tempo.musicxml"),
        ],
        true,
    );
    let original = fs::read(l.file("song.json")).unwrap();
    let trial = l.json(
        &[
            "score-extension",
            "song.json",
            "Keys",
            "2",
            "2",
            "trial",
            concat!(env!("CARGO_MANIFEST_DIR"), "/examples/accent.json"),
        ],
        true,
    );
    let id = trial["sha256"].as_str().unwrap();
    l.run(
        &["extension-enable", "trial", "active", id, "network"],
        false,
    );
    l.run(
        &[
            "extension-enable",
            "trial",
            "active",
            id,
            "selection.velocity",
        ],
        true,
    );
    let args = [
        "score-extension",
        "song.json",
        "Keys",
        "2",
        "2",
        "test",
        "active",
        id,
    ];
    l.run(&args, true);
    assert_eq!(
        fs::read(l.file("test/patch.json")).unwrap(),
        fs::read(l.file("trial/patch.json")).unwrap()
    );
    l.run(&["extension-remove", "active", id], true);
    assert!(!l.file(&format!("active/{id}.json")).exists());
    fs::write(l.file("trial/extension.json"), "{}").unwrap();
    l.run(
        &[
            "extension-enable",
            "trial",
            "active",
            id,
            "selection.velocity",
        ],
        false,
    );
    assert_eq!(original, fs::read(l.file("song.json")).unwrap());
}

#[test]
fn mix_send_edit_cannot_add_a_route_or_change_the_main_output() {
    let l = Lab::new();
    l.run(&["session-disk", "song.json", "b.wav"], true);
    let mut doc: Value = serde_json::from_slice(&fs::read(l.file("song.json")).unwrap()).unwrap();
    doc["nodes"][0]["sends"] = serde_json::json!([{"to":"Room","level":0.25}]);
    doc["nodes"].as_array_mut().unwrap().push(serde_json::json!({"id":"Room","source":"bus","level":1.0,"output":"master","sends":[],"sidechain":null}));
    fs::write(l.file("bus.json"), doc.to_string()).unwrap();
    let args = [
        "mix-preview",
        "bus.json",
        "b",
        "0",
        "1025",
        "test",
        "ops.json",
    ];
    for (slot, ok) in [(2, false), (1, true)] {
        let steps = serde_json::json!([{"op":"send","slot":slot,"value":0.5}]);
        fs::write(l.file("ops.json"), steps.to_string()).unwrap();
        l.run(&args, ok);
    }
    l.run(
        &["mix-apply", "bus.json", "test/mix.patch.json", "sent.json"],
        true,
    );
    let after: Value = serde_json::from_slice(&fs::read(l.file("sent.json")).unwrap()).unwrap();
    doc["nodes"][0]["sends"][0]["level"] = 0.5.into();
    assert_eq!(doc, after);
}

#[test]
fn recover_only_complete_dual_mono_frames_after_checkpoint() {
    let l = Lab::new();
    let name = "Mic-partial-test.wav";
    let p = l.file(name);
    let mut writer = WavWriter::create(
        &p,
        WavSpec {
            channels: 2,
            sample_rate: 48000,
            bits_per_sample: 32,
            sample_format: SampleFormat::Float,
        },
    )
    .unwrap();
    for sample in [0.25f32; 2] {
        writer.write_sample(sample).unwrap();
    }
    writer.finalize().unwrap();
    let mut damaged = fs::read(&p).unwrap();
    for i in 1..9000 {
        let sample = if i == 8500 { -1.0f32 } else { 0.0 };
        for _ in 0..2 {
            damaged.extend_from_slice(&sample.to_le_bytes());
        }
    }
    damaged.extend_from_slice(&[3, 4, 5]);
    fs::write(&p, &damaged).unwrap();
    let args = ["recover-mic", name, "rescued.wav"];
    let lock = fs::File::open(&p).unwrap();
    lock.try_lock().unwrap();
    l.run(&args, false);
    l.run(&["recover-session", name], false);
    drop(lock);
    let list = l.json(&["sessions", "."], true);
    assert_eq!(list[0]["kind"], "microphone");
    l.run(&["recover-session", name], true);
    l.run(&["mix", "Recovered-001.json", "reopened.wav"], true);
    let receipt = l.json(&args, true);
    assert_eq!(
        samples(l.file("rescued.wav")),
        samples(l.file("reopened.wav"))
    );
    assert_eq!(receipt["discarded_tail_bytes"], 3);
    assert_eq!(receipt["frames"], 9000);
    assert_eq!(receipt["full_scale_frames"], 1);
    assert_eq!(receipt["first_full_scale"], 8500);
    assert_eq!(receipt["longest_below_minus80_frames"], 8499);
    let stats = l.json(&["take-check", "rescued.wav"], true);
    assert_eq!(stats["frames"], 9000);
    assert_eq!(stats["first_full_scale"], 8500);
    assert_eq!(stats["peak_dbfs"], 0.);
    assert_eq!(fs::read(&p).unwrap(), damaged);
    l.run(&args, false);
    let n = damaged.len();
    damaged[n - 4] = 1;
    fs::write(&p, &damaged).unwrap();
    l.run(&["recover-mic", name, "bad.wav"], false);
    assert!(!l.file("bad.wav").exists());
    l.run(&["recover-mic", "a.wav", "bad.wav"], false);
}

#[test]
fn cue_regions_match_master_even_across_blocks_and_round_trip_rpp() {
    let l = Lab::new();
    input(&l.file("edge.wav"), 17000, true);
    for mode in ["session", "session-disk"] {
        let name = |ext: &str| format!("{mode}-{ext}");
        let base = name("base.json");
        l.run(&[mode, &base, "edge.wav"], true);
        l.run(
            &["mix-cue", &base, &name("m.json"), "marker", "100", "First"],
            true,
        );
        l.run(
            &[
                "mix-cue",
                &name("m.json"),
                &name("r.json"),
                "region",
                "22",
                "17000",
                "Verse 1",
            ],
            true,
        );
        let mix = name("mix.json");
        l.run(
            &[
                "mix-cue",
                &name("r.json"),
                &mix,
                "region",
                "16384",
                "17000",
                "日本語",
            ],
            true,
        );
        let cues = l.json(&["cues", &mix], true);
        assert_eq!(cues[0]["name"], "Verse 1");
        assert_eq!(cues[1]["at"], 100);
        let dir = name("out");
        l.run(&["render-regions", &mix, &dir], true);
        l.run(&["render-regions", &mix, &dir], false);
        l.run(&["mix", &mix, &name("all.wav")], true);
        let full = samples(l.file(&name("all.wav")));
        assert_eq!(
            samples(l.file(&format!("{dir}/region-001.wav"))),
            full[44..]
        );
        assert_eq!(
            samples(l.file(&format!("{dir}/region-002.wav"))),
            full[32768..]
        );
        l.run(
            &[
                "mix-cue",
                &mix,
                &name("bad.json"),
                "move",
                "region",
                "1",
                "220",
                "220",
            ],
            false,
        );
        l.run(
            &[
                "mix-cue",
                &mix,
                &name("long.json"),
                "move",
                "region",
                "1",
                "0",
                "17001",
            ],
            true,
        );
        l.run(
            &["render-regions", &name("long.json"), &name("failed")],
            false,
        );
        assert!(!l.file(&name("failed")).exists());
        l.run(&["rpp-export", &mix, &name("out.rpp")], true);
        l.run(&["rpp-import", &name("out.rpp"), &name("back.json")], true);
        assert_eq!(l.json(&["cues", &name("back.json")], true), cues);
        let rpp = fs::read_to_string(l.file(&name("out.rpp"))).unwrap();
        for text in [
            rpp.replace("First", "!40157"),
            rpp.replace(" 1 0 1 B", " 1 0 1 C"),
            rpp.replace("\"\" 1", "broken 1"),
        ] {
            fs::write(l.file("bad.rpp"), text).unwrap();
            l.run(&["rpp-import", "bad.rpp", "bad.json"], false);
        }
        l.run(
            &["mix-cue", &mix, &name("del.json"), "delete", "region", "1"],
            true,
        );
        l.run(
            &[
                "mix-cue",
                &name("del.json"),
                &name("final.json"),
                "rename",
                "marker",
                "1",
                "New",
            ],
            true,
        );
        let edited = l.json(&["cues", &name("final.json")], true);
        assert_eq!(edited[0]["name"], "New");
        assert_eq!(edited[1]["id"], 2);
    }
}

#[test]
fn routing_edits_preserve_existing_audio_and_reject_cycles_and_orphans() {
    let l = Lab::new();
    l.run(&["session-disk", "song.json", "a.wav", "b.wav"], true);
    let orig = fs::read(l.file("song.json")).unwrap();
    l.run(
        &[
            "mix-route",
            "song.json",
            "bus.json",
            "bus",
            "Group",
            "a",
            "b",
        ],
        true,
    );
    l.run(
        &[
            "mix-route",
            "bus.json",
            "send.json",
            "aux",
            "Echo",
            "b",
            "0.5",
        ],
        true,
    );
    l.run(
        &[
            "mix-route",
            "send.json",
            "more.json",
            "send",
            "a",
            "Echo",
            "0.25",
        ],
        true,
    );
    l.run(
        &[
            "mix-route",
            "more.json",
            "less.json",
            "send",
            "a",
            "Echo",
            "remove",
        ],
        true,
    );
    l.run(
        &["mix-route", "less.json", "dry.json", "remove-aux", "Echo"],
        true,
    );
    l.run(
        &[
            "mix-route",
            "dry.json",
            "restored.json",
            "dissolve",
            "Group",
        ],
        true,
    );
    assert_eq!(orig, fs::read(l.file("restored.json")).unwrap());
    for name in ["song", "bus", "send", "more", "dry"] {
        l.run(
            &["mix", &format!("{name}.json"), &format!("{name}.wav")],
            true,
        );
    }
    let base = samples(l.file("song.wav"));
    assert_eq!(base, samples(l.file("bus.wav")));
    assert_eq!(base, samples(l.file("dry.wav")));
    let wet = samples(l.file("send.wav"));
    assert_eq!(wet, samples(l.file("more.wav")));
    assert_ne!(wet, base);
    assert_eq!(wet[2048], base[2048] * 1.5);
    for args in [
        ["output", "Group", "Echo"],
        ["send", "Group", "Echo"],
        ["output", "b", "Echo"],
    ] {
        let mut cmd = vec!["mix-route", "send.json", "failed.json"];
        cmd.extend(args);
        if args[0] == "send" {
            cmd.push("0.5")
        }
        l.run(&cmd, false);
    }
    l.run(
        &[
            "mix-route",
            "send.json",
            "failed.json",
            "remove-aux",
            "Group",
        ],
        false,
    );
    l.run(
        &[
            "mix-route",
            "send.json",
            "failed.json",
            "send",
            "b",
            "Echo",
            "remove",
        ],
        false,
    );
    assert!(!l.file("failed.json").exists());
    assert_eq!(orig, fs::read(l.file("song.json")).unwrap());
}

#[test]
fn ripple_slip_and_gap_move_only_the_selected_track() {
    let l = Lab::new();
    l.run(&["session-disk", "start.json", "b.wav", "a.wav"], true);
    let edit = |from: &str, to: &str, cmd: &[&str], ok| {
        let mut args = vec!["mix-edit", from, to, "b"];
        args.extend(cmd);
        l.run(&args, ok);
    };
    edit("start.json", "split.json", &["split", "1", "500"], true);
    edit("split.json", "gap.json", &["insert-gap", "2", "90"], true);
    edit("gap.json", "ripple.json", &["ripple-delete", "1"], true);
    let doc =
        |name: &str| serde_json::from_slice::<Value>(&fs::read(l.file(name)).unwrap()).unwrap();
    let next = doc("ripple.json");
    assert_eq!(next["nodes"][1], doc("start.json")["nodes"][1]);
    let clip = &next["nodes"][0]["arrangement"]["clips"][0];
    assert_eq!(clip["start"], 90);
    assert_eq!(clip["offset"], 500);
    edit("ripple.json", "bad.json", &["slip", "1", "1"], false);
    edit("ripple.json", "bad.json", &["slip", "1", "-501"], false);
    edit("ripple.json", "slip.json", &["slip", "1", "-500"], true);
    edit("slip.json", "back.json", &["slip", "1", "500"], true);
    assert_eq!(doc("back.json"), next);
    edit("split.json", "cross.json", &["crossfade", "1", "10"], true);
    edit("cross.json", "bad.json", &["ripple-delete", "1"], false);
    l.run(&["mix", "ripple.json", "r.wav"], true);
    l.run(&["mix", "slip.json", "s.wav"], true);
    let r = samples(l.file("r.wav"));
    assert_ne!(r[2 * 614], 0.);
    assert!(samples(l.file("s.wav")).iter().all(|x| *x == 0.));
}

#[test]
fn render_matrix_is_aligned_post_fader_and_commits_only_complete_sets() {
    for mode in ["session", "session-disk"] {
        let l = Lab::new();
        input(&l.file("long.wav"), 5000, true);
        l.run(&[mode, "song.json", "b.wav", "long.wav"], true);
        l.run(
            &[
                "mix-route",
                "song.json",
                "r.json",
                "bus",
                "Band",
                "b",
                "long",
            ],
            true,
        );
        l.run(&["mix-level", "r.json", "p.json", "b", "0.5"], true);
        l.run(
            &[
                "mix-cue",
                "p.json",
                "with.json",
                "region",
                "1023",
                "4502",
                "../try",
            ],
            true,
        );
        l.run(&["mix", "with.json", "full.wav"], true);
        l.run(&["render-stems", "with.json", "stems"], true);
        let master = samples(l.file("full.wav"));
        assert_eq!(samples(l.file("stems/master.wav")), master);
        assert_eq!(samples(l.file("stems/stem-003.wav")), master);
        let first = samples(l.file("stems/stem-001.wav"));
        assert_eq!(first.len(), 10000);
        assert_eq!(first[2048], 500000.0 / 8388608.);
        assert!(first[2050..].iter().all(|x| *x == 0.));
        let jobs = l.file("jobs.json");
        fs::write(
            &jobs,
            r#"[{"node":"b","region":1},{"node":"Band","region":1},{"node":"master"}]"#,
        )
        .unwrap();
        l.run(&["render-matrix", "with.json", "matrix", "jobs.json"], true);
        assert_eq!(
            samples(l.file("matrix/region-001-stem-001.wav")),
            first[2046..9004]
        );
        assert_eq!(
            samples(l.file("matrix/region-001-stem-003.wav")),
            master[2046..9004]
        );
        assert_eq!(samples(l.file("matrix/master.wav")), master);
        for bad in [
            r#"[{"node":"none"}]"#,
            r#"[{"node":"master","region":2}]"#,
            r#"[{"node":"b"},{"node":"b"}]"#,
            r#"[{"node":"b","unknown":7}]"#,
        ] {
            fs::write(&jobs, bad).unwrap();
            l.run(
                &["render-matrix", "with.json", "failed", "jobs.json"],
                false,
            );
            assert!(!l.file("failed").exists());
        }
    }
}

#[test]
fn independent_items_render_identically_with_rpp_sharing_and_reverse_splits() {
    let l = Lab::new();
    input(&l.file("long.wav"), 48005, true);
    for mode in ["session", "session-disk"] {
        let f = |name: &str| format!("{mode}-{name}");
        l.run(&[mode, &f("base.json"), "b.wav"], true);
        let add = |src: &str, out: &str, op: &str, media: &str, at: &str, ok| {
            l.run(&["mix-items", &f(src), &f(out), op, "b", media, at], ok);
        };
        add("base.json", "no.json", "place", "long.wav", "300", false);
        add("base.json", "mix.json", "insert", "long.wav", "300", true);
        let doc = |name: &str| {
            serde_json::from_slice::<Value>(&fs::read(l.file(&f(name))).unwrap()).unwrap()
        };
        let mix = doc("mix.json");
        let clips = mix["nodes"][0]["arrangement"]["clips"].as_array().unwrap();
        assert_eq!(clips.len(), 3);
        assert_eq!(clips[2]["start"], 48305);
        assert_eq!(clips[2]["offset"], 300);
        assert_eq!(clips[1]["asset"]["frames"], 48005);
        l.run(&["share-plan", &f("mix.json"), &f("plan.json")], true);
        assert_eq!(
            doc("plan.json")["complete_wav_files"]
                .as_object()
                .unwrap()
                .len(),
            2
        );
        l.run(
            &[
                "mix-items",
                &f("mix.json"),
                &f("gain.json"),
                "gain",
                "b:2",
                "0.5",
            ],
            true,
        );
        l.run(
            &[
                "mix-items",
                &f("gain.json"),
                &f("muted.json"),
                "mute",
                "b:3",
                "on",
            ],
            true,
        );
        let wav = |name: &str| {
            let file = f(&format!("{name}.wav"));
            l.run(&["mix", &f(&format!("{name}.json")), &file], true);
            samples(l.file(&file))
        };
        let base = wav("base");
        let all = wav("mix");
        assert_eq!(&all[..600], &base[..600]);
        assert_eq!(&all[48305 * 2..], &base[600..]);
        let muted = wav("muted");
        assert_eq!(muted[48304 * 2], base[2048] * 0.5);
        assert_eq!(muted[49029 * 2], 0.);
        l.run(&["rpp-export", &f("muted.json"), &f("multi.rpp")], true);
        l.run(&["rpp-import", &f("multi.rpp"), &f("back.json")], true);
        assert_eq!(muted, wav("back"));
        l.run(
            &[
                "mix-items",
                &f("gain.json"),
                &f("reversed.json"),
                "reverse",
                "b:2",
            ],
            true,
        );
        let reversed = wav("reversed");
        assert_eq!(reversed[600], base[2048] * 0.5);
        assert_eq!(reversed[48304 * 2], 0.);
        l.run(
            &[
                "mix-edit",
                &f("reversed.json"),
                &f("split.json"),
                "b",
                "split",
                "2",
                "17000",
            ],
            true,
        );
        assert_eq!(reversed, wav("split"));
        l.run(
            &["rpp-export", &f("reversed.json"), &f("reverse.rpp")],
            false,
        );
        let mut bad = mix.clone();
        bad["nodes"][0]["arrangement"]["clips"][1]["asset"]["sha256"] = "../malformed".into();
        fs::write(l.file("bad.json"), serde_json::to_vec(&bad).unwrap()).unwrap();
        l.run(&["mix", "bad.json", "fail.wav"], false);
        assert!(!l.file("fail.wav").exists());
    }
    assert_eq!(
        samples(l.file("session-split.wav")),
        samples(l.file("session-disk-split.wav"))
    );
}
#[test]
fn across_tracks_group_moves_are_atomic_and_comp_preserves_outside_audio() {
    let l = Lab::new();
    l.run(&["session-disk", "start.json", "b.wav", "a.wav"], true);
    let edit = |src: &str, out: &str, args: &[&str], ok| {
        let mut cmd = vec!["mix-items", src, out];
        cmd.extend(args);
        l.run(&cmd, ok);
    };
    edit(
        "start.json",
        "copy.json",
        &["copy", "a:1,b:1", "1400"],
        true,
    );
    edit("copy.json", "bad.json", &["move", "a:2,b:1", "-1"], false);
    edit(
        "copy.json",
        "bad.json",
        &["copy", "a:2,b:2", "-1200"],
        false,
    );
    edit("copy.json", "bad.json", &["delete", "b:2,b:2"], false);
    assert!(!l.file("bad.json").exists());
    edit("copy.json", "later.json", &["move", "b:2,a:2", "100"], true);
    edit("later.json", "short.json", &["delete", "a:1,b:1"], true);
    l.run(&["mix", "short.json", "short.wav"], true);
    let out = samples(l.file("short.wav"));
    assert_eq!(out.len(), 5050);
    assert_ne!(out[5048], 0.);
    edit(
        "later.json",
        "comp.json",
        &["comp", "b", "a", "1000", "1025"],
        true,
    );
    l.run(&["mix", "later.json", "before.wav"], true);
    l.run(&["mix", "comp.json", "after.wav"], true);
    let before = samples(l.file("before.wav"));
    let after = samples(l.file("after.wav"));
    assert_eq!(&before[..2000], &after[..2000]);
    assert_eq!(&before[2050..], &after[2050..]);
    assert_ne!(before[2048], after[2048]);
    edit(
        "later.json",
        "bad.json",
        &["comp", "b", "a", "1000", "1600"],
        false,
    );
    let doc =
        |name: &str| serde_json::from_slice::<Value>(&fs::read(l.file(name)).unwrap()).unwrap();
    assert_eq!(doc("later.json")["nodes"][1], doc("comp.json")["nodes"][1]);
    edit(
        "start.json",
        "replace.json",
        &["replace", "b", "a.wav", "0"],
        true,
    );
    l.run(&["mix", "replace.json", "silent.wav"], true);
    assert!(samples(l.file("silent.wav")).iter().all(|x| *x == 0.));
}

#[test]
#[ignore = "requires VOLUND EQ"]
fn freeze_is_prefader_reversible_and_checks_the_receipt() {
    let l = Lab::new();
    let eq = &instrument("eq", "EQ");
    for mode in ["session", "session-disk"] {
        let f = |s: &str| format!("{mode}-{s}");
        l.run(&[mode, &f("base"), "b.wav"], true);
        l.run(
            &["mix-items", &f("base"), &f("cut"), "reverse", "b:1"],
            true,
        );
        l.run(&["mix-chain", &f("cut"), &f("eq"), "b", "add", eq], true);
        l.run(
            &["mix-route", &f("eq"), &f("aux"), "aux", "Aux", "b", "0.125"],
            true,
        );
        l.run(&["mix-level", &f("aux"), &f("in"), "b", "0.25"], true);
        l.run(&["mix", &f("in"), &f("ref.wav"), eq], true);
        l.run(&["mix-freeze", &f("in"), &f("frozen"), "b", eq], true);
        l.run(&["mix", &f("frozen"), &f("frozen.wav")], true);
        assert_eq!(
            samples(l.file(&f("ref.wav"))),
            samples(l.file(&f("frozen.wav")))
        );
        l.run(
            &["mix-items", &f("frozen"), &f("bad"), "reverse", "b:1"],
            false,
        );
        l.run(
            &["mix-level", &f("frozen"), &f("lower"), "b", "0.125"],
            true,
        );
        l.run(&["mix-thaw", &f("lower"), &f("thaw"), "b"], true);
        l.run(&["mix-level", &f("in"), &f("want"), "b", "0.125"], true);
        assert_eq!(
            fs::read(l.file(&f("want"))).unwrap(),
            fs::read(l.file(&f("thaw"))).unwrap()
        );
        let doc: Value = serde_json::from_slice(&fs::read(l.file(&f("lower"))).unwrap()).unwrap();
        let key = doc["nodes"][0]["arrangement"]["frozen"].as_str().unwrap();
        let receipt = l.file(&format!("freeze-{key}.json"));
        fs::write(&receipt, b"{}").unwrap();
        l.run(&["mix-thaw", &f("lower"), &f("bad"), "b"], false);
        assert!(!l.file(&f("bad")).exists());
        fs::remove_file(receipt).unwrap();
        l.run(&["mix", &f("lower"), &f("local.wav")], true);
    }
}
#[test]
#[ignore = "requires FFmpeg with ebur128"]
fn loudness_report_distinguishes_silence_short_peaks_and_programme() {
    let l = Lab::new();
    let quiet = l.json(&["loudness", "a.wav"], true);
    assert!(quiet["integrated_lufs"].is_null() && quiet["true_peak_dbtp"].is_null());
    let short = l.json(&["loudness", "b.wav"], true);
    assert!(short["integrated_lufs"].is_null() && short["true_peak_dbtp"].is_number());
    let mut w = WavWriter::create(
        l.file("meter.wav"),
        WavSpec {
            channels: 2,
            sample_rate: 48000,
            bits_per_sample: 32,
            sample_format: SampleFormat::Float,
        },
    )
    .unwrap();
    for i in 0..192000 {
        let v = (std::f32::consts::TAU * (i % 48) as f32 / 48.).sin() * 0.1;
        w.write_sample(v).unwrap();
        w.write_sample(v).unwrap();
    }
    w.finalize().unwrap();
    let r = l.json(&["loudness", "meter.wav"], true);
    assert!((r["integrated_lufs"].as_f64().unwrap() + 20.).abs() < 0.2);
    assert!((r["true_peak_dbtp"].as_f64().unwrap() + 20.).abs() < 0.2);
    assert_eq!(r["lra_lu"], 0.);
}

#[test]
#[ignore = "requires delayed fixture"]
fn prefader_send_ignores_fader_but_obeys_mute_and_latency() {
    let l = Lab::new();
    let late = &fixture("late", "Late");
    input(&l.file("take.wav"), 97231, true);
    l.run(&["session", "base.json", "take.wav"], true);
    l.run(&["mix", "base.json", "ref.wav"], true);
    l.run(
        &[
            "mix-route",
            "base.json",
            "r.json",
            "aux",
            "Return",
            "take",
            "1",
        ],
        true,
    );
    l.run(&["mix-level", "r.json", "post.json", "take", "0"], true);
    l.run(
        &[
            "mix-route",
            "post.json",
            "pre.json",
            "tap",
            "take",
            "Return",
            "pre",
        ],
        true,
    );
    l.run(
        &[
            "mix-route",
            "pre.json",
            "back.json",
            "tap",
            "take",
            "Return",
            "post",
        ],
        true,
    );
    assert_eq!(
        fs::read(l.file("post.json")).unwrap(),
        fs::read(l.file("back.json")).unwrap()
    );
    l.run(
        &["mix-edit", "pre.json", "mute.json", "take", "mute", "on"],
        true,
    );
    l.run(
        &["mix-chain", "pre.json", "late.json", "Return", "add", late],
        true,
    );
    for name in ["pre", "post", "mute", "late"] {
        let src = format!("{name}.json");
        let mut doc: Value = serde_json::from_slice(&fs::read(l.file(&src)).unwrap()).unwrap();
        doc["version"] = 2.into();
        let disk = format!("{name}-disk.json");
        fs::write(l.file(&disk), doc.to_string()).unwrap();
        let a = format!("{name}.wav");
        let b = format!("{name}-disk.wav");
        l.run(&["mix", &src, &a, late], true);
        l.run(&["mix", &disk, &b, late], true);
        let pcm = samples(l.file(&a));
        assert_eq!(pcm, samples(l.file(&b)));
        if name == "late" {
            // The fixture declares 137 frames of latency and an intentional quarter-second echo.
            let reference = samples(l.file("ref.wav"));
            assert_eq!(pcm.len(), reference.len() + 24000);
            assert_eq!(&pcm[..reference.len()], reference.as_slice());
            assert_eq!(pcm[pcm.len() - 2], reference[reference.len() - 2] * 0.25);
        } else if name == "pre" {
            assert_eq!(pcm, samples(l.file("ref.wav")));
        } else {
            assert!(pcm.into_iter().all(|v| v == 0.));
        }
    }
}

#[test]
#[ignore = "requires FFmpeg rubberband"]
fn stretch_changes_duration_and_pitch_without_touching_original() {
    let l = Lab::new();
    let mut w = WavWriter::create(
        l.file("tone.wav"),
        WavSpec {
            channels: 1,
            sample_rate: 48000,
            bits_per_sample: 32,
            sample_format: SampleFormat::Float,
        },
    )
    .unwrap();
    for i in 0..48000 {
        w.write_sample((std::f32::consts::TAU * (i % 48) as f32 / 48.).sin() * 0.1)
            .unwrap();
    }
    w.finalize().unwrap();
    let original = fs::read(l.file("tone.wav")).unwrap();
    l.run(&["session-disk", "tone.json", "tone.wav"], true);
    let edit = |dest: &str, frames: &str, note: &str, ok| {
        l.run(
            &[
                "mix-items",
                "tone.json",
                dest,
                "stretch",
                "tone",
                "1",
                frames,
                note,
            ],
            ok,
        );
    };
    edit("bad.json", "9000", "12", false);
    edit("bad.json", "72000", "nan", false);
    edit("high.json", "72000", "12", true);
    l.run(&["mix", "high.json", "high.wav"], true);
    let out = samples(l.file("high.wav"));
    assert_eq!(out.len(), 72000 * 2);
    let cycles = out[24000..120000]
        .windows(3)
        .step_by(2)
        .filter(|p| p[0] < 0. && p[2] >= 0.)
        .count();
    assert!(cycles.abs_diff(2000) < 10, "{cycles} Hz");
    assert_eq!(fs::read(l.file("tone.wav")).unwrap(), original);
    l.run(&["mix", "tone.json", "before.wav"], true);
    assert_eq!(samples(l.file("before.wav")).len(), 48000 * 2);
}

#[test]
fn three_take_comp_keeps_every_boundary_sample() {
    let l = Lab::new();
    for (name, value) in [
        ("bed", 0.125f32),
        ("one", 0.25),
        ("two", 0.5),
        ("three", -0.25),
    ] {
        let mut w = WavWriter::create(
            l.file(&format!("{name}.wav")),
            WavSpec {
                channels: 1,
                sample_rate: 48000,
                bits_per_sample: 32,
                sample_format: SampleFormat::Float,
            },
        )
        .unwrap();
        for _ in 0..3000 {
            w.write_sample(value).unwrap();
        }
        w.finalize().unwrap();
    }
    l.run(
        &[
            "session-disk",
            "start.json",
            "bed.wav",
            "one.wav",
            "two.wav",
            "three.wav",
        ],
        true,
    );
    let mut prev = "start.json".to_owned();
    for (i, (id, a, b)) in [
        ("one", "123", "512"),
        ("two", "512", "1541"),
        ("three", "1541", "2821"),
    ]
    .iter()
    .enumerate()
    {
        let muted = format!("muted-{i}.json");
        let next = format!("comp-{i}.json");
        l.run(&["mix-edit", &prev, &muted, id, "mute", "on"], true);
        l.run(&["mix-items", &muted, &next, "comp", "bed", id, a, b], true);
        prev = next;
    }
    l.run(&["mix", &prev, "comp.wav"], true);
    let pcm = samples(l.file("comp.wav"));
    assert_eq!(pcm.len(), 6000);
    for (i, pair) in pcm.as_chunks::<2>().0.iter().enumerate() {
        let expected = match i {
            123..512 => 0.25,
            512..1541 => 0.5,
            1541..2821 => -0.25,
            _ => 0.125,
        };
        assert_eq!(pair, &[expected; 2], "frame {i}");
    }
}

#[test]
fn glue_preserves_samples_and_relink_only_accepts_exact_backups() {
    let l = Lab::new();
    l.run(&["session-disk", "base.json", "b.wav"], true);
    l.run(
        &[
            "mix-items",
            "base.json",
            "cut.json",
            "insert",
            "b",
            "a.wav",
            "400",
        ],
        true,
    );
    l.run(
        &["mix-items", "cut.json", "reverse.json", "reverse", "b:3"],
        true,
    );
    l.run(
        &[
            "mix-items",
            "reverse.json",
            "input.json",
            "gain",
            "b:3",
            "0.75",
        ],
        true,
    );
    l.run(&["mix", "input.json", "ref.wav"], true);
    l.run(
        &[
            "mix-items",
            "input.json",
            "glue.json",
            "glue",
            "b",
            "1",
            "3",
        ],
        true,
    );
    l.run(&["mix", "glue.json", "out.wav"], true);
    assert_eq!(samples(l.file("ref.wav")), samples(l.file("out.wav")));
    let doc: Value = serde_json::from_slice(&fs::read(l.file("glue.json")).unwrap()).unwrap();
    let clips = doc["nodes"][0]["arrangement"]["clips"].as_array().unwrap();
    assert_eq!(clips.len(), 1);
    let key = clips[0]["asset"]["sha256"].as_str().unwrap();
    let asset = l.file(&format!("asset-{key}.wav"));
    fs::create_dir(l.file("backup")).unwrap();
    fs::rename(&asset, l.file("backup/different-name.WAV")).unwrap();
    fs::copy(l.file("a.wav"), l.file("backup/wrong.wav")).unwrap();
    let missing = l.json(&["mix-relink", "glue.json"], false);
    assert_eq!(missing["missing"][0], key);
    let fixed = l.json(&["mix-relink", "glue.json", "backup"], true);
    assert_eq!(fixed["restored"][0], key);
    l.run(&["mix", "glue.json", "restored.wav"], true);
    assert_eq!(samples(l.file("ref.wav")), samples(l.file("restored.wav")));
    fs::write(&asset, b"local change").unwrap();
    l.run(&["mix-relink", "glue.json", "backup"], false);
    assert_eq!(fs::read(asset).unwrap(), b"local change");
}

#[test]
fn lane_swipe_spans_adjacent_edits_without_erasing_gaps() {
    let l = Lab::new();
    l.run(&["session-disk", "base.json", "a.wav", "b.wav"], true);
    l.run(
        &[
            "mix-edit",
            "base.json",
            "split.json",
            "b",
            "split",
            "1",
            "400",
        ],
        true,
    );
    l.run(
        &["mix-lanes", "split.json", "fixed.json", "a", "add", "b"],
        true,
    );
    l.run(
        &[
            "mix-lanes",
            "fixed.json",
            "edit.json",
            "a",
            "comp",
            "2",
            "300",
            "1025",
        ],
        true,
    );
    l.run(&["mix", "edit.json", "out.wav"], true);
    l.run(&["mix", "base.json", "ref.wav"], true);
    let out = samples(l.file("out.wav"));
    let reference = samples(l.file("ref.wav"));
    assert_eq!(out[600..], reference[600..]);
    let mut mix: Value = serde_json::from_slice(&fs::read(l.file("fixed.json")).unwrap()).unwrap();
    mix["nodes"][0]["arrangement"]["lanes"][1]["clips"][0]["frames"] = 399.into();
    fs::write(l.file("gap.json"), serde_json::to_vec(&mix).unwrap()).unwrap();
    l.run(
        &[
            "mix-lanes",
            "gap.json",
            "bad.json",
            "a",
            "comp",
            "2",
            "300",
            "1025",
        ],
        false,
    );
    assert!(!l.file("bad.json").exists());
}

#[test]
fn fixed_lanes_keep_independent_takes_and_thaw_restores_them() {
    let l = Lab::new();
    l.run(&["session-disk", "base.json", "a.wav", "b.wav"], true);
    l.run(
        &["mix-lanes", "base.json", "fixed.json", "a", "add", "b"],
        true,
    );
    let doc = |p: &str| serde_json::from_slice::<Value>(&fs::read(l.file(p)).unwrap()).unwrap();
    let fixed = doc("fixed.json");
    let original = &fixed["nodes"][0]["arrangement"]["lanes"];
    assert_eq!(original.as_array().unwrap().len(), 2);
    assert_eq!(fixed["nodes"][1]["arrangement"]["mute"], true);
    l.run(
        &[
            "mix-lanes",
            "fixed.json",
            "bad.json",
            "a",
            "comp",
            "2",
            "0",
            "1026",
        ],
        false,
    );
    assert!(!l.file("bad.json").exists());
    l.run(
        &[
            "mix-lanes",
            "fixed.json",
            "edit.json",
            "a",
            "comp",
            "2",
            "1024",
            "1025",
        ],
        true,
    );
    l.run(&["mix", "edit.json", "comp.wav"], true);
    let samples_out = samples(l.file("comp.wav"));
    assert_eq!(samples_out.len(), 2050);
    assert_ne!(samples_out[2048], 0.);
    assert_eq!(
        &doc("edit.json")["nodes"][0]["arrangement"]["lanes"],
        original
    );
    l.run(&["mix-freeze", "edit.json", "ice.json", "a"], true);
    l.run(&["mix-thaw", "ice.json", "dry.json", "a"], true);
    assert_eq!(doc("dry.json"), doc("edit.json"));
    l.run(
        &["mix-lanes", "edit.json", "reset.json", "a", "use", "1"],
        true,
    );
    l.run(&["mix", "reset.json", "back.wav"], true);
    assert!(samples(l.file("back.wav")).iter().all(|&v| v == 0.));
    l.run(
        &["mix-lanes", "reset.json", "drop.json", "a", "remove", "2"],
        true,
    );
    assert_eq!(
        doc("drop.json")["nodes"][0]["arrangement"]["lanes"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
#[ignore = "needs ffmpeg rubberband"]
fn tempo_follow_rebuilds_from_original_and_obeys_mid_clip_changes() {
    let l = Lab::new();
    input(&l.file("long.wav"), 96000, true);
    l.run(&["session-disk", "base.json", "long.wav", "b.wav"], true);
    l.run(&["mix-follow", "base.json", "on.json", "long", "on"], true);
    l.run(&["mix-tempo", "on.json", "slow.json", "1920", "80"], true);
    let doc = |p: &str| serde_json::from_slice::<Value>(&fs::read(l.file(p)).unwrap()).unwrap();
    let slow = doc("slow.json");
    let clips = &slow["nodes"][0]["arrangement"]["clips"];
    assert_eq!(clips[0]["frames"], 48000);
    assert_eq!(clips[1]["start"], 48000);
    assert_eq!(clips[1]["frames"], 72000);
    assert_eq!(slow["nodes"][1], doc("base.json")["nodes"][1]);
    l.run(&["mix", "slow.json", "slow.wav"], true);
    assert_eq!(samples(l.file("slow.wav")).len(), 240000);
    l.run(
        &[
            "mix-edit",
            "slow.json",
            "protected.json",
            "long",
            "delete",
            "1",
        ],
        false,
    );
    l.run(
        &["mix-tempo", "slow.json", "invalid.json", "1920", "20"],
        false,
    );
    l.run(
        &["mix-tempo", "slow.json", "reset.json", "1920", "remove"],
        true,
    );
    l.run(&["mix", "reset.json", "reset.wav"], true);
    l.run(&["mix", "base.json", "orig.wav"], true);
    assert_eq!(samples(l.file("orig.wav")), samples(l.file("reset.wav")));
    l.run(
        &["mix-follow", "slow.json", "off.json", "long", "off"],
        true,
    );
    l.run(
        &["mix-grid", "off.json", "new.json", "140", "4/4", "2"],
        true,
    );
    assert_eq!(doc("new.json")["nodes"][0]["arrangement"]["clips"], *clips);
}

#[test]
#[ignore = "requires VOLUND Plain Gain.vst3"]
fn native_print_preserves_track_and_replays_explicit_settings() {
    let l = Lab::new();
    let vst = root().join("examples/plain-gain/build/Plain Gain.vst3");
    let mut bundles = vec![("vst", vst, "2=0.75", "2=1.25")];
    if let Some(path) = env::var_os("SMIDJA_TEST_LV2") {
        bundles.push(("lv", path.into(), "gain=-6", "gain=1000"));
    }
    if let Some(path) = env::var_os("SMIDJA_TEST_SPLIT_VST3") {
        bundles.push(("split", path.into(), "0=0.5011872", "0=1.1"));
    }
    input(&l.file("signal.wav"), 48000, true);
    l.run(&["session-disk", "base.json", "signal.wav"], true);
    l.run(&["mix", "base.json", "ref.wav"], true);
    let reference = samples(l.file("ref.wav"));
    for (name, path, setting, invalid) in bundles {
        let bundle = path.to_str().unwrap();
        let metadata = l.json(&["fx-probe", bundle], true);
        assert!(
            metadata["controls"]
                .as_array()
                .is_some_and(|v| !v.is_empty())
        );
        let saved = format!("{name}.json");
        let output = format!("{name}.wav");
        l.run(
            &[
                "fx-print",
                "base.json",
                "bad.json",
                "signal",
                bundle,
                invalid,
            ],
            false,
        );
        assert!(!l.file("bad.json").exists());
        l.run(
            &["fx-print", "base.json", &saved, "signal", bundle, setting],
            true,
        );
        l.run(&["mix", &saved, &output], true);
        let wet = samples(l.file(&output));
        let ratio = wet[95998] / reference[95998];
        assert!((ratio - 0.5011872).abs() < 0.002, "{name} gain {ratio}");
        assert_eq!(wet[95999], -wet[95998]);
        l.run(
            &[
                "fx-replay",
                &saved,
                &format!("{name}-again.json"),
                "signal",
                bundle,
            ],
            true,
        );
        let thaw = format!("{name}-back.json");
        l.run(&["mix-thaw", &saved, &thaw, "signal"], true);
        assert_eq!(
            fs::read(l.file("base.json")).unwrap(),
            fs::read(l.file(&thaw)).unwrap()
        );
    }
}

#[test]
fn share_web_keeps_unapproved_material_private_and_verifies_the_release() {
    use std::io::Read;
    let l = Lab::new();
    l.run(&["session-disk", "source.json", "a.wav", "b.wav"], true);
    l.run(
        &["mix-lanes", "source.json", "session.json", "a", "add", "b"],
        true,
    );
    l.run(&["share-plan", "session.json", "review.json"], true);
    let mut g: Value = serde_json::from_slice(&fs::read(l.file("review.json")).unwrap()).unwrap();
    assert_eq!(g["web_distribution"], false);
    assert_eq!(g["recipe_distribution"], false);
    g["title"] = "</title><script>alert(1)</script>".into();
    g["credit"] = "A & B".into();
    g["terms"] = "試聴".into();
    g["mix_distribution"] = true.into();
    let export = |grant: &Value, name: &str, ok| {
        fs::write(l.file("review.json"), grant.to_string()).unwrap();
        l.run(&["share-web", "session.json", "review.json", name], ok)
    };
    export(&g, "no.zip", false);
    assert!(!l.file("no.zip").exists());
    g["web_distribution"] = true.into();
    let output = export(&g, "web.zip", true);
    let report: Value = serde_json::from_str(
        String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .last()
            .unwrap(),
    )
    .unwrap();
    let hash = report["sha256"].as_str().unwrap();
    let manifest = l.json(&["share-check", "web.zip", hash], true);
    assert_eq!(manifest["session"], false);
    assert_eq!(manifest["recipe"], false);
    let read = |z: &mut zip::ZipArchive<fs::File>, name: &str| {
        let mut bytes = vec![];
        z.by_name(name).unwrap().read_to_end(&mut bytes).unwrap();
        bytes
    };
    let open = |name: &str| zip::ZipArchive::new(fs::File::open(l.file(name)).unwrap()).unwrap();
    let mut z = open("web.zip");
    assert_eq!(z.len(), 4);
    let html = String::from_utf8(read(&mut z, "index.html")).unwrap();
    assert!(!html.contains("<script>alert"));
    assert!(html.contains("A &amp; B") && html.contains("script-src 'sha256-"));
    assert!(!html.contains("session.zip"));
    // The silent master can be identical to the selected silent take.
    // The muted alternate contains an impulse and must not be disclosed.
    let source: Value = serde_json::from_slice(&fs::read(l.file("session.json")).unwrap()).unwrap();
    let private_key = source["nodes"][1]["source"]["audio"]["sha256"]
        .as_str()
        .unwrap();
    assert!(g["complete_wav_files"].get(private_key).is_some());
    assert!(!html.contains(private_key) && !manifest.to_string().contains(private_key));
    fs::write(l.file("preview.wav"), read(&mut z, "listen.wav")).unwrap();
    let mut wav = hound::WavReader::open(l.file("preview.wav")).unwrap();
    assert_eq!(wav.spec().bits_per_sample, 16);
    assert!(wav.samples::<i16>().all(|s| s.unwrap() == 0));
    export(&g, "web.zip", false);
    l.run(&["share-check", "web.zip", hash], true);
    let mut bytes = fs::read(l.file("web.zip")).unwrap();
    bytes[99] ^= 1;
    fs::write(l.file("bad.zip"), bytes).unwrap();
    l.run(&["share-check", "bad.zip", hash], false);
    g["recipe_distribution"] = true.into();
    export(&g, "recipe.zip", true);
    let mut recipe_zip = open("recipe.zip");
    let recipe: Value = serde_json::from_slice(&read(&mut recipe_zip, "recipe.json")).unwrap();
    assert_eq!(recipe["format"], "smidja-recipe-1");
    assert_eq!(recipe["inserts"], serde_json::json!([]));
    assert!(!recipe.to_string().contains(private_key));
    g["recipe_distribution"] = false.into();
    g["project_distribution"] = true.into();
    export(&g, "no.zip", false);
    assert!(!l.file("no.zip").exists());
    for value in g["complete_wav_files"]
        .as_object_mut()
        .unwrap()
        .values_mut()
    {
        *value = true.into();
    }
    export(&g, "edit.zip", true);
    let mut z = open("edit.zip");
    fs::write(l.file("session.zip"), read(&mut z, "session.zip")).unwrap();
    assert_eq!(z.len(), 5);
    let mut nested = open("session.zip");
    assert_eq!(nested.len(), 4);
    nested.extract(l.file("restored")).unwrap();
    l.run(&["mix", "restored/session.json", "again.wav"], true);
    assert_eq!(
        fs::read(l.file("again.wav")).unwrap(),
        read(&mut z, "mix.wav")
    );
    g["session_sha256"] = "stale".into();
    export(&g, "stale.zip", false);
    assert!(!l.file("stale.zip").exists());
}

#[test]
fn guided_web_export_needs_explicit_distribution_consent() {
    use std::io::Write;
    use std::process::Stdio;
    let l = Lab::new();
    l.run(&["session-disk", "base.json", "a.wav"], true);
    for answer in ["", "WEB"] {
        let mut p = Command::new(env!("CARGO_BIN_EXE_smidja"))
            .current_dir(l.dir.path())
            .args(["share-guide", "base.json", "site.zip"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(p.stdin.take().unwrap(), "Song\nAuthor\nTerms\nn\n{answer}").unwrap();
        let result = p.wait_with_output().unwrap();
        assert_eq!(result.status.success(), !answer.is_empty());
        assert_eq!(l.file("site.zip").exists(), !answer.is_empty());
    }
}

#[test]
fn release_check_compares_versions_and_rejects_unlisted_or_changed_packages() {
    use sha2::{Digest, Sha256};
    let l = Lab::new();
    let v = env!("CARGO_PKG_VERSION");
    let set = |candidate: &str, target: &str| {
        let name = format!("smidja_{candidate}_amd64.deb");
        let data = serde_json::json!({"product":"smidja","version":candidate,"target":target,
            "files":{name.clone(): format!("{:x}",Sha256::digest(b"candidate"))}});
        fs::write(l.file("release.json"), data.to_string()).unwrap();
        fs::write(l.file(&name), b"candidate").unwrap();
        name
    };
    let system = "linux-x86_64";
    let check = |name: &str, ok| l.run(&["update-check", "release.json", name], ok);
    let name = set(v, "wrong-arch");
    check(&name, false);
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return;
    }
    for (target, state) in [
        ("0.1.0", "older_version"),
        (v, "same_version"),
        ("0.1000.0", "update_available"),
    ] {
        let name = set(target, system);
        let doc = l.json(&["update-check", "release.json"], true);
        assert_eq!(doc["status"], state);
        assert_eq!(doc["package_verified"], false);
        let doc = l.json(&["update-check", "release.json", &name], true);
        assert_eq!(doc["package_verified"], true);
        check("a.wav", false);
        fs::write(l.file(&name), b"corrupt").unwrap();
        check(&name, false);
    }
    let name = set("0.01.0", system);
    check(&name, false);
}
#[test]
fn report_is_local_redacted_and_never_overwrites_a_draft() {
    let l = Lab::new();
    let v = env!("CARGO_PKG_VERSION");
    assert_eq!(
        String::from_utf8(l.run(&["--version"], true).stdout)
            .unwrap()
            .trim(),
        format!("SMIDJA {v}")
    );
    let diagnostics = l.json(&["doctor"], true);
    assert_eq!(diagnostics["smidja"], v);
    assert!(diagnostics["optional_tools"]["ffmpeg"].is_boolean());
    l.run(&["bug-report", "draft.md"], true);
    let report = fs::read_to_string(l.file("draft.md")).unwrap();
    assert!(report.contains(v));
    assert!(!report.contains(l.dir.path().to_str().unwrap()));
    assert!(!report.contains("a.wav"));
    fs::write(l.file("draft.md"), b"private notes").unwrap();
    l.run(&["bug-report", "draft.md"], false);
    assert_eq!(fs::read(l.file("draft.md")).unwrap(), b"private notes");
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn release_signature_binds_manifest_namespace_key_and_download() {
    use sha2::{Digest, Sha256};
    let l = Lab::new();
    let ssh = |args: &[&str]| {
        assert!(
            Command::new("ssh-keygen")
                .args(args)
                .current_dir(l.dir.path())
                .status()
                .unwrap()
                .success()
        );
    };
    for key in ["release", "other"] {
        ssh(&["-q", "-t", "ed25519", "-N", "", "-f", key]);
    }
    let signed = |v: &str, namespace: &str, ok| {
        let name = format!("smidja_{v}_amd64.deb");
        fs::write(l.file(&name), b"checked").unwrap();
        let data = serde_json::json!({"product":"smidja","version":v,"target":"linux-x86_64",
            "files":{name.clone(): format!("{:x}",Sha256::digest(b"checked"))}})
        .to_string();
        fs::write(l.file("index"), &data).unwrap();
        ssh(&[
            "-q", "-Y", "sign", "-n", namespace, "-f", "release", "index",
        ]);
        let verify =
            |key: &str, pass| l.run(&["update-verify", "index", "index.sig", key, &name], pass);
        let result = verify("release.pub", ok);
        if ok {
            let report: Value = serde_json::from_slice(&result.stdout).unwrap();
            assert_eq!(report["signature_verified"], true);
            assert_eq!(report["package_verified"], true);
            assert_eq!(
                l.json(&["update-check", "index", &name], true)["signature_verified"],
                false
            );
            verify("other.pub", false);
            fs::write(l.file("index"), format!("{data}\n")).unwrap();
            verify("release.pub", false);
            fs::write(l.file("index"), data).unwrap();
            fs::write(l.file(&name), b"changed").unwrap();
            verify("release.pub", false);
        }
        fs::remove_file(l.file("index.sig")).unwrap();
        verify("release.pub", false);
    };
    signed(env!("CARGO_PKG_VERSION"), "smidja-release", true);
    signed("0.1.0", "smidja-release", false);
    signed("99.0.0", "other-product", false);
}

#[test]
fn full_session_edits_last_track_and_exports_all_stems() {
    for mode in ["session", "session-disk"] {
        let l = Lab::new();
        let mut args = vec![mode, "full.json"];
        args.extend(["a.wav"; 255]);
        args.push("b.wav");
        l.run(&args, true);
        l.run(&["mix-level", "full.json", "edited.json", "b", "0.5"], true);
        l.run(&["mix", "edited.json", "mix.wav"], true);
        let pcm = samples(l.file("mix.wav"));
        assert_eq!(pcm.len(), 2050);
        assert_eq!(pcm[2048], 500_000.0 / 8388608.);
        l.run(&["render-stems", "edited.json", "stems"], true);
        for file in ["master", "stem-256"] {
            assert_eq!(samples(l.file(&format!("stems/{file}.wav"))), pcm);
        }
        assert!(
            samples(l.file("stems/stem-128.wav"))
                .iter()
                .all(|x| *x == 0.)
        );
        l.run(
            &[
                "mix-route",
                "edited.json",
                "overflow.json",
                "bus",
                "Extra",
                "b",
            ],
            false,
        );
        args[1] = "overflow.json";
        args.push("b.wav");
        l.run(&args, false);
        assert!(!l.file("overflow.json").exists());
    }
}

#[test]
fn full_midi_session_round_trips_with_conductor_track() {
    let l = Lab::new();
    fs::write(
        l.file("part.musicxml"),
        include_bytes!("../examples/tempo.musicxml"),
    )
    .unwrap();
    let mut args = vec!["session-disk", "score.json"];
    args.extend(["part.musicxml"; 256]);
    l.run(&args, true);
    l.run(&["midi-export", "score.json", "all.mid"], true);
    l.run(&["session-disk", "import.json", "all.mid"], true);
    let doc: Value = serde_json::from_slice(&fs::read(l.file("import.json")).unwrap()).unwrap();
    assert_eq!(doc["nodes"].as_array().unwrap().len(), 256);
    assert_eq!(doc["nodes"][255]["id"], "Keys-256");
    l.run(&["session-disk", "bad.json", "a.wav", "all.mid"], false);
    assert!(!l.file("bad.json").exists());
}
