//! Talks to Plasticity's MCP server. Everything here blocks, so call it from a background thread.

use crate::view3d::Model;
use anyhow::Context as _;
use base64::Engine as _;
use serde_json::{Value, json};
use std::time::Duration;

/// Where Plasticity listens. Set `KNURLR_PLASTICITY` to look somewhere else.
fn address() -> String {
    std::env::var("KNURLR_PLASTICITY").unwrap_or_else(|_| "http://127.0.0.1:8982/mcp".into())
}

#[derive(Debug, Clone, PartialEq)]
pub enum Problem {
    /// Nobody answered. Plasticity is closed, or its MCP server is off.
    Offline,
    /// Plasticity answered, and it wasn't happy. Also what a generator says with `throw`.
    Said(String),
}

impl From<anyhow::Error> for Problem {
    fn from(error: anyhow::Error) -> Self {
        Problem::Said(format!("{error:#}"))
    }
}

type Answer<T> = Result<T, Problem>;

fn call(tool: &str, arguments: Value) -> Answer<Value> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(2)))
        .timeout_global(Some(Duration::from_secs(120)))
        .http_status_as_error(false)
        .proxy(None)
        .build()
        .into();
    let mut reply = agent
        .post(address())
        .header("Accept", "application/json, text/event-stream")
        .send_json(json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": tool, "arguments": arguments },
        }))
        .map_err(|_| Problem::Offline)?;
    let text = reply
        .body_mut()
        .with_config()
        .limit(512 * 1024 * 1024)
        .read_to_string()
        .map_err(|error| Problem::Said(error.to_string()))?;
    let reply: Value =
        serde_json::from_str(&text).context("Plasticity sent something unreadable")?;
    if let Some(message) = reply["error"]["message"].as_str() {
        return Err(Problem::Said(message.to_owned()));
    }
    let text = reply["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or("{}");
    let Ok(answer) = serde_json::from_str::<Value>(text) else {
        return Err(Problem::Said(text.to_owned()));
    };
    match answer["error"].as_str() {
        Some(message) => Err(Problem::Said(tidy(message))),
        None => Ok(answer),
    }
}

/// "Uncaught Error: Too short (script.js:12)" becomes "Too short".
fn tidy(message: &str) -> String {
    let line = message.lines().next().unwrap_or(message);
    match line.strip_prefix("Uncaught Error: ") {
        Some(ours) => match ours.rfind(" (script.js") {
            Some(end) => ours[..end].to_owned(),
            None => ours.to_owned(),
        },
        None => line.to_owned(),
    }
}

pub fn is_up() -> bool {
    call("status", json!({})).is_ok()
}

/// Builds the part, copies out its mesh, and lets Plasticity roll it back. Your document isn't touched.
pub fn preview(script: &str) -> Answer<Model> {
    let code = format!(
        "{script}\n{}",
        r#"
const __pack = a => new Uint8Array(a.buffer, a.byteOffset, a.byteLength).toBase64();
return {
    faults: ev.faults(__bodies).states.length,
    parts: __bodies.map(body => {
        const { faces } = render.facetFaces(body);
        const edges = render.facetEdges(body);
        return {
            positions: __pack(faces.positions), normals: __pack(faces.normals), indices: __pack(faces.indices),
            edges: __pack(edges.positions), groups: __pack(edges.groups),
        };
    }),
};"#
    );
    let answer = call(
        "execute",
        json!({ "code": code, "preview": true, "description": "Knurlr preview" }),
    )?;
    let value = &answer["value"];
    let mut model = Model::default();
    model.faults = value["faults"].as_u64().unwrap_or(0);
    for part in value["parts"].as_array().into_iter().flatten() {
        let floats = |key: &str| -> anyhow::Result<Vec<f32>> {
            Ok(words(&part[key])?.into_iter().map(f32::from_bits).collect())
        };
        model.add(
            &floats("positions")?,
            &floats("normals")?,
            &words(&part["indices"])?,
            &floats("edges")?,
            &words(&part["groups"])?,
        );
    }
    model.finish();
    Ok(model)
}

/// Builds the part for real, names it and selects it. It's one undo.
pub fn make(script: &str, name: &str) -> Answer<()> {
    let name_text = serde_json::to_string(name).context("That name can't be used")?;
    let code = format!(
        "{script}\nscene.rename(__bodies, {name_text});\nselection.clear();\nselection.add(__bodies);\nreturn __bodies.length;"
    );
    let task = call("beginTask", json!({ "title": format!("Knurlr: {name}") }))?;
    let task = task["taskId"].as_str().unwrap_or_default().to_owned();
    let made = call(
        "execute",
        json!({ "taskId": task, "code": code, "description": name }),
    );
    call("endTask", json!({ "taskId": task })).ok();
    made.map(|_| ())
}

fn words(packed: &Value) -> anyhow::Result<Vec<u32>> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(packed.as_str().unwrap_or_default())
        .context("Plasticity's mesh was garbled")?;
    Ok(bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::tidy;

    #[test]
    fn a_generators_own_message_comes_through_clean() {
        assert_eq!(
            tidy("Uncaught Error: Button heads start at M3 (script.js:40)"),
            "Button heads start at M3"
        );
        assert_eq!(tidy("Something else\nwith a trace"), "Something else");
    }

    /// Builds every size of every generator in the real thing. Needs Plasticity open:
    /// `cargo test -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn every_choice_makes_a_clean_part() {
        use crate::generator::{Kind, load_all};
        let mut wrong = Vec::new();
        for generator in load_all().unwrap() {
            let choices: Vec<_> = generator
                .settings
                .iter()
                .filter_map(|setting| match &setting.kind {
                    Kind::Choice { options, .. } => Some((setting.id.clone(), options.clone())),
                    _ => None,
                })
                .collect();
            for mut pick in 0..choices
                .iter()
                .map(|(_, options)| options.len())
                .product::<usize>()
            {
                let mut values = generator.defaults();
                for (id, options) in &choices {
                    values.insert(id.clone(), options[pick % options.len()].as_str().into());
                    pick /= options.len();
                }
                let name = generator.title(&values);
                let started = std::time::Instant::now();
                match super::preview(&generator.script(&values).unwrap()) {
                    Ok(model) => {
                        let [x, y, z] = model.size.map(|side| side * 1000.0);
                        let built = started.elapsed().as_millis();
                        let drawing = std::time::Instant::now();
                        crate::view3d::draw(&model, crate::view3d::Camera::default(), 1180, 1130);
                        let drawn = drawing.elapsed().as_millis();
                        println!(
                            "{name}: {x:.2} x {y:.2} x {z:.2} mm, built in {built} ms, drawn in {drawn} ms"
                        );
                        if model.faults > 0 {
                            wrong.push(name);
                        }
                    }
                    // A generator may turn down a size on purpose. Anything else is a bug.
                    Err(super::Problem::Said(why))
                        if ["start at", "too short"]
                            .iter()
                            .any(|ours| why.contains(ours)) =>
                    {
                        println!("{name}: {why}")
                    }
                    Err(problem) => wrong.push(format!("{name}: {problem:?}")),
                }
            }
        }
        assert!(wrong.is_empty(), "These came out broken: {wrong:?}");
    }
}
