//! Assemble attribution from the actual resolved Linux build, never a previous bundle.
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use serde_json::json;
use std::{
    env, fs,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    version: String,
    license: Option<String>,
    source: Option<String>,
    manifest_path: PathBuf,
}

impl Package {
    fn dir(&self) -> &Path {
        self.manifest_path.parent().unwrap()
    }
}

fn copy(root: &Path, name: &str, dest: &Path) -> Result<()> {
    let src = root.join(name);
    let meta = src
        .symlink_metadata()
        .with_context(|| format!("missing {name}"))?;
    ensure!(meta.is_file() && meta.len() > 0, "invalid license {name}");
    let file = dest.join(name);
    fs::create_dir_all(file.parent().unwrap())?;
    fs::copy(src, file)?;
    Ok(())
}

fn volund(root: &Path, dest: &Path) -> Result<()> {
    for name in [
        "NOTICE",
        "LICENSE",
        "third_party/README.md",
        "third_party/clap/LICENSE",
        "third_party/vst3/LICENSE.txt",
        "third_party/geist/OFL.txt",
    ] {
        copy(root, name, dest)?;
    }
    Ok(())
}

fn collect(meta: &Path, fx: &Path, dest: &Path) -> Result<()> {
    let mut data: Metadata = serde_json::from_slice(&fs::read(meta)?)?;
    data.packages
        .sort_by(|a, b| (&a.name, &a.version).cmp(&(&b.name, &b.version)));
    let partner = |name: &str| {
        data.packages
            .iter()
            .find(|p| p.name == name)
            .map(Package::dir)
            .context("missing related package")
    };
    fs::create_dir(dest)?;
    let mut rows = Vec::new();
    for pkg in &data.packages {
        let name = &pkg.name;
        let version = &pkg.version;
        let Some(source) = &pkg.source else {
            ensure!(
                matches!(name.as_str(), "smidja" | "smidja-core"),
                "review local dependency {name}"
            );
            continue;
        };
        let license = pkg
            .license
            .as_deref()
            .context("missing license expression")?;
        let dir = dest.join(format!("{name}-{version}"));
        fs::create_dir(&dir)?;
        let root = pkg.dir();
        let mut found = false;
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            let file = entry.file_name();
            let file = file.to_str().context("invalid package filename")?;
            let upper = file.to_ascii_uppercase();
            let text = ["LICENSE", "LICENCE", "UNLICENSE", "COPYING"]
                .iter()
                .any(|s| upper.starts_with(s));
            if text || upper.starts_with("NOTICE") {
                copy(root, file, &dir)?;
                found |= text;
            }
        }
        match name.as_str() {
            "volund" => volund(root, &dir)?,
            "sdl2-sys" => {
                copy(partner("sdl2")?, "LICENSE", &dir)?;
                copy(root, "SDL/LICENSE.txt", &dir)?;
            }
            // These crate archives declare their license but omit its text.
            "com-scrape-types" if license.contains("Apache-2.0") => {
                copy(root, "Cargo.toml.orig", &dir)?;
                copy(partner("vst3")?, "LICENSE-APACHE", &dir)?;
            }
            // sinshu/rustysynth at 8aa60afb3c14be0fd53d3ef40ef44a7ff8b72a45, repository root.
            "rustysynth" if license == "MIT" && version == "1.3.8" => {
                fs::write(
                    dir.join("LICENSE.txt"),
                    include_str!("rustysynth-LICENSE.txt"),
                )?;
            }
            "midly" if license == "Unlicense" => {
                copy(root, "Cargo.toml.orig", &dir)?;
                copy(partner("memchr")?, "UNLICENSE", &dir)?;
            }
            "unicode-ident" => ensure!(
                dir.join("LICENSE-UNICODE").is_file(),
                "missing Unicode terms"
            ),
            _ if !found => bail!("review missing license for {name} {version}"),
            _ => (),
        }
        rows.push(json!({"name":name,"version":version,"license":license,"source":source}));
    }
    volund(fx, &dest.join("volund-fx"))?;
    rows.push(json!({"name":"volund-fx","license":"Apache-2.0","source":format!("https://github.com/kajisho5/volund#{}",include_str!("volund-rev").trim())}));
    let index = json!({"product":"smidja","version":env!("CARGO_PKG_VERSION"),"target":"linux-x86_64","dependencies":rows});
    fs::write(
        dest.join("dependencies.json"),
        serde_json::to_vec_pretty(&index)?,
    )?;
    println!("{} third-party entries", rows.len());
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).map(PathBuf::from).collect();
    let [meta, fx, dest] = args.as_slice() else {
        bail!("expected Cargo metadata, VOLUND source and output directory")
    };
    collect(meta, fx, dest)
}
