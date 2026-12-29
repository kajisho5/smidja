//! Build local previews and permission-gated static web archives. No uploads.
//! Only explicit full project grants may include unedited source media.
mod web;
use crate::{
    mix::{Mix, Source},
    project,
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};
pub use web::{package, verify};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Grant {
    title: String,
    credit: String,
    terms: String,
    session_sha256: String,
    mix_distribution: bool,
    #[serde(default)]
    web_distribution: bool,
    #[serde(default)]
    recipe_distribution: bool,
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
                for asset in n.arrangement.all_clips().filter_map(|c| c.asset) {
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
        web_distribution: false,
        recipe_distribution: false,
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
fn check(src: &Path, permission: &Path) -> Result<(Mix, Grant)> {
    let m = Mix::read(src)?;
    m.check(src)?;
    let expected = template(&m)?;
    let grant: Grant = serde_json::from_slice(&project::read_file(permission, 5 * 1024 * 1024)?)?;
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
    Ok((m, grant))
}

fn render(
    m: &Mix,
    grant: &Grant,
    src: &Path,
    dir: &Path,
    plugins: &[&str],
) -> Result<BTreeMap<String, String>> {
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
    let manifest = serde_json::json!({"title":grant.title,"credit":grant.credit,"terms":grant.terms,"files":files,"required_plugins":fx});
    fs::write(
        dir.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest)?,
    )?;
    Ok(files)
}

pub fn prepare(src: &Path, permission: &Path, out: &Path, plugins: &[&str]) -> Result<()> {
    let (m, grant) = check(src, permission)?;
    ensure!(!out.try_exists()?, "choose an unused folder");
    let parent = out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let stage = tempfile::tempdir_in(parent)?;
    let dir = stage.path();
    let files = render(&m, &grant, src, dir, plugins)?;
    web::page(dir, &m, &grant, false)?;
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

// Keep this shortcut mix-only. The full session flow requires individual
// complete-file grants, which are impractical to review at a terminal prompt.
pub fn guide(src: &Path, out: &Path, plugins: &[&str]) -> Result<()> {
    use std::io::{self, Write};
    fn ask(prompt: &str) -> Result<String> {
        eprint!("{prompt} ");
        io::stderr().flush()?;
        let mut line = String::new();
        ensure!(io::stdin().read_line(&mut line)? > 0, "cancelled");
        let line = line.trim();
        ensure!(
            line.len() <= 4096 && !line.chars().any(char::is_control),
            "invalid input"
        );
        Ok(line.to_owned())
    }
    let m = Mix::read(src)?;
    m.check(src)?;
    let mut g = template(&m)?;
    eprintln!("SMIDJA / Web用ZIPを作成します。送信は行いません。");
    g.title = ask("作品名")?;
    g.credit = ask("作者・クレジット")?;
    g.terms = ask("利用条件")?;
    g.recipe_distribution = matches!(
        ask("使用中の機材名と設定値を掲載しますか？ [y/N]")?.as_str(),
        "y" | "Y"
    );
    eprintln!(
        "{} / {}\n{}\n収録するもの  試聴用音声、ダウンロード用の完成WAV、作品情報{}\n元の録音と編集用プロジェクトは含みません。",
        g.title,
        g.credit,
        g.terms,
        if g.recipe_distribution {
            "、機材設定"
        } else {
            ""
        }
    );
    ensure!(
        ask("完成音と掲載内容のWeb配布権限を確認できたら WEB と入力してください。")? == "WEB",
        "cancelled"
    );
    g.web_distribution = true;
    g.mix_distribution = true;
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("review.json");
    fs::write(&path, serde_json::to_vec(&g)?)?;
    package(src, &path, out, plugins)
}
