//! Compile supported instrument files once, outside playback. A project
//! always points at the resulting self-contained, content-addressed SF2.
use super::*;
use lewton::inside_ogg::OggStreamReader;

mod sfz;
const MAX: usize = 512 * 1024 * 1024;
pub(super) const SFZ_TOOL: &str = "SMIDJA SFZ sampler v1";
const GUARD: usize = 46;

#[cfg(feature = "desktop")]
pub fn accepts(p: &Path) -> bool {
    p.extension().is_some_and(|x| {
        ["sf2", "sf3", "sfz"]
            .iter()
            .any(|ext| x.eq_ignore_ascii_case(ext))
    })
}

pub(super) fn read(p: &Path) -> Result<Vec<u8>> {
    if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("sfz")) {
        return sfz::compile(p);
    }
    let bytes = project::read_file(p, MAX as u64)?;
    ensure!(
        bytes.get(..4) == Some(b"RIFF") && bytes.get(8..12) == Some(b"sfbk"),
        "Expected SF2, SF3 or SFZ"
    );
    // Some Linux distributions point default-GM.sf3 at an ordinary SF2.
    let info = list(&bytes[12..], b"INFO")?;
    let Ok(version) = find(info, b"ifil") else {
        // Preserve legacy banks lacking an optional version field.
        return Ok(bytes);
    };
    match word(version, 0)? {
        2 => Ok(bytes),
        3 => expand(&bytes),
        v => bail!("Unsupported SoundFont version {v}"),
    }
}

fn word(data: &[u8], pos: usize) -> Result<u16> {
    Ok(u16::from_le_bytes(
        data.get(pos..pos + 2)
            .context("Short SF header")?
            .try_into()?,
    ))
}
fn number(data: &[u8], pos: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(
        data.get(pos..pos + 4)
            .context("Short RIFF field")?
            .try_into()?,
    ) as usize)
}
fn chunks(mut bytes: &[u8]) -> impl Iterator<Item = Result<(&[u8], &[u8])>> {
    std::iter::from_fn(move || {
        if bytes.is_empty() {
            return None;
        }
        let data = std::mem::take(&mut bytes);
        Some((|| {
            let len = number(data, 4)?;
            let payload = data.get(8..8 + len).context("Invalid RIFF chunk length")?;
            bytes = &data[8 + len..];
            if len % 2 != 0 && bytes.first() == Some(&0) {
                bytes = &bytes[1..];
            }
            Ok((&data[..4], payload))
        })())
    })
}
fn find<'a>(data: &'a [u8], kind: &[u8]) -> Result<&'a [u8]> {
    for item in chunks(data) {
        let (tag, payload) = item?;
        if tag == kind {
            return Ok(payload);
        }
    }
    bail!("Missing {} chunk", String::from_utf8_lossy(kind))
}
fn list<'a>(data: &'a [u8], kind: &[u8; 4]) -> Result<&'a [u8]> {
    for item in chunks(data) {
        let (tag, payload) = item?;
        if tag == b"LIST" && payload.starts_with(kind) {
            return Ok(&payload[4..]);
        }
    }
    bail!("Missing {} list", String::from_utf8_lossy(kind))
}

fn push(buf: &mut Vec<u8>, tag: &[u8], data: &[u8]) {
    buf.extend_from_slice(tag);
    // RustySynth expects string lengths to include the trailing pad.
    buf.extend_from_slice(&(data.len().next_multiple_of(2) as u32).to_le_bytes());
    buf.extend_from_slice(data);
    if data.len() % 2 != 0 {
        buf.push(0);
    }
}

fn finish(pcm: Vec<u8>, info: Vec<u8>, params: Vec<u8>) -> Result<Vec<u8>> {
    ensure!(
        pcm.len() + info.len() + params.len() + 48 <= MAX,
        "Compiled sound bank exceeds 512 MiB"
    );
    let mut out = b"RIFF\0\0\0\0sfbk".to_vec();
    push(&mut out, b"LIST", &info);
    out.extend_from_slice(b"LIST");
    out.extend_from_slice(&((pcm.len() + 12) as u32).to_le_bytes());
    out.extend_from_slice(b"sdta");
    push(&mut out, b"smpl", &pcm);
    drop(pcm);
    push(&mut out, b"LIST", &params);
    let len = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&len.to_le_bytes());
    Ok(out)
}

// SF3 start/end fields are byte offsets into smpl. Loop offsets are relative
// to the decoded mono sample. SF2 uses absolute positions in 16-bit frames.
fn expand(bytes: &[u8]) -> Result<Vec<u8>> {
    ensure!(number(bytes, 4)? + 8 == bytes.len(), "Invalid SF3 size");
    let data = &bytes[12..];
    let mut info = b"INFO".to_vec();
    for item in chunks(list(data, b"INFO")?) {
        let (tag, payload) = item?;
        push(
            &mut info,
            tag,
            if tag == b"ifil" {
                &[2, 0, 1, 0]
            } else {
                payload
            },
        );
    }
    let source = find(list(data, b"sdta")?, b"smpl")?;
    let parameters = list(data, b"pdta")?;
    let mut headers = find(parameters, b"shdr")?.to_vec();
    ensure!(
        headers.len().is_multiple_of(46) && (2..=65536).contains(&(headers.len() / 46)),
        "Invalid SF3 sample count"
    );
    let count = headers.len() / 46 - 1;
    let mut pcm = Vec::new();
    for h in headers.as_chunks_mut::<46>().0.iter_mut().take(count) {
        let kind = word(h, 44)?;
        ensure!(
            kind & 16 != 0,
            "Mixed or uncompressed SF3 samples unsupported"
        );
        let raw = source
            .get(number(h, 20)?..number(h, 24)?)
            .context("Invalid SF3 sample range")?;
        ensure!(raw.starts_with(b"OggS"), "Expected Ogg Vorbis in SF3");
        let mut stream = OggStreamReader::new(Cursor::new(raw))?;
        ensure!(
            stream.ident_hdr.audio_channels == 1,
            "Expected mono SF3 stream per sample"
        );
        let start = pcm.len() / 2;
        while let Some(packet) = stream.read_dec_packet_itl()? {
            ensure!(
                pcm.len() + 2 * (packet.len() + GUARD) <= MAX,
                "SF3 decoded size limit"
            );
            pcm.extend(packet.into_iter().flat_map(i16::to_le_bytes));
        }
        // A short single-page stream may include padded final packet samples.
        let frames = usize::try_from(stream.get_last_absgp().context("Incomplete SF3 sample")?)?;
        ensure!(
            frames > 0 && frames <= pcm.len() / 2 - start,
            "Invalid SF3 frame count"
        );
        pcm.truncate((start + frames) * 2);
        let a = number(h, 28)?;
        let b = number(h, 32)?;
        ensure!(a <= frames && b <= frames, "SF3 loop outside sample");
        for (i, value) in [start, start + frames, start + a, start + b]
            .iter()
            .enumerate()
        {
            h[20 + 4 * i..24 + 4 * i].copy_from_slice(&(*value as u32).to_le_bytes());
        }
        h[44..].copy_from_slice(&(kind & !16).to_le_bytes());
        pcm.resize(pcm.len() + 2 * GUARD, 0);
    }
    let mut params = b"pdta".to_vec();
    for item in chunks(parameters) {
        let (tag, payload) = item?;
        push(
            &mut params,
            tag,
            if tag == b"shdr" { &headers } else { payload },
        );
    }
    finish(pcm, info, params)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    // sf3convert -z applied to the synthetic pulse from soundfont::tests::fixture.
    const PULSE: &[u8] = include_bytes!("import/pulse.sf3");
    #[test]
    fn compressed_bank_round_trip_and_invalid_offsets() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("test.sf3");
        fs::write(&path, PULSE)?;
        let converted = read(&path)?;
        let font = decode(&converted)?;
        assert_eq!(font.get_presets().len(), 2);
        assert!(font.get_wave_data().iter().any(|x| *x != 0));
        let shdr = find(list(&converted[12..], b"pdta")?, b"shdr")?;
        assert_eq!(number(shdr, 24)?, 4096);
        assert_eq!(number(shdr, 32)?, 4080);
        assert_eq!(word(shdr, 44)?, 1);
        assert_eq!(converted, read(&path)?);
        let mut damaged = PULSE.to_vec();
        let i = damaged.windows(4).position(|s| s == b"shdr").unwrap() + 8;
        damaged[i + 24..i + 28].fill(255);
        assert!(expand(&damaged).is_err());
        assert!(expand(&PULSE[..PULSE.len() - 1]).is_err());
        Ok(())
    }
    #[test]
    fn sfz_velocity_pan_and_loop_are_audible() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("pulse map.sfz");
        let mut w = hound::WavWriter::create(
            tmp.path().join("one pulse.wav"),
            hound::WavSpec {
                channels: 1,
                sample_rate: 48000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )?;
        for i in 0..4096 {
            w.write_sample(if i % 64 < 32 { 5000i16 } else { -5000i16 })?;
        }
        w.finalize()?;
        fs::write(
            &file,
            "<global> sample=one pulse.wav\n<group> key=C4 loop_mode=loop_sustain loop_start=64 loop_end=4031\n<region> hivel=64 pan=-100\n<region> lovel=65 pan=100",
        )?;
        let bytes = read(&file)?;
        fs::remove_file(tmp.path().join("one pulse.wav"))?;
        let font = decode(&bytes)?;
        assert_eq!(font.get_wave_data().len(), 4096 + GUARD);
        for (vel, key, expected) in [
            (64, 60, [true, false]),
            (65, 60, [false, true]),
            (100, 61, [false, false]),
        ] {
            let mut port = Port::new(&font)?;
            port.synth.note_on(0, key, vel);
            let (mut l, mut r) = ([0.; 8192], [0.; 8192]);
            port.synth.render(&mut l, &mut r);
            let active = |v: &[f32]| v[6400..].iter().any(|x| x.abs() > 0.0001);
            assert_eq!([active(&l), active(&r)], expected);
        }
        Ok(())
    }
    #[test]
    fn reject_unsupported_or_external_sfz_sources() -> Result<()> {
        let root = tempfile::tempdir()?;
        let sub = root.path().join("sub");
        fs::create_dir(&sub)?;
        let file = sub.join("input.sfz");
        let outside = root.path().join("outside.wav");
        fs::write(&outside, b"outside")?;
        std::os::unix::fs::symlink(&outside, sub.join("link.wav"))?;
        for src in [
            "<region> sample=../outside.wav",
            "<region> sample=link.wav",
            "<region> sample=/outside.wav",
            "<region> cutoff=100 sample=pulse.wav",
            "#include \"elsewhere.sfz\"",
        ] {
            fs::write(&file, src)?;
            let message = format!("{:#}", read(&file).unwrap_err());
            assert!(message.contains("SFZ"), "{message}");
        }
        Ok(())
    }
}
