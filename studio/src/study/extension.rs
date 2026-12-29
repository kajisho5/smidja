//! A bounded interpreter for proposed velocity rules. No imports, host
//! functions, jumps, paths, plug-ins or writes. Output is ordinary score ops.
use super::*;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Program {
    name: String,
    permission: String,
    rules: Vec<Rule>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    keys: [u8; 2],
    every_ticks: usize,
    offset: usize,
    percent: u16,
    add: i16,
}
type Steps = Vec<Vec<String>>;
type Input = (usize, u8, u8);
const MAX_REQUEST: u64 = 1024 * 1024;

// A separate copy of SMIDJA interprets only this instruction set. There
// is no executable module in the request, nor a way to name any file.
pub fn worker() -> Result<()> {
    use std::io::{self, Read};
    let mut bytes = vec![];
    io::stdin().take(MAX_REQUEST + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= MAX_REQUEST, "too much data");
    let (program, notes): (Program, Vec<Input>) = serde_json::from_slice(&bytes)?;
    program.validate()?;
    ensure!(notes.len() <= midi::LIMIT, "too many notes");
    let values: Vec<_> = notes
        .into_iter()
        .map(|(tick, key, velocity)| {
            let mut v = i32::from(velocity);
            for r in &program.rules {
                if (r.keys[0]..=r.keys[1]).contains(&key) && tick % r.every_ticks == r.offset {
                    v = ((v * i32::from(r.percent) + 50) / 100 + i32::from(r.add)).clamp(1, 127);
                }
            }
            v as u8
        })
        .collect();
    serde_json::to_writer(io::stdout(), &values)?;
    Ok(())
}
impl Program {
    fn validate(&self) -> Result<()> {
        ensure!(
            self.permission == "selection.velocity"
                && (1..=48).contains(&self.name.len())
                && self
                    .name
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_')),
            "invalid name or permission"
        );
        ensure!((1..=16).contains(&self.rules.len()), "use 1..16 rules");
        for r in &self.rules {
            ensure!(
                r.keys[0] <= r.keys[1]
                    && r.keys[1] < 128
                    && r.offset < r.every_ticks
                    && r.every_ticks <= 64 * midi::PPQ
                    && r.percent <= 400
                    && (-127..=127).contains(&r.add),
                "invalid rule"
            );
        }
        Ok(())
    }
    fn execute(&self, notes: &[Note]) -> Result<Steps> {
        self.validate()?;
        use std::process::{Command, Stdio};
        let dir = tempfile::tempdir()?;
        let projection: Vec<Input> = notes.iter().map(|n| (n.at, n.key, n.velocity)).collect();
        let request = serde_json::to_vec(&(self, projection))?;
        ensure!(request.len() as u64 <= MAX_REQUEST, "trial too large");
        let mut child = Command::new(std::env::current_exe()?)
            .arg("--velocity-worker")
            .env_clear()
            .current_dir(dir.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let sent = child
            .stdin
            .take()
            .context("worker pipe")?
            .write_all(&request);
        let reply = child.wait_with_output()?;
        sent?;
        ensure!(reply.status.success(), "velocity trial failed");
        let values: Vec<u8> = serde_json::from_slice(&reply.stdout)?;
        ensure!(
            values.len() == notes.len() && values.iter().all(|v| (1..=127).contains(v)),
            "invalid trial response"
        );
        let mut ops = vec![];
        let mut current = notes.to_owned();
        // set reorders chords by pitch. Match by immutable position, pitch
        // and channel after each change, including unsorted input chords.
        for (n, v) in notes.iter().zip(values) {
            if v != n.velocity {
                ensure!(ops.len() < 16, "choose a smaller selection");
                let i = current
                    .iter()
                    .position(|x| x == n)
                    .context("ambiguous note")?;
                ops.push(vec![
                    "set".into(),
                    (i + 1).to_string(),
                    n.at.to_string(),
                    n.len.to_string(),
                    n.key.to_string(),
                    v.to_string(),
                ]);
                current[i].velocity = v;
                current.sort_by_key(|x| (x.at, x.key, x.channel));
            }
        }
        Ok(ops)
    }
}
pub(super) fn draft(
    section: &Section<'_>,
    out: &Path,
    value: Value,
) -> Result<(Preview, String, Steps)> {
    let code: Program = serde_json::from_value(value)?;
    let steps = code.execute(&section.part.notes)?;
    let preview = section.recipe(out, &steps)?;
    save(out, "extension.json", &code)?;
    let id = project::hash(&serde_json::to_vec_pretty(&code)?);
    Ok((preview, id, steps))
}
fn load(file: &Path, id: &str) -> Result<Program> {
    ensure!(
        file.symlink_metadata()?.is_file(),
        "regular extension file required"
    );
    let bytes = project::read_file(file, 16384)?;
    ensure!(
        project::hash(&bytes) == id,
        "review the exact extension first"
    );
    let p: Program = serde_json::from_slice(&bytes)?;
    p.validate()?;
    Ok(p)
}
fn slot(dir: &Path, id: &str) -> Result<std::path::PathBuf> {
    ensure!(
        id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid extension ID"
    );
    Ok(dir.join(format!("{id}.json")))
}
pub fn manage(args: &[&str]) -> Result<()> {
    match args {
        ["extension-enable", trial, dir, id, "selection.velocity"] => {
            let dir = Path::new(dir);
            let code = load(&Path::new(trial).join("extension.json"), id)?;
            let bytes = serde_json::to_vec_pretty(&code)?;
            ensure!(project::hash(&bytes) == *id, "unexpected format");
            fs::create_dir_all(dir)?;
            project::publish(&slot(dir, id)?, false, |f| Ok(f.write_all(&bytes)?))
        }
        ["extension-remove", dir, id] => {
            let file = slot(Path::new(dir), id)?;
            load(&file, id)?;
            Ok(fs::remove_file(file)?)
        }
        _ => bail!("explicit permission selection.velocity required"),
    }
}
pub(super) fn run(section: &Section<'_>, out: &Path, args: &[&str]) -> Result<()> {
    let id = match args {
        [file] => {
            draft(
                section,
                out,
                serde_json::from_slice(&project::read_file(Path::new(file), 16384)?)?,
            )?
            .1
        }
        [dir, id] => {
            let p = load(&slot(Path::new(dir), id)?, id)?;
            section.recipe(out, &p.execute(&section.part.notes)?)?;
            save(out, "extension.json", &p)?;
            (*id).to_owned()
        }
        _ => bail!("use a trial file or extension directory and ID"),
    };
    println!(
        "{}",
        json!({"sha256":id,"permission":"selection.velocity","review":["extension.json","recipe.json","index.html"]})
    );
    Ok(())
}
