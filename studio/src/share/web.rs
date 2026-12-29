//! Offline-first player and uploadable static archive. None of these commands
//! opens a socket. Keep the source session out of the web root.
use super::{Grant, Mix, check, checksum, escape, render};
use crate::{host, insert, project};
use anyhow::{Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, BufWriter},
    path::Path,
};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

const BINS: usize = 480;
const SCRIPT: &str = include_str!("player.js");
const STYLE: &str = include_str!("player.css");

fn archive<'a>(dir: &Path, file: &mut File, names: impl Iterator<Item = &'a str>) -> Result<()> {
    let mut zip = ZipWriter::new(file);
    for name in names {
        let mut src = File::open(dir.join(name))?;
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Stored)
            .large_file(src.metadata()?.len() >= u32::MAX as u64)
            .unix_permissions(0o644);
        zip.start_file(name, options)?;
        io::copy(&mut src, &mut zip)?;
    }
    zip.finish()?;
    Ok(())
}

pub fn package(src: &Path, permission: &Path, out: &Path, plugins: &[&str]) -> Result<()> {
    let (m, grant) = check(src, permission)?;
    ensure!(
        grant.web_distribution,
        "review and allow web_distribution first"
    );
    ensure!(
        out.extension().is_some_and(|s| s == "zip") && !out.try_exists()?,
        "choose a new .zip"
    );
    let parent = out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let stage = tempfile::tempdir_in(parent)?;
    let dir = stage.path();
    let sources = render(&m, &grant, src, dir, plugins)?;
    let mut names = vec!["index.html", "mix.wav", "listen.wav"];
    if grant.project_distribution {
        // The downloadable master lives beside the session archive.
        let manifest_path = dir.join("manifest.json");
        let mut inner: serde_json::Value = serde_json::from_slice(&fs::read(&manifest_path)?)?;
        inner["reference_mix_sha256"] = inner["files"]["mix.wav"].take();
        inner["files"].as_object_mut().unwrap().remove("mix.wav");
        fs::write(&manifest_path, serde_json::to_vec_pretty(&inner)?)?;
        project::publish(&dir.join("session.zip"), false, |f| {
            archive(
                dir,
                f,
                sources
                    .keys()
                    .map(String::as_str)
                    .filter(|&s| s != "mix.wav")
                    .chain(["manifest.json"]),
            )
        })?;
        names.push("session.zip");
    }
    page(dir, &m, &grant, true)?;
    if grant.recipe_distribution {
        names.push("recipe.json");
    }
    let files: BTreeMap<_, _> = names
        .iter()
        .map(|n| Ok((*n, checksum(&dir.join(n))?)))
        .collect::<Result<_>>()?;
    let manifest = json!({"format":"smidja-web-1","title":grant.title,"credit":grant.credit,
        "terms":grant.terms,"files":files,"recipe":grant.recipe_distribution,"session":grant.project_distribution});
    fs::write(
        dir.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest)?,
    )?;
    names.push("manifest.json");
    project::publish(out, false, |f| archive(dir, f, names.iter().copied()))?;
    println!(
        "{}",
        json!({"sha256":checksum(out)?,"files":names,"bytes":out.metadata()?.len()})
    );
    Ok(())
}

// Compare with the publisher's independently retained digest, never a value
// supplied by the archive itself. Check members without extracting any paths.
pub fn verify(path: &Path, expected: &str) -> Result<()> {
    let mut file = File::open(path)?;
    ensure!(
        crate::mix::multitrack::digest(&mut file)? == expected,
        "site digest mismatch"
    );
    let mut zip = zip::ZipArchive::new(file)?;
    ensure!((4..=6).contains(&zip.len()), "unexpected site contents");
    let manifest: serde_json::Value = {
        let entry = zip.by_name("manifest.json")?;
        ensure!(entry.size() <= 131072, "manifest too large");
        serde_json::from_reader(entry)?
    };
    let mut expected_names = vec!["index.html", "listen.wav", "mix.wav"];
    if manifest["recipe"] == true {
        expected_names.push("recipe.json");
    }
    if manifest["session"] == true {
        expected_names.push("session.zip");
    }
    ensure!(
        manifest["format"] == "smidja-web-1"
            && zip.len() == expected_names.len() + 1
            && manifest["files"]
                .as_object()
                .is_some_and(|m| m.len() == expected_names.len()),
        "invalid site manifest"
    );
    for name in expected_names {
        let mut f = zip.by_name(name)?;
        ensure!(
            f.is_file() && !f.is_symlink() && f.compression() == CompressionMethod::Stored,
            "invalid site entry"
        );
        let mut hash = Sha256::new();
        io::copy(&mut f, &mut hash)?;
        ensure!(
            manifest["files"][name] == format!("{:x}", hash.finalize()),
            "changed file {name}"
        );
    }
    println!("{manifest}");
    Ok(())
}

// One bounded-memory pass over the rendered master. Keep the original float
// samples in mix.wav. The preview is PCM16 for mobile decoders.
fn waveform(dir: &Path, web: bool) -> Result<(u32, String)> {
    let mut wav = hound::WavReader::open(dir.join("mix.wav"))?;
    let frames = wav.duration();
    ensure!(
        frames > 0 && wav.spec().channels == 2 && wav.spec().sample_rate == 48000,
        "expected stereo master"
    );
    let mut listen = if web {
        Some(hound::WavWriter::new(
            BufWriter::new(File::create(dir.join("listen.wav"))?),
            hound::WavSpec {
                channels: 2,
                sample_rate: 48000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )?)
    } else {
        None
    };
    let mut peaks = [0f32; BINS];
    for (i, s) in wav.samples::<f32>().enumerate() {
        let s = s?;
        ensure!(s.is_finite(), "non-finite master");
        let bin = (i / 2) * BINS / frames as usize;
        peaks[bin] = peaks[bin].max(s.abs());
        if let Some(out) = listen.as_mut() {
            out.write_sample((s * 32768.).round() as i16)?;
        }
    }
    if let Some(out) = listen {
        out.finalize()?;
    }
    let max = peaks.iter().copied().fold(1e-9, f32::max);
    let bins = peaks
        .iter()
        .map(|p| ((p / max * 255.).round() as u8).to_string())
        .collect::<Vec<_>>()
        .join(",");
    Ok((frames, bins))
}

fn label(ja: &str, en: &str) -> String {
    format!(r#"<span lang="ja">{ja}</span><span lang="en">{en}</span>"#)
}

// Only emit a positive list of public settings. No IDs chosen by the author,
// paths, automation points, cues, revision history or unplayed takes.
fn recipe(m: &Mix) -> Result<(String, Vec<serde_json::Value>)> {
    let mut rows = String::new();
    let mut settings = Vec::new();
    let mut count = 0;
    for (track, n) in m.nodes.iter().filter(|n| !n.arrangement.mute).enumerate() {
        for fx in n.insert.iter().chain(&n.after).filter(|f| !f.bypassed) {
            let (name, summary, curve) = match fx.product.as_str() {
                host::EQ => ("EQ", "frequency", "M2 27 Q30 27 40 14 T63 11 Q72 27 100 27"),
                host::COMP => ("Compressor", "threshold", "M2 33 L35 12 Q46 5 58 5 H100"),
                host::PRODUCT => ("Gain", "gain", "M2 31 L100 5"),
                host::BLADE => ("First Blade", "drive", "M2 30 Q27 30 47 16 T100 4"),
                host::LATE => ("Delay", "", "M2 29 V6 M28 29 V13 M54 29 V19 M80 29 V24"),
                host::DUCK => ("Ducking", "", "M2 6 H25 L33 30 Q40 7 100 6"),
                _ => continue,
            };
            count += 1;
            let mut detail = String::new();
            let mut hint = String::new();
            for control in insert::controls(&fx.product)? {
                let key = control.key;
                let value = fx.values[key];
                let unit = control.unit;
                let text = if unit == "Hz" && value >= 1000. {
                    format!("{} kHz", value / 1000.)
                } else {
                    format!("{value} {unit}")
                };
                if summary == key {
                    hint = text.clone();
                }
                let automated = if fx.automation.contains_key(key) {
                    label("（自動化あり）", " (automated)")
                } else {
                    String::new()
                };
                detail.push_str(&format!(
                    "<div><dt>{key}</dt><dd>{text}{automated}</dd></div>"
                ));
            }
            let number = track + 1;
            settings.push(
                json!({"track": number, "product":fx.product, "values":fx.values,
                    "automated":fx.automation.keys().collect::<Vec<_>>()}),
            );
            let track_label = label("トラック", "Track");
            rows.push_str(&format!(r##"<details><summary><span class="num">{count:02}</span><svg viewBox="0 0 102 35" aria-hidden="true"><path d="M1 1 V34 H101" stroke="#aaa"/><path d="{curve}" stroke="var(--accent)" stroke-width="2"/></svg><strong>{name}</strong><span class="hint">{hint}</span><svg class="icon"><use href="#down"/></svg></summary><div class="detail">{track_label} {number} · {}<dl>{detail}</dl></div></details>"##,escape(&fx.product)));
        }
    }
    Ok((rows, settings))
}

pub(super) fn page(dir: &Path, m: &Mix, grant: &Grant, web: bool) -> Result<()> {
    let title = escape(&grant.title);
    let credit = escape(&grant.credit);
    let terms = escape(&grant.terms);
    let (frames, peaks) = waveform(dir, web)?;
    let audio = if web { "listen.wav" } else { "mix.wav" };
    let seconds = frames / 48000;
    let duration = format!("{}:{:02}", seconds / 60, seconds % 60);
    let (rows, settings) = if grant.recipe_distribution {
        recipe(m)?
    } else {
        Default::default()
    };
    let (tab, info, selected) = if rows.is_empty() {
        ("hidden", "", "true")
    } else {
        ("", "hidden", "false")
    };
    let mut download = if !grant.project_distribution {
        String::new()
    } else if web {
        format!(
            r#"<a download href="session.zip">{}</a>"#,
            label("編集用プロジェクトを保存（ZIP）", "Download session (ZIP)")
        )
    } else {
        format!(
            r#"<a download href="session.json">{}</a>"#,
            label(
                "プロジェクトを開く（同じフォルダーの素材が必要）",
                "Open session (keep all assets together)"
            )
        )
    };
    if grant.recipe_distribution && web {
        let data = json!({"format":"smidja-recipe-1", "title":grant.title,"credit":grant.credit,
            "terms":grant.terms,"inserts":settings});
        fs::write(dir.join("recipe.json"), serde_json::to_vec_pretty(&data)?)?;
        download.push_str(&format!(
            r#"<a download href="recipe.json">{}</a>"#,
            label("機材設定を保存（JSON）", "Download settings (JSON)")
        ));
    }
    let script = SCRIPT;
    let style = STYLE;
    let hash = STANDARD.encode(Sha256::digest(script.as_bytes()));
    let html = format!(
        include_str!("player.html"),
        title = title,
        credit = credit,
        terms = terms,
        duration = duration,
        peaks = peaks,
        audio = audio,
        rows = rows,
        tab = tab,
        info = info,
        selected = selected,
        download = download,
        script = script,
        style = style,
        hash = hash
    );
    fs::write(dir.join("index.html"), html)?;
    Ok(())
}
