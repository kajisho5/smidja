//! Local diagnostics and package preflight. Never read the active project,
//! invoke a downloader or run an installer from release metadata.
use crate::project;
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, env, fs, io::Write, path::Path};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

fn available(binary: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    env::var_os("PATH").is_some_and(|paths| {
        env::split_paths(&paths).any(|dir| {
            dir.is_absolute()
                && fs::metadata(dir.join(binary))
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
    })
}

pub fn diagnostics() -> Value {
    #[cfg(feature = "desktop")]
    let sdl = Some(sdl2::version::version().to_string());
    #[cfg(not(feature = "desktop"))]
    let sdl: Option<String> = None;
    let tools: BTreeMap<_, _> = [
        "ffmpeg",
        "ffprobe",
        "ssh-keygen",
        "pw-play",
        "pw-record",
        "pw-link",
        "arecord",
        "aplay",
    ]
    .into_iter()
    .map(|name| (name, available(name)))
    .collect();
    json!({"smidja":VERSION,"os":env::consts::OS,"arch":env::consts::ARCH,
        "desktop":cfg!(feature="desktop"),"sdl":sdl,"optional_tools":tools})
}

pub fn report(out: &Path) -> Result<()> {
    let summary = serde_json::to_string_pretty(&diagnostics())?;
    let text = format!(include_str!("report.md"), summary);
    project::publish(out, false, |file| Ok(file.write_all(text.as_bytes())?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Release {
    product: String,
    version: String,
    target: String,
    files: BTreeMap<String, String>,
}

fn numbers(input: &str) -> Result<[u32; 3]> {
    let parts = input
        .split('.')
        .map(|n| n.parse::<u32>())
        .collect::<Result<Vec<_>, _>>()?;
    let [a, b, c] = parts.as_slice() else {
        anyhow::bail!("expected major.minor.patch")
    };
    ensure!(format!("{a}.{b}.{c}") == input, "invalid version");
    Ok([*a, *b, *c])
}

pub fn check(path: &Path, package: Option<&Path>) -> Result<Value> {
    inspect(&project::read_file(path, 16384)?, package, false)
}

/// OpenSSH verifies exactly the bytes parsed below. Do not reopen the manifest
/// after verification, or let the download choose its own trust anchor.
pub fn verify(manifest: &Path, sig: &Path, public_key: &Path, package: &Path) -> Result<Value> {
    use std::process::{Command, Stdio};
    for file in [manifest, sig, public_key] {
        ensure!(
            file.symlink_metadata()?.is_file(),
            "expected a regular file"
        );
    }
    let bytes = project::read_file(manifest, 16384)?;
    let signature = project::read_file(sig, 8192)?;
    let key = project::read_file(public_key, 8192)?;
    let key = std::str::from_utf8(&key)?.trim();
    let mut fields = key.split_ascii_whitespace();
    ensure!(
        !key.contains(['\n', '\r']) && fields.next() == Some("ssh-ed25519"),
        "expected one trusted Ed25519 public key"
    );
    let encoded = fields.next().context("missing public key")?;
    ensure!(
        encoded
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b)),
        "invalid public key"
    );
    let tmp = tempfile::tempdir()?;
    let allowed = tmp.path().join("signers");
    let signed = tmp.path().join("signature");
    let input = tmp.path().join("manifest");
    fs::write(&allowed, format!("smidja ssh-ed25519 {encoded}\n"))?;
    fs::write(&signed, signature)?;
    fs::write(&input, &bytes)?;
    let result = Command::new("ssh-keygen")
        .args(["-Y", "verify", "-I", "smidja", "-n", "smidja-release", "-f"])
        .arg(allowed)
        .arg("-s")
        .arg(signed)
        .stdin(fs::File::open(input)?)
        .stdout(Stdio::null())
        .status()
        .context("OpenSSH ssh-keygen is required for release verification")?;
    ensure!(result.success(), "release signature verification failed");
    inspect(&bytes, Some(package), true)
}

fn inspect(bytes: &[u8], package: Option<&Path>, signed: bool) -> Result<Value> {
    let release: Release = serde_json::from_slice(bytes)?;
    let system = format!("{}-{}", env::consts::OS, env::consts::ARCH);
    ensure!(
        release.product == "smidja" && release.target == system && system == "linux-x86_64",
        "wrong product or platform"
    );
    let v = &release.version;
    let candidate = numbers(v)?;
    let installed = numbers(VERSION)?;
    let names = [
        format!("smidja_{v}_amd64.deb"),
        format!("SMIDJA-Linux-x86_64-{v}.tar.gz"),
    ];
    ensure!(
        !release.files.is_empty()
            && release.files.iter().all(|(key, hash)| names.contains(key)
                && hash.len() == 64
                && hash.bytes().all(|c| c.is_ascii_hexdigit())),
        "invalid release files"
    );
    let status = match candidate.cmp(&installed) {
        std::cmp::Ordering::Greater => "update_available",
        std::cmp::Ordering::Equal => "same_version",
        std::cmp::Ordering::Less => "older_version",
    };
    ensure!(
        !signed || candidate >= installed,
        "signed release is older than installed version"
    );
    if let Some(file) = package {
        ensure!(
            file.symlink_metadata()?.is_file(),
            "select a regular package"
        );
        let name = file
            .file_name()
            .and_then(|v| v.to_str())
            .context("invalid package name")?;
        let expected = release
            .files
            .get(name)
            .context("file not in this release")?;
        let actual = crate::mix::multitrack::digest(&mut fs::File::open(file)?)?;
        ensure!(
            actual.eq_ignore_ascii_case(expected),
            "package digest mismatch"
        );
    }
    Ok(
        json!({"installed":VERSION,"candidate":v,"status":status,"signature_verified":signed,"package_verified":package.is_some()}),
    )
}
