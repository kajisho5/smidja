//! Create a local recipient preview. No uploads, project paths, history,
//! device profiles, native binaries or external scripts are included.
use crate::{
    mix::{Mix, Source},
    project,
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Grant {
    title: String,
    credit: String,
    terms: String,
    session_sha256: String,
    mix_distribution: bool,
    project_distribution: bool,
    complete_wav_files: BTreeMap<String, bool>,
}
fn template(m: &Mix) -> Result<Grant> {
    let mut files = BTreeMap::new();
    for n in &m.nodes {
        match &n.source {
            Source::Audio { sha256, .. } => {
                ensure!(
                    sha256.len() == 64 && sha256.bytes().all(|c| c.is_ascii_hexdigit()),
                    "bad asset name"
                );
                files.insert(sha256.clone(), false);
                for asset in n.arrangement.clips.iter().flatten().filter_map(|c| c.asset) {
                    files.insert(asset.key(), false);
                }
            }
            Source::Track { .. } => anyhow::bail!("render linked projects to local WAV first"),
            _ => {}
        }
    }
    Ok(Grant {
        title: String::new(),
        credit: String::new(),
        terms: String::new(),
        session_sha256: project::hash(&m.document()?),
        mix_distribution: false,
        project_distribution: false,
        complete_wav_files: files,
    })
}
pub fn plan(src: &Path, out: &Path) -> Result<()> {
    let m = Mix::read(src)?;
    m.check(src)?;
    let data = template(&m)?;
    project::publish(out, false, |f| Ok(serde_json::to_writer_pretty(f, &data)?))
}
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
fn checksum(p: &Path) -> Result<String> {
    let mut file = fs::File::open(p)?;
    crate::mix::multitrack::digest(&mut file)
}
fn index(grant: &Grant, fx: usize) -> String {
    let title = escape(&grant.title);
    let credit = escape(&grant.credit);
    let terms = escape(&grant.terms);
    let project = if grant.project_distribution {
        format!(
            r#"<section><h2>曲を開く <span lang="en">Open session</span></h2>
<p>フォルダーを丸ごと保存し、SMIDJAで <a href="session.json" download>session.json</a> を開きます。機材は{fx}種類です。</p>
<p lang="en">Keep the entire folder together. Open session.json with SMIDJA. Required plug-ins ({fx}) are listed in the manifest.</p></section>"#
        )
    } else {
        String::new()
    };
    format!(
        r#"<!doctype html><html lang="ja"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; media-src 'self' file:">
<title>{title} · SMIDJA</title><style>
body{{font:1rem/1.65 system-ui,sans-serif;background:#121619;color:#f5f7fa;max-width:46rem;padding:5vh 6vw;margin:auto;overflow-wrap:anywhere;color-scheme:dark}}
header,section{{padding:1.5rem 0;border-bottom:1px solid #434a51}}header{{letter-spacing:.2em}}h1{{font-size:clamp(2rem,7vw,4rem);line-height:1.15;margin-bottom:0}}h2{{font-size:1.2rem}}audio{{width:100%;margin:1rem 0}}a{{display:inline-block;padding:.6rem .25rem;color:#a7f0d3}}:focus-visible{{outline:3px solid #fcd678;outline-offset:3px}}span{{color:#b6c2cf;font-weight:400}}
</style><header>SMIDJA</header><main><h1>{title}</h1><p>{credit}</p>
<audio controls preload="metadata" aria-label="試聴 / Listen" src="mix.wav"></audio><a href="mix.wav" download>音声を保存 <span lang="en">Download WAV</span></a>
{project}<section><h2>利用条件 <span lang="en">Terms</span></h2><p>{terms}</p><a href="manifest.json">内容を確認 <span lang="en">Manifest</span></a></section></main></html>"#
    )
}
pub fn prepare(src: &Path, permission: &Path, out: &Path, plugins: &[&str]) -> Result<()> {
    let m = Mix::read(src)?;
    m.check(src)?;
    let expected = template(&m)?;
    let grant: Grant = serde_json::from_slice(&project::read_file(permission, 65536)?)?;
    ensure!(
        grant.session_sha256 == expected.session_sha256
            && grant
                .complete_wav_files
                .keys()
                .eq(expected.complete_wav_files.keys()),
        "session changed, check permissions again"
    );
    ensure!(
        grant.mix_distribution
            && [&grant.title, &grant.credit, &grant.terms]
                .iter()
                .all(|v| !v.trim().is_empty() && v.len() <= 4096),
        "need title, credit, terms and permission to distribute the mix"
    );
    ensure!(
        !grant.project_distribution || grant.complete_wav_files.values().all(|&v| v),
        "permission required for every complete WAV, including unused regions"
    );
    ensure!(!out.try_exists()?, "choose an unused folder");
    let parent = out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let stage = tempfile::tempdir_in(parent)?;
    let dir = stage.path();
    let mut fx = BTreeMap::new();
    let mut files = BTreeMap::new();
    if grant.project_distribution {
        for key in grant.complete_wav_files.keys() {
            let name = format!("asset-{key}.wav");
            let source = src.with_file_name(&name);
            ensure!(source.symlink_metadata()?.is_file(), "not a local WAV");
            let copy = dir.join(&name);
            fs::copy(&source, &copy)?;
            ensure!(checksum(&copy)? == *key, "asset changed");
            files.insert(name, key.clone());
        }
        for n in &m.nodes {
            for i in n.insert.iter().chain(&n.after) {
                if !i.bypassed {
                    fx.insert(&i.sha256, &i.product);
                }
            }
        }
        let project = dir.join("session.json");
        let mut portable = m.clone();
        for n in &mut portable.nodes {
            n.arrangement.frozen = None;
        }
        fs::write(&project, portable.document()?)?;
        files.insert("session.json".to_owned(), checksum(&project)?);
    }
    let audio = dir.join("mix.wav");
    let from = if grant.project_distribution {
        dir.join("session.json")
    } else {
        src.to_owned()
    };
    m.export(&from, &audio, plugins)?;
    files.insert("mix.wav".to_owned(), checksum(&audio)?);
    fs::write(dir.join("index.html"), index(&grant, fx.len()))?;
    let manifest = serde_json::json!({"title":grant.title,"credit":grant.credit,"terms":grant.terms,"files":files,"required_plugins":fx});
    fs::write(
        dir.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest)?,
    )?;
    fs::create_dir(out)?;
    for name in files
        .keys()
        .map(String::as_str)
        .chain(["manifest.json", "index.html"])
    {
        fs::hard_link(dir.join(name), out.join(name))?;
    }
    println!("{}", out.join("index.html").display());
    Ok(())
}
