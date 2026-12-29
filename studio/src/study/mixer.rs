//! A grant names a single disk node. The client cannot load code, add
//! destinations, pick a source file, publish a project or hear other tracks.
use super::*;
use crate::mix::multitrack::Mixer;
#[derive(Deserialize, Serialize, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Step {
    Level {
        value: f32,
    },
    Pan {
        value: f32,
    },
    Mute {
        value: bool,
    },
    Send {
        slot: usize,
        value: f32,
    },
    Bypass {
        slot: usize,
        value: bool,
    },
    Control {
        slot: usize,
        key: String,
        value: f32,
    },
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Proposal {
    node: String,
    before: String,
    after: String,
    steps: Vec<Step>,
    undo: Vec<Step>,
    start: usize,
    end: usize,
}
fn change(m: &Mix, path: &Path, id: &str, steps: &[Step]) -> Result<(Mix, usize, Vec<Step>)> {
    ensure!(
        m.on_disk() && (1..=16).contains(&steps.len()),
        "select 1..16 steps in a disk session"
    );
    let mut next = m.clone();
    let (row, n) = next
        .nodes
        .iter_mut()
        .enumerate()
        .find(|(_, n)| n.id == id)
        .context("unknown node")?;
    let mut undo = Vec::new();
    use Step::*;
    use std::mem::replace;
    for step in steps {
        let index = |slot: usize| slot.checked_sub(1).context("slots start at 1");
        let inverse = match *step {
            Level { value } => {
                ensure!((0.0..=4.).contains(&value), "level");
                Level {
                    value: replace(&mut n.level, value),
                }
            }
            Pan { value } => {
                ensure!((-1.0..=1.).contains(&value), "pan");
                Pan {
                    value: replace(&mut n.arrangement.pan, value),
                }
            }
            Mute { value } => Mute {
                value: replace(&mut n.arrangement.mute, value),
            },
            Send { slot, value } => {
                ensure!((0.0..=4.).contains(&value), "send level");
                let s = n.sends.get_mut(index(slot)?).context("unknown send")?;
                Send {
                    slot,
                    value: replace(&mut s.level, value),
                }
            }
            Bypass { slot, .. } | Control { slot, .. } => {
                let mut chain = n.chain();
                let fx = chain
                    .cells
                    .get_mut(index(slot)?)
                    .and_then(Option::as_mut)
                    .context("missing insert")?;
                let old = if let Control { key, value, .. } = step {
                    let control = fx.values.get_mut(key).context("unknown parameter")?;
                    Control {
                        slot,
                        key: key.clone(),
                        value: replace(control, *value),
                    }
                } else if let Bypass { value, .. } = step {
                    Bypass {
                        slot,
                        value: replace(&mut fx.bypassed, *value),
                    }
                } else {
                    unreachable!()
                };
                chain.validate(n.sidechain.is_some())?;
                n.set_chain(&chain);
                old
            }
        };
        undo.push(inverse);
    }
    next.check(path)?;
    undo.reverse();
    Ok((next, row, undo))
}
pub fn candidate(m: &Mix, src: &Path, file: &Path, reverse: bool) -> Result<(Mix, usize)> {
    let p: Proposal = serde_json::from_slice(&project::read_file(file, 65536)?)?;
    let (from, to, ops, inverse) = if reverse {
        (&p.after, &p.before, &p.undo, &p.steps)
    } else {
        (&p.before, &p.after, &p.steps, &p.undo)
    };
    ensure!(digest(m)? == *from, "stale mix proposal");
    let (next, row, back) = change(m, src, &p.node, ops)?;
    ensure!(
        digest(&next)? == *to && back == *inverse,
        "invalid mix proposal"
    );
    Ok((next, row))
}
struct Grant<'a> {
    m: Mix,
    src: &'a Path,
    id: &'a str,
    start: usize,
    end: usize,
    plugins: &'a [&'a str],
}
impl Grant<'_> {
    fn preview(&self, dir: &Path, steps: Vec<Step>) -> Result<Value> {
        let (next, _, undo) = change(&self.m, self.src, self.id, &steps)?;
        let p = Proposal {
            node: self.id.to_owned(),
            before: digest(&self.m)?,
            after: digest(&next)?,
            steps,
            undo,
            start: self.start,
            end: self.end,
        };
        ensure!(p.before != p.after, "unchanged");
        let render = |mix: &Mix| -> Result<_> {
            let mut m = Mixer::open(self.src, mix, true, self.plugins)?;
            ensure!(self.start < m.len, "preview starts past end of mix");
            let mut audio = m.read(self.start, self.end.min(m.len) - self.start)?;
            audio.resize(self.end - self.start, [0.; 2]);
            Ok(audio)
        };
        let mut a = render(&self.m)?;
        let mut b = render(&next)?;
        // Preserve fader differences, including when only one source plays.
        let info = audition(dir, &mut a, &mut b, false)?;
        save(dir, "mix.patch.json", &p)?;
        Ok(info)
    }
}
pub fn run(args: &[&str]) -> Result<()> {
    match args {
        [op @ ("mix-apply" | "mix-revert"), src, file, dest] => {
            let src = Path::new(src);
            let m = Mix::read(src)?;
            let (next, _) = candidate(&m, src, Path::new(file), *op == "mix-revert")?;
            m.save_copy(src, Path::new(dest), &next)
        }
        [mode, src, id, start, end, out, rest @ ..] => {
            let (start, end) = (start.parse::<usize>()?, end.parse::<usize>()?);
            ensure!(
                start < end
                    && end - start <= RATE as usize * 60
                    && end <= crate::mix::multitrack::LIMIT,
                "choose up to 60 seconds"
            );
            let src = Path::new(src);
            let m = Mix::read(src)?;
            let dir = Path::new(out);
            let (recipe, plugins) = if *mode == "mix-preview" {
                let (file, plugins) = rest.split_first().context("missing recipe")?;
                (
                    Some(serde_json::from_slice(&project::read_file(
                        Path::new(file),
                        16384,
                    )?)?),
                    plugins,
                )
            } else {
                (None, rest)
            };
            let g = Grant {
                m,
                src,
                id,
                start,
                end,
                plugins,
            };
            if let Some(steps) = recipe {
                println!("{}", g.preview(dir, steps)?);
                return Ok(());
            }
            let node =
                g.m.nodes
                    .iter()
                    .find(|n| n.id == *id)
                    .context("unknown node")?;
            ensure!(g.m.on_disk() && *mode == "mix-mcp", "expected disk session");
            let tools = json!({"tools":[
                {"name":"mix_read","description":"Read settings for the granted node. No file or destination names.","inputSchema":{"type":"object","properties":{},"additionalProperties":false}},
                {"name":"mix_preview","description":"Preview 1..16 edits locally. level/send 0..4, pan -1..1, mute/bypass boolean, control numeric. Slots start at 1. User reviews mix.patch.json. No apply.","inputSchema":{"type":"object","required":["steps"],"additionalProperties":false,"properties":{"steps":{"type":"array","minItems":1,"maxItems":16,"items":{"type":"object","required":["op","value"],"properties":{"op":{"enum":["level","pan","mute","send","bypass","control"]},"value":{"type":["number","boolean"]},"slot":{"type":"integer","minimum":1},"key":{"type":"string"}},"additionalProperties":false}}}}}
            ]});
            fs::create_dir(dir)?;
            let mut count = 0;
            mcp::rpc("smidja-mixer", tools, |request| {
                let a = &request["arguments"];
                let result = match request["name"].as_str() {
                    Some("mix_read") if a.is_null() || a == &json!({}) => json!({
                        "level":node.level,"pan":node.arrangement.pan,"mute":node.arrangement.mute,
                        "sends":node.sends.iter().map(|s|s.level).collect::<Vec<_>>(),
                        "slots":node.chain().cells.iter().map(|c|c.as_ref().map(|f|json!({"controls":f.values,"bypass":f.bypassed}))).collect::<Vec<_>>()
                    }),
                    Some("mix_preview")
                        if count < 16 && a.as_object().is_some_and(|o| o.len() == 1) =>
                    {
                        count += 1;
                        let name = format!("proposal-{count:02}");
                        g.preview(
                            &dir.join(&name),
                            serde_json::from_value(a["steps"].clone())?,
                        )?;
                        json!({"folder":name,"file":"mix.patch.json"})
                    }
                    _ => bail!("invalid mixer request"),
                };
                Ok(mcp::text(result))
            })
        }
        _ => bail!("invalid mixer command"),
    }
}
