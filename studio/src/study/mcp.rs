//! Local newline-delimited JSON-RPC. The process owner fixes the file,
//! selected track, bar range and output root before the client connects.
use super::*;
use std::io::{self, BufRead, Read};
const MAX_LINE: u64 = 65536;
fn tools() -> Value {
    json!({"tools":[
        {"name":"score_read","description":"Return complete notes and controller events in the allowed measures. Positions start at zero in this selection, 960 ticks per quarter. Indices start at 1.","inputSchema":{"type":"object","properties":{},"additionalProperties":false}},
        {"name":"score_recipe","description":"Simulate 1 to 16 score_preview operations on a private copy in order. Pass an array of arrays of strings, each starting with the operation name. No installation or direct apply.","inputSchema":{"type":"object","required":["steps"],"properties":{"steps":{"type":"array","minItems":1,"maxItems":16,"items":{"type":"array","minItems":1,"maxItems":6,"items":{"type":"string","maxLength":16}}}},"additionalProperties":false}},
        {"name":"score_preview","description":"Preview one edit in a new local folder. Use add START LENGTH KEY VELOCITY, set INDEX START LENGTH KEY VELOCITY, delete INDEX, quantize, or transpose SEMITONES. Numeric arguments are decimal strings. The user chooses whether to apply the patch.","inputSchema":{"type":"object","required":["operation","args"],"properties":{"operation":{"type":"string","enum":["add","set","delete","quantize","transpose"]},"args":{"type":"array","items":{"type":"string","maxLength":16},"maxItems":5}},"additionalProperties":false}}
    ]})
}

fn call(section: &Section<'_>, dir: &Path, count: &mut usize, p: &Value) -> Result<Value> {
    let args = &p["arguments"];
    match p["name"].as_str() {
        Some("score_read") if args.is_null() || args == &json!({}) => {
            Ok(json!({"grid":section.grid,"part":section.part,"ppq":midi::PPQ}))
        }
        Some("score_recipe") => {
            ensure!(
                *count < 16 && args.as_object().is_some_and(|o| o.len() == 1),
                "preview limit or invalid arguments"
            );
            let steps: Vec<Vec<String>> = serde_json::from_value(args["steps"].clone())?;
            *count += 1;
            let name = format!("proposal-{:02}", *count);
            let info = section.recipe(&dir.join(&name), &steps)?;
            Ok(
                json!({"folder":name,"levels":info,"files":["index.html","recipe.json","patch.json","before.wav","after.wav","levels.json"]}),
            )
        }
        Some("score_preview") => {
            ensure!(
                *count < 16 && args.as_object().is_some_and(|o| o.len() == 2),
                "preview limit or invalid arguments"
            );
            let mut op = vec![args["operation"].as_str().context("need operation")?];
            for a in args["args"].as_array().context("need args")? {
                op.push(a.as_str().context("use decimal strings")?)
            }
            *count += 1;
            let name = format!("proposal-{:02}", *count);
            let info = section.preview(&dir.join(&name), &op)?;
            Ok(
                json!({"folder":name,"levels":info,"files":["before.wav","after.wav","patch.json","levels.json"]}),
            )
        }
        _ => bail!("unsupported tool or parameters"),
    }
}
pub(super) fn serve(section: &Section<'_>, dir: &Path) -> Result<()> {
    fs::create_dir(dir)?;
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut count = 0;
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
                        reply["result"] = json!({"protocolVersion":version,"serverInfo":{"name":"smidja-score","version":env!("CARGO_PKG_VERSION")},"capabilities":{"tools":{}}});
                    }
                    "ping" => reply["result"] = json!({}),
                    "tools/list" => reply["result"] = tools(),
                    "tools/call" => {
                        let result = call(section, dir, &mut count, p);
                        let error = result.is_err();
                        let text = match result {
                            Ok(data) => data.to_string(),
                            Err(e) => {
                                eprintln!("score tool: {e:#}");
                                "Request rejected. Check the selection, note bounds, operation and preview limit.".into()
                            }
                        };
                        reply["result"] =
                            json!({"content":[{"type":"text","text":text}],"isError":error});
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
