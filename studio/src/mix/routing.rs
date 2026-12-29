//! Edit explicit routes on a private candidate. The graph planner checks
//! duplicate destinations, empty buses, gain bounds and cycles before save.
use super::{Mix, Send, Source};
use anyhow::{Context, Result, bail, ensure};

impl Mix {
    pub(super) fn row(&self, id: &str) -> Result<usize> {
        self.nodes
            .iter()
            .position(|n| n.id == id)
            .with_context(|| format!("no track or bus named {id}"))
    }
    fn new_bus(&mut self, name: &str) -> Result<usize> {
        ensure!(
            self.nodes.iter().all(|n| n.id != name),
            "name already in use"
        );
        self.append(name, Source::Bus, None)?;
        let i = self.nodes.len() - 1;
        self.nodes[i].id = name.into();
        Ok(i)
    }
    pub fn route(&mut self, args: &[&str]) -> Result<()> {
        match args {
            ["bus", name, first, rest @ ..] => {
                let mut rows = vec![self.row(first)?];
                let dest = self.nodes[rows[0]]
                    .output
                    .clone()
                    .context("no main output")?;
                for id in rest {
                    let i = self.row(id)?;
                    ensure!(
                        !rows.contains(&i) && self.nodes[i].output.as_ref() == Some(&dest),
                        "select distinct tracks with the same output"
                    );
                    rows.push(i);
                }
                let bus = self.new_bus(name)?;
                self.nodes[bus].output = Some(dest);
                for i in rows {
                    self.nodes[i].output = Some((*name).into());
                }
            }
            ["aux", name, from, gain] => {
                let i = self.row(from)?;
                let level = gain.parse()?;
                let j = self.new_bus(name)?;
                // Default return goes to the same destination as the dry path.
                self.nodes[j].output = self.nodes[i]
                    .output
                    .clone()
                    .or_else(|| Some("master".into()));
                self.nodes[i].sends.push(Send {
                    pre: false,
                    to: (*name).into(),
                    level,
                });
            }
            ["output", from, to] => {
                let i = self.row(from)?;
                self.nodes[i].output = Some((*to).into());
            }
            ["tap", from, to, mode] => {
                let i = self.row(from)?;
                let send = self.nodes[i]
                    .sends
                    .iter_mut()
                    .find(|s| s.to == *to)
                    .context("no such send")?;
                send.pre = match *mode {
                    "pre" => true,
                    "post" => false,
                    _ => bail!("use pre or post"),
                };
            }
            ["send", from, to, gain] => {
                let i = self.row(from)?;
                let sends = &mut self.nodes[i].sends;
                let pos = sends.iter().position(|s| s.to == *to);
                if *gain == "remove" {
                    sends.remove(pos.context("no such send")?);
                } else {
                    let level = gain.parse()?;
                    if let Some(j) = pos {
                        sends[j].level = level
                    } else {
                        sends.push(Send {
                            pre: false,
                            to: (*to).into(),
                            level,
                        });
                    }
                }
            }
            ["remove-aux", name] => {
                let i = self.row(name)?;
                ensure!(
                    matches!(self.nodes[i].source, Source::Bus)
                        && self.nodes.iter().all(|n| n.output.as_deref() != Some(name)
                            && n.sidechain.as_deref() != Some(name)),
                    "only a dedicated return may be removed"
                );
                self.nodes.remove(i);
                for n in &mut self.nodes {
                    n.sends.retain(|s| s.to != *name);
                }
            }
            ["dissolve", name] => {
                let i = self.row(name)?;
                let n = &self.nodes[i];
                ensure!(
                    matches!(n.source, Source::Bus)
                        && n.insert.is_none()
                        && n.after.is_empty()
                        && n.trim.is_empty()
                        && n.sends.is_empty()
                        && n.level == 1.
                        && n.arrangement.unchanged(),
                    "only a neutral bus can be dissolved"
                );
                let output = n.output.clone().context("bus has no output")?;
                for node in &mut self.nodes {
                    ensure!(
                        node.sidechain.as_deref() != Some(name)
                            && node.sends.iter().all(|s| s.to != *name),
                        "bus has send or key references"
                    );
                    if node.output.as_deref() == Some(name) {
                        node.output = Some(output.clone());
                    }
                }
                self.nodes.remove(i);
            }
            _ => bail!("expected bus, aux, output, send, remove-aux or dissolve"),
        }
        Ok(())
    }
}
