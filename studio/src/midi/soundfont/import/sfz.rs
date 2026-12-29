//! Explicit, fail-closed sampler subset. Resolve relative WAVs only at import.
use super::*;
use std::{
    fs,
    path::{Component, PathBuf},
};

type Ops<'a> = BTreeMap<&'a str, &'a str>;
const MAX_REGIONS: usize = 2048;
fn parse(text: &str) -> Result<(&str, Vec<Ops<'_>>)> {
    let mut default_path = "";
    let mut levels: [Ops; 4] = Default::default();
    let mut regions = Vec::new();
    let mut current = None;
    for (i, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let mut line = line.split("//").next().unwrap().trim();
        while !line.is_empty() {
            if let Some(header) = line.strip_prefix('<') {
                let (name, rest) = header.split_once('>').context("Unclosed SFZ header")?;
                let level = match name {
                    "control" => 0,
                    "global" => 1,
                    "master" => 2,
                    "group" => 3,
                    "region" => 4,
                    _ => bail!("Unsupported SFZ header <{name}> at line {}", i + 1),
                };
                if level == 4 {
                    ensure!(regions.len() < MAX_REGIONS, "Too many SFZ regions");
                    regions.push(levels[3].clone());
                } else if level != 0 {
                    let inherited = levels[level - 1].clone();
                    levels[level..].fill(inherited);
                }
                current = Some(level);
                line = rest.trim_start();
                continue;
            }
            ensure!(
                !line.starts_with('#') && !line.starts_with('$'),
                "SFZ directives unsupported at line {}",
                i + 1
            );
            let (name, rest) = line
                .split_once('=')
                .with_context(|| format!("Expected SFZ opcode at line {}", i + 1))?;
            let name = name.trim();
            let rest = rest.trim_start();
            // A filename can contain spaces. Stop at the next opcode or header.
            let boundary = rest.find('<').unwrap_or(rest.len());
            let boundary = match rest[..boundary].find('=') {
                Some(eq) => rest[..eq]
                    .trim_end()
                    .rfind(char::is_whitespace)
                    .context("Missing SFZ value")?,
                None => boundary,
            };
            let val = rest[..boundary].trim();
            ensure!(
                !val.is_empty() && val.len() <= 4096,
                "Invalid SFZ value at line {}",
                i + 1
            );
            line = rest[boundary..].trim_start();
            let level = current.context("SFZ opcode before first header")?;
            if level == 0 {
                ensure!(name == "default_path", "Unsupported SFZ control {name}");
                default_path = val;
                continue;
            }
            let ops = if level == 4 {
                regions.last_mut().unwrap()
            } else {
                &mut levels[level]
            };
            match name {
                "key" => {
                    for k in ["lokey", "hikey", "pitch_keycenter"] {
                        ops.insert(k, val);
                    }
                }
                "sample" | "lokey" | "hikey" | "pitch_keycenter" | "lovel" | "hivel" | "volume"
                | "pan" | "transpose" | "tune" | "ampeg_attack" | "ampeg_release" | "loop_mode"
                | "loop_start" | "loop_end" => {
                    ops.insert(name, val);
                }
                _ => bail!("Unsupported SFZ opcode {name} at line {}", i + 1),
            }
            if level < 4 {
                let updated = ops.clone();
                levels[level + 1..].fill(updated);
            }
        }
    }
    ensure!(!regions.is_empty(), "No SFZ regions");
    Ok((default_path, regions))
}

fn key(value: &str) -> Result<u8> {
    let n = if let Ok(n) = value.parse::<i32>() {
        n
    } else {
        let mut chars = value.chars();
        let base = match chars.next().map(|c| c.to_ascii_uppercase()) {
            Some('C') => 0,
            Some('D') => 2,
            Some('E') => 4,
            Some('F') => 5,
            Some('G') => 7,
            Some('A') => 9,
            Some('B') => 11,
            _ => bail!("Invalid SFZ key {value}"),
        };
        let (accidental, octave) = match chars.as_str().as_bytes().first() {
            Some(b'#') => (1, &chars.as_str()[1..]),
            Some(b'b') => (-1, &chars.as_str()[1..]),
            _ => (0, chars.as_str()),
        };
        (i32::from(octave.parse::<i8>()?) + 1) * 12 + base + accidental
    };
    ensure!((0..=127).contains(&n), "SFZ note out of range");
    Ok(n as u8)
}
fn path(root: &Path, dir: &str, file: &str) -> Result<PathBuf> {
    let mut p = root.to_owned();
    for name in [dir, file] {
        let name = name.replace('\\', "/");
        ensure!(
            !name.contains(':') && name.split_whitespace().all(|s| !s.starts_with('#')),
            "Unsupported SFZ path"
        );
        for component in Path::new(&name).components() {
            match component {
                Component::CurDir => continue,
                Component::Normal(name) => p.push(name),
                _ => bail!("SFZ sample must be under the instrument directory"),
            }
            ensure!(
                !p.symlink_metadata()?.is_symlink(),
                "SFZ sample symlink unsupported"
            );
        }
    }
    ensure!(
        p.is_file()
            && p.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("wav")),
        "Expected a local SFZ WAV sample"
    );
    Ok(p)
}

struct Wave {
    rate: u32,
    frames: usize,
    starts: Vec<usize>,
}
fn wave(file: &Path, pcm: &mut Vec<u8>) -> Result<Wave> {
    let mut reader = hound::WavReader::open(file)?;
    let s = reader.spec();
    let frames = reader.duration() as usize;
    let channels = s.channels as usize;
    ensure!(
        (1..=2).contains(&channels) && (8000..=192000).contains(&s.sample_rate) && frames >= 2,
        "Expected mono/stereo WAV, 8–192 kHz"
    );
    ensure!(
        pcm.len() + channels * 2 * (frames + GUARD) <= MAX,
        "SFZ sample size limit"
    );
    let starts = (0..channels)
        .map(|c| pcm.len() / 2 + c * (frames + GUARD))
        .collect::<Vec<_>>();
    pcm.resize(pcm.len() + channels * 2 * (frames + GUARD), 0);
    let mut store = |i: usize, x: i16| {
        let at = (starts[i % channels] + i / channels) * 2;
        pcm[at..at + 2].copy_from_slice(&x.to_le_bytes());
    };
    match s.sample_format {
        hound::SampleFormat::Int => {
            ensure!(
                matches!(s.bits_per_sample, 8 | 16 | 24 | 32),
                "Unsupported WAV bit depth"
            );
            for (i, x) in reader.samples::<i32>().enumerate() {
                store(i, ((i64::from(x?) << 16) >> s.bits_per_sample) as i16);
            }
        }
        hound::SampleFormat::Float => {
            for (i, x) in reader.samples::<f32>().enumerate() {
                let x = x?;
                ensure!(
                    x.is_finite() && x.abs() <= 1.,
                    "Invalid or clipped float sample"
                );
                store(i, (x * 32768.).round() as i16);
            }
        }
    }
    Ok(Wave {
        rate: s.sample_rate,
        frames,
        starts,
    })
}

#[derive(Default)]
struct Builder {
    pcm: Vec<u8>,
    waves: BTreeMap<PathBuf, Wave>,
    headers: Vec<u8>,
    bags: Vec<u8>,
    gens: Vec<u8>,
}
fn pair(v: &mut Vec<u8>, code: u16, val: i16) {
    v.extend_from_slice(&code.to_le_bytes());
    v.extend_from_slice(&val.to_le_bytes());
}
impl Builder {
    fn region(&mut self, root: &Path, dir: &str, ops: &Ops) -> Result<()> {
        let file = path(root, dir, ops.get("sample").context("Missing SFZ sample")?)?;
        let w = match self.waves.entry(file.clone()) {
            std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::btree_map::Entry::Vacant(e) => e.insert(wave(&file, &mut self.pcm)?),
        };
        let get = |k: &str, default: &'static str| ops.get(k).copied().unwrap_or(default);
        let lo = key(get("lokey", "0"))?;
        let hi = key(get("hikey", "127"))?;
        let center = key(get("pitch_keycenter", "60"))?;
        let lv = get("lovel", "0").parse::<u8>()?;
        let hv = get("hivel", "127").parse::<u8>()?;
        ensure!(
            lo <= hi && lv <= hv && hv <= 127,
            "Invalid SFZ key/velocity range"
        );
        let mode = match get("loop_mode", "no_loop") {
            "no_loop" => 0,
            "loop_continuous" => 1,
            "loop_sustain" => 3,
            m => bail!("Unsupported SFZ loop_mode {m}"),
        };
        let mut a = 0;
        let mut b = w.frames;
        if mode != 0 {
            a = ops
                .get("loop_start")
                .context("Explicit loop_start required")?
                .parse()?;
            b = ops
                .get("loop_end")
                .context("Explicit loop_end required")?
                .parse::<usize>()?
                .checked_add(1)
                .context("Invalid loop_end")?;
            ensure!(a < b && b - a >= 2 && b <= w.frames, "Invalid SFZ loop");
        } else {
            ensure!(
                !ops.contains_key("loop_start") && !ops.contains_key("loop_end"),
                "Explicit loop_mode required"
            );
        }
        let pan = get("pan", "0").parse::<f32>()?;
        let db = get("volume", "0").parse::<f32>()?;
        let tune = get("tune", "0").parse::<i16>()?;
        let transpose = get("transpose", "0").parse::<i16>()?;
        ensure!(
            (-100.0..=100.0).contains(&pan) && (w.starts.len() == 1 || pan == 0.),
            "Pan requires a mono sample and -100..100"
        );
        ensure!(
            (-57.6..=0.).contains(&db)
                && (-99..=99).contains(&tune)
                && (-120..=120).contains(&transpose),
            "SFZ gain or tuning out of range"
        );
        for (ch, &start) in w.starts.iter().enumerate() {
            let sample = (self.headers.len() / 46) as i16;
            self.headers.extend([0; 20]);
            for n in [
                start,
                start + w.frames,
                start + a,
                start + b,
                w.rate as usize,
            ] {
                self.headers.extend((n as u32).to_le_bytes());
            }
            self.headers.extend([center, 0, 0, 0, 1, 0]);
            pair(&mut self.bags, (self.gens.len() / 4) as u16, 0);
            let g = &mut self.gens;
            pair(g, 43, i16::from_le_bytes([lo, hi]));
            pair(g, 44, i16::from_le_bytes([lv, hv]));
            pair(
                g,
                17,
                if w.starts.len() == 2 {
                    [-500, 500][ch]
                } else {
                    (pan * 5.).round() as i16
                },
            );
            for (k, code) in [("ampeg_attack", 34), ("ampeg_release", 38)] {
                let t = get(k, "0").parse::<f32>()?;
                ensure!((0.0..=100.).contains(&t), "Invalid {k}");
                pair(
                    g,
                    code,
                    if t == 0. {
                        -12000
                    } else {
                        (1200. * t.log2()).round().max(-12000.) as i16
                    },
                );
            }
            // RustySynth applies 40% of initial attenuation (centibels).
            pair(g, 48, (-25. * db).round() as i16);
            pair(g, 51, transpose);
            pair(g, 52, tune);
            pair(g, 54, mode);
            pair(g, 53, sample);
        }
        Ok(())
    }
    fn build(mut self) -> Result<Vec<u8>> {
        let mut info = b"INFO".to_vec();
        push(&mut info, b"ifil", &[2, 0, 1, 0]);
        push(&mut info, b"ISFT", format!("{SFZ_TOOL}\0").as_bytes());
        push(&mut info, b"isng", b"EMU8000\0");
        push(&mut info, b"INAM", b"SMIDJA SFZ\0");
        // One patch, available on both melodic and percussion channels.
        let mut presets = [0; 114];
        for (i, name) in [b"SFZ".as_slice(), b"SFZ", b"EOP"].iter().enumerate() {
            presets[i * 38..i * 38 + name.len()].copy_from_slice(name);
            presets[i * 38 + 24] = i as u8;
        }
        presets[38 + 22] = 128;
        let mut inst = [0; 44];
        inst[..3].copy_from_slice(b"SFZ");
        inst[22..25].copy_from_slice(b"EOI");
        inst[42..].copy_from_slice(&((self.bags.len() / 4) as u16).to_le_bytes());
        pair(&mut self.bags, (self.gens.len() / 4) as u16, 0);
        pair(&mut self.gens, 0, 0);
        self.headers.extend([0; 46]);
        let mut params = b"pdta".to_vec();
        push(&mut params, b"phdr", &presets);
        push(&mut params, b"pbag", &[0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0]);
        push(&mut params, b"pmod", &[0; 10]);
        push(
            &mut params,
            b"pgen",
            &[41, 0, 0, 0, 41, 0, 0, 0, 0, 0, 0, 0],
        );
        push(&mut params, b"inst", &inst);
        push(&mut params, b"ibag", &self.bags);
        push(&mut params, b"imod", &[0; 10]);
        push(&mut params, b"igen", &self.gens);
        push(&mut params, b"shdr", &self.headers);
        finish(self.pcm, info, params)
    }
}
pub(super) fn compile(p: &Path) -> Result<Vec<u8>> {
    let data = project::read_file(p, 1024 * 1024)?;
    let (dir, regions) = parse(std::str::from_utf8(&data)?)?;
    let root = fs::canonicalize(p)?
        .parent()
        .context("No SFZ directory")?
        .to_owned();
    let mut builder = Builder::default();
    for (i, ops) in regions.iter().enumerate() {
        builder
            .region(&root, dir, ops)
            .with_context(|| format!("SFZ region {}", i + 1))?;
    }
    builder.build()
}
