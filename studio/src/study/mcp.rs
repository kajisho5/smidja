//! Local newline-delimited JSON-RPC. The process owner fixes the file,
//! selected track, bar range and output root before the client connects.
use super::*;
use std::io::{self, BufRead, Read};
const MAX_LINE: u64 = 65536;
fn tools(audio: bool, drafts: bool) -> Value {
    let mut tools = json!({"tools":[
        {"name":"score_read","description":"Return complete notes and controller events in the allowed measures. Positions start at zero in this selection, 960 ticks per quarter. Indices start at 1.","inputSchema":{"type":"object","properties":{},"additionalProperties":false}},
        {"name":"score_recipe","description":"Simulate 1 to 16 score_preview operations on a private copy in order. Pass an array of arrays of strings, each starting with the operation name. No installation or direct apply.","inputSchema":{"type":"object","required":["steps"],"properties":{"steps":{"type":"array","minItems":1,"maxItems":16,"items":{"type":"array","minItems":1,"maxItems":6,"items":{"type":"string","maxLength":16}}}},"additionalProperties":false}},
        {"name":"score_preview","description":"Preview one edit in a new local folder. Use add START LENGTH KEY VELOCITY, set INDEX START LENGTH KEY VELOCITY, delete INDEX, quantize, or transpose SEMITONES. Numeric arguments are decimal strings. The user chooses whether to apply the patch.","inputSchema":{"type":"object","required":["operation","args"],"properties":{"operation":{"type":"string","enum":["add","set","delete","quantize","transpose"]},"args":{"type":"array","items":{"type":"string","maxLength":16},"maxItems":5}},"additionalProperties":false}}
    ]});
    if audio {
        tools["tools"].as_array_mut().unwrap().push(json!({
            "name":"score_listen",
            "description":"Listen to the most recent successful preview only. Use its folder ID, side and optional start_frame. Returns up to 2 seconds of WAV audio at 48000 Hz and a next_frame cursor, null at the end.",
            "inputSchema":{"type":"object","required":["folder","side"],"properties":{
                "folder":{"type":"string","pattern":"^proposal-[0-9]{2}$"},
                "side":{"type":"string","enum":["before","after"]},
                "start_frame":{"type":"integer","minimum":0}
            },"additionalProperties":false}
        }));
    }
    if drafts {
        tools["tools"].as_array_mut().unwrap().push(json!({
            "name":"score_draft",
            "description":"For an unsupported velocity edit, offer manual set steps or a reusable rule. Ask the user which they prefer. Trial only, never enable. Rules match inclusive MIDI keys and tick modulo every_ticks == offset. Scale velocity by percent, then add.",
            "inputSchema":{"type":"object","additionalProperties":false,"required":["name","permission","rules"],"properties":{
                "name":{"type":"string","maxLength":48},"permission":{"const":"selection.velocity","type":"string"},
                "rules":{"type":"array","minItems":1,"maxItems":16,"items":{"type":"object","additionalProperties":false,"required":["keys","every_ticks","offset","percent","add"],"properties":{
                    "keys":{"type":"array","minItems":2,"maxItems":2,"items":{"type":"integer","minimum":0,"maximum":127}},
                    "every_ticks":{"type":"integer","minimum":1},"offset":{"type":"integer","minimum":0},
                    "percent":{"type":"integer","minimum":0,"maximum":400},"add":{"type":"integer","minimum":-127,"maximum":127}
                }}}
            }}
        }));
    }
    tools
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Listen {
    folder: String,
    side: String,
    #[serde(default)]
    start_frame: usize,
}
struct Session {
    audio: bool,
    count: usize,
    latest: Option<(String, Preview)>,
}
pub(super) fn text(v: Value) -> Value {
    json!({"content":[{"type":"text","text":v.to_string()}],"isError":false})
}
impl Session {
    fn listen(&self, request: Listen) -> Result<Value> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        // Never resolve a client-supplied path or read a mutable preview file.
        let (name, preview) = self.latest.as_ref().context("preview first")?;
        ensure!(self.audio && name == &request.folder, "preview unavailable");
        let pcm = &preview.pcm[match request.side.as_str() {
            "before" => 0,
            "after" => 1,
            _ => bail!("unknown side"),
        }];
        let start = request.start_frame;
        ensure!(start < pcm.len(), "outside preview");
        let end = pcm.len().min(start + RATE as usize * 2);
        let mut bytes = Vec::new();
        let mut wav = hound::WavWriter::new(
            io::Cursor::new(&mut bytes),
            hound::WavSpec {
                channels: 2,
                sample_rate: RATE,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )?;
        for s in pcm[start..end].as_flattened() {
            wav.write_sample((s.clamp(-1., 1.) * 32767.).round() as i16)?;
        }
        wav.finalize()?;
        let meta = json!({"folder":name,"side":request.side,"start_frame":start,"frames":end-start,"next_frame":(end<pcm.len()).then_some(end),"rate":RATE});
        Ok(
            json!({"content":[{"type":"text","text":meta.to_string()},{"type":"audio","mimeType":"audio/wav","data":STANDARD.encode(bytes)}],"isError":false}),
        )
    }
    fn call(&mut self, section: &Section<'_>, dir: &Path, p: &Value) -> Result<Value> {
        let args = &p["arguments"];
        let steps: Vec<Vec<String>> = match p["name"].as_str() {
            Some("score_read") if args.is_null() || args == &json!({}) => {
                return Ok(text(
                    json!({"grid":section.grid,"part":section.part,"ppq":midi::PPQ}),
                ));
            }
            Some("score_listen") if self.audio => {
                return self.listen(serde_json::from_value(args.clone())?);
            }
            Some("score_recipe") if args.as_object().is_some_and(|o| o.len() == 1) => {
                serde_json::from_value(args["steps"].clone())?
            }
            Some("score_preview") if args.as_object().is_some_and(|o| o.len() == 2) => {
                let mut op = vec![
                    args["operation"]
                        .as_str()
                        .context("need operation")?
                        .to_owned(),
                ];
                op.extend(serde_json::from_value::<Vec<String>>(args["args"].clone())?);
                vec![op]
            }
            _ => bail!("unsupported tool or parameters"),
        };
        ensure!(self.count < 16, "preview limit");
        self.count += 1;
        let name = format!("proposal-{:02}", self.count);
        let preview = section.recipe(&dir.join(&name), &steps)?;
        let answer = text(
            json!({"folder":name,"levels":preview.info,"files":["index.html","recipe.json","patch.json","before.wav","after.wav","levels.json"]}),
        );
        if self.audio {
            self.latest = Some((name, preview));
        }
        Ok(answer)
    }
}
pub(super) fn serve(section: &Section<'_>, dir: &Path, audio: bool, drafts: bool) -> Result<()> {
    fs::create_dir(dir)?;
    let mut session = Session {
        audio,
        count: 0,
        latest: None,
    };
    rpc("smidja-score", tools(audio, drafts), |p| {
        if drafts && p["name"] == "score_draft" {
            ensure!(session.count < 16, "preview limit");
            session.count += 1;
            let name = format!("proposal-{:02}", session.count);
            let (preview, id, steps) =
                extension::draft(section, &dir.join(&name), p["arguments"].clone())?;
            if audio {
                session.latest = Some((name.clone(), preview));
            }
            return Ok(text(
                json!({"folder":name,"sha256":id,"permission":"selection.velocity","status":"trial only","manual_steps":steps}),
            ));
        }
        session.call(section, dir, p)
    })
}
pub(super) fn rpc(
    name: &str,
    catalog: Value,
    mut call: impl FnMut(&Value) -> Result<Value>,
) -> Result<()> {
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut line = vec![];
    loop {
        line.clear();
        let n = input
            .by_ref()
            .take(MAX_LINE + 1)
            .read_until(b'\n', &mut line)?;
        if n == 0 {
            break;
        }
        ensure!((n as u64) <= MAX_LINE, "MCP request too large");
        let request = serde_json::from_slice::<Value>(&line);
        let mut reply = json!({"jsonrpc":"2.0","id":null});
        match request {
            Err(_) => reply["error"] = json!({"code":-32700,"message":"Parse error"}),
            Ok(r) if r["jsonrpc"] != "2.0" || !r["method"].is_string() => {
                reply["error"] = json!({"code":-32600,"message":"Invalid request"})
            }
            Ok(r) => {
                let Some(id) = r.get("id") else { continue };
                reply["id"] = id.clone();
                let p = &r["params"];
                match r["method"].as_str().unwrap() {
                    "initialize" => {
                        let version = p["protocolVersion"]
                            .as_str()
                            .filter(|s| {
                                matches!(
                                    *s,
                                    "2024-11-05" | "2025-03-26" | "2025-06-18" | "2025-11-25"
                                )
                            })
                            .unwrap_or("2025-06-18");
                        reply["result"] = json!({"protocolVersion":version,"serverInfo":{"name":name,"version":env!("CARGO_PKG_VERSION")},"capabilities":{"tools":{}}});
                    }
                    "ping" => reply["result"] = json!({}),
                    "tools/list" => reply["result"] = catalog.clone(),
                    "tools/call" => {
                        reply["result"]=call(p).unwrap_or_else(|e|{
                            eprintln!("{name} tool: {e:#}");
                            json!({"content":[{"type":"text","text":"Request rejected. Check the selection, note bounds, operation, preview ID and permissions."}],"isError":true})
                        });
                    }
                    _ => reply["error"] = json!({"code":-32601,"message":"Method not found"}),
                }
            }
        }
        writeln!(output, "{reply}")?;
        output.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{Engine, engine::general_purpose::STANDARD};

    #[test]
    fn audio_is_opt_in_bounded_and_never_reads_the_output_folder() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut mix = Mix::empty();
        mix.import_midi(Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/examples/tempo.musicxml"
        )))?;
        let section = Section::new(&mix, "Keys", 2, 2)?;
        let mut session = Session {
            audio: false,
            count: 0,
            latest: None,
        };
        let preview = json!({"name":"score_preview","arguments":{"operation":"set","args":["1","0","1920","60","60"]}});
        let listen = |id: &str, side: &str, start: usize| json!({"name":"score_listen","arguments":{"folder":id,"side":side,"start_frame":start}});
        let call = |s: &mut Session, p: &Value| s.call(&section, dir.path(), p);
        call(&mut session, &preview)?;
        assert!(session.latest.is_none());
        assert!(call(&mut session, &listen("proposal-01", "after", 0)).is_err());
        session.audio = true;
        call(&mut session, &preview)?;
        let req = listen("proposal-02", "after", 0);
        let first = call(&mut session, &req)?;
        assert_eq!(first["content"][1]["type"], "audio");
        let bytes = STANDARD.decode(first["content"][1]["data"].as_str().unwrap())?;
        let pcm = audio::decode(&bytes)?;
        assert_eq!(pcm.len(), 96000);
        let path = dir.path().join("proposal-02/after.wav");
        let stored = audio::decode(&fs::read(&path)?)?;
        assert!(
            pcm.iter()
                .zip(&stored)
                .all(|(a, b)| (a[0] - b[0]).abs() < 0.00005)
        );
        fs::write(path, b"replaced")?;
        assert_eq!(first, call(&mut session, &req)?);
        let last = call(&mut session, &listen("proposal-02", "after", 96000))?;
        let details: Value = serde_json::from_str(last["content"][0]["text"].as_str().unwrap())?;
        assert_eq!(details["frames"], 48000);
        assert!(details["next_frame"].is_null());
        for invalid in [
            listen("../proposal-02", "after", 0),
            listen("proposal-02", "other", 0),
            listen("proposal-02", "before", 144000),
        ] {
            assert!(call(&mut session, &invalid).is_err());
        }
        call(&mut session, &preview)?;
        assert!(call(&mut session, &req).is_err());
        Ok(())
    }
}
