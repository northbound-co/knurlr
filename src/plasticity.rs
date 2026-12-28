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
    /// A generator needs something from you first, like a selection. Scripts say it with `wait`.
    Waiting(String),
    /// A generator can't do what you picked. Scripts say it with `ask`.
    Asked(String),
    /// Plasticity is in the middle of something, or you started something while it was working.
    Busy,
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
        Some(message)
            if message.starts_with("Plasticity is busy")
                || message.contains("command was cancelled") =>
        {
            Err(Problem::Busy)
        }
        Some(message) => {
            let message = tidy(message);
            Err(if let Some(ours) = message.strip_prefix("Knurlr: ") {
                Problem::Asked(ours.to_owned())
            } else if let Some(ours) = message.strip_prefix("Knurlr waits: ") {
                Problem::Waiting(ours.to_owned())
            } else {
                Problem::Said(message)
            })
        }
        None => Ok(answer),
    }
}

/// "Uncaught Error: Too short (script.js:12)" becomes "Too short".
fn tidy(message: &str) -> String {
    let line = message.lines().next().unwrap_or(message);
    match line.strip_prefix("Uncaught Error: ") {
        Some(ours) => match ours
            .find("script.js:")
            .and_then(|place| ours[..place].rfind(" ("))
        {
            Some(end) => ours[..end].to_owned(),
            None => ours.to_owned(),
        },
        None => line.to_owned(),
    }
}

/// What Plasticity looks like right now. Asking for this doesn't disturb anything.
pub struct Moment {
    /// Changes whenever the document or the selection does.
    pub id: String,
    /// How many faces are selected.
    pub faces: u64,
    /// How many whole parts are selected.
    pub solids: u64,
}

/// `None` while you're in the middle of a command.
pub fn moment() -> Answer<Option<Moment>> {
    let status = call("status", json!({}))?;
    Ok(status["activeCommand"].is_null().then(|| Moment {
        id: format!("{} {}", status["revision"], status["selection"]),
        faces: status["selection"]["faces"].as_u64().unwrap_or(0),
        solids: status["selection"]["solids"].as_u64().unwrap_or(0),
    }))
}

/// Running a script kicks you out of whatever command you have open, so never do it then.
fn wait_your_turn() -> Answer<()> {
    moment()?.map(|_| ()).ok_or(Problem::Busy)
}

/// Builds the part, copies out its mesh, and lets Plasticity roll it back. Your document isn't touched.
pub fn preview(script: &str) -> Answer<Model> {
    wait_your_turn()?;
    let code = format!(
        "const previewing = true;\n{script}\n{}",
        r#"
const __pack = a => new Uint8Array(a.buffer, a.byteOffset, a.byteLength).toBase64();
return {
    faults: ev.faults(__bodies).states.length,
    told: __told,
    warned: __warned,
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
    let lines = |key: &str| -> Vec<String> {
        let mut lines = Vec::new();
        for line in value[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if !lines.iter().any(|seen| seen == line) {
                lines.push(line.to_owned());
            }
        }
        lines
    };
    model.told = lines("told");
    model.warned = lines("warned");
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

/// Builds the part for real, names it and selects it. Anything that `edits` keeps its name. It's one undo.
pub fn make(script: &str, name: &str, edits: bool) -> Answer<()> {
    wait_your_turn()?;
    let name_text = serde_json::to_string(name).context("That name can't be used")?;
    let finish = if edits {
        "selection.clear();\nselection.add(__bodies);".to_owned()
    } else {
        format!(
            "scene.rename(__bodies, {name_text});\nselection.clear();\nselection.add(__bodies);"
        )
    };
    let code = format!("const previewing = false;\n{script}\n{finish}\nreturn __bodies.length;");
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
        assert_eq!(
            tidy("Uncaught Error: Knurlr: Too short (M3) (ask script.js:6, script.js:40)"),
            "Knurlr: Too short (M3)"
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
            if generator.edits {
                continue;
            }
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
                match patiently(&generator.script(&values).unwrap()) {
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
                    Err(super::Problem::Asked(why)) => println!("{name}: {why}"),
                    Err(problem) => wrong.push(format!("{name}: {problem:?}")),
                }
            }
        }
        assert!(wrong.is_empty(), "These came out broken: {wrong:?}");
    }

    /// Someone may be using Plasticity while the tests run.
    fn patiently(script: &str) -> super::Answer<crate::view3d::Model> {
        for _ in 0..20 {
            match super::preview(script) {
                Err(super::Problem::Busy) => {
                    std::thread::sleep(std::time::Duration::from_millis(300))
                }
                answer => return answer,
            }
        }
        Err(super::Problem::Busy)
    }

    /// Threads pegs, holes, shoulders and a hollow tube, all at odd angles. Needs Plasticity open.
    #[test]
    #[ignore]
    fn threads_fit_whatever_wall_you_pick() {
        use super::Problem;
        use crate::generator::load_all;
        use serde_json::json;
        // Each one leaves its part in `made` and says which radius to pick.
        let frame = "const testAxis = unit([0.35, 0.2, 1]);\n\
             const testAt = h => ({ origins: testAxis.map(v => v * h * mm), xAxes: unit(cross([0, 0, 1], testAxis)), zAxes: testAxis });\n\
             const rod = (r, h, at = 0) => op.makeCylinders(r * mm, h * mm, testAt(at)).results;\n";
        let cases = [
            (
                "peg",
                "rod(4, 16)",
                4.0,
                json!({}),
                "8 mm wall: M8 coarse, 1.25 mm pitch",
            ),
            (
                "tapped hole",
                "cut(rod(9, 10), rod(3.4, 14, -2))",
                3.4,
                json!({}),
                "6.8 mm hole: M8 coarse, 1.25 mm pitch",
            ),
            (
                "blind hole",
                "cut(rod(9, 12), rod(2.5, 9, 3))",
                2.5,
                json!({}),
                "5 mm hole: M6 coarse, 1 mm pitch",
            ),
            (
                "shoulder",
                "join(rod(3, 14), rod(6, 4, -4))",
                3.0,
                json!({}),
                "6 mm wall: M6 coarse, 1 mm pitch",
            ),
            (
                "odd size",
                "rod(4.6, 14)",
                4.6,
                json!({}),
                "nuts won't fit this wall. For M10 coarse, make it 10 mm wide.",
            ),
            (
                "ten long",
                "rod(5, 30)",
                5.0,
                json!({"whole": false}),
                "10 mm wall: M10 coarse, 1.5 mm pitch",
            ),
            (
                "flipped",
                "rod(5, 30)",
                5.0,
                json!({"whole": false, "flip": true}),
                "10 mm wall: M10 coarse, 1.5 mm pitch",
            ),
            (
                "loose peg",
                "join(rod(4, 14), rod(7, 4, -4))",
                4.0,
                json!({"clearance": 0.3}),
                "8 mm wall: M8 coarse, 1.25 mm pitch",
            ),
            (
                "loose hole",
                "cut(rod(9, 10), rod(3.4, 14, -2))",
                3.4,
                json!({"clearance": 0.3}),
                "6.8 mm hole: M8 coarse, 1.25 mm pitch",
            ),
            (
                "tube",
                "cut(rod(5.4446, 40), rod(4.45435, 50, -5))",
                4.45435,
                json!({"thread": "Custom", "pitch": 1}),
                "bolts won't fit this hole.",
            ),
            (
                "thin tube",
                "cut(rod(5.4446, 40), rod(4.45435, 50, -5))",
                4.45435,
                json!({"thread": "Custom", "pitch": 2}),
                "There's only 0.99 mm of material around this hole, and these threads cut 1.08 mm deep, so they'd break through. Try Custom with a 1.5 mm pitch or finer, or make it thicker.",
            ),
            (
                "fine peg",
                "rod(4, 16)",
                4.0,
                json!({"thread": "Fine"}),
                "8 mm wall: M8 fine, 1 mm pitch",
            ),
            (
                "fine hole",
                "cut(rod(9, 10), rod(3.5, 14, -2))",
                3.5,
                json!({"thread": "Fine"}),
                "7 mm hole: M8 fine, 1 mm pitch",
            ),
            (
                "coarse hole, fine thread",
                "cut(rod(9, 10), rod(3.4, 14, -2))",
                3.4,
                json!({"thread": "Fine"}),
                "For M8 fine, make it 7 mm wide.",
            ),
            (
                "8 mm hole",
                "cut(rod(9, 10), rod(4, 14, -2))",
                4.0,
                json!({}),
                "An M8 bolt just slides through this hole. For M8 coarse, make it 6.8 mm wide.",
            ),
            (
                "custom that's standard",
                "rod(4, 16)",
                4.0,
                json!({"thread": "Custom", "pitch": 1}),
                "8 mm wall: M8 fine, 1 mm pitch",
            ),
            (
                "custom that isn't",
                "rod(4, 16)",
                4.0,
                json!({"thread": "Custom", "pitch": 2.2}),
                "It only fits a part made to match.",
            ),
            (
                "already threaded",
                "threadedRod({ radius: 4 * mm, pitch: 1.25 * mm, bottom: 0, top: 16 * mm })",
                4.0,
                json!({}),
                "This wall already has threads",
            ),
            (
                "fine fits",
                "cut(rod(6, 40), rod(5.1, 50, -5))",
                6.0,
                json!({}),
                "This wall is only 0.9 mm thick, and these threads cut 0.95 mm deep, so they'd break through. Switch to Fine, or make it thicker.",
            ),
            ("too short", "rod(4, 1)", 4.0, json!({}), "too short"),
        ];
        let generator = load_all()
            .unwrap()
            .into_iter()
            .find(|found| found.edits)
            .unwrap();
        let mut wrong = Vec::new();
        for (name, part, radius, changes, expected) in cases {
            let mut values = generator.defaults();
            values.extend(changes.as_object().unwrap().clone());
            let script = generator.script(&values).unwrap();
            for previewing in [true, false] {
                let fixture = format!(
                    "const testPart = {part};\nconst testFaces = list(find.faces(testPart).faces).filter(f => \
                     {{ const r = ev.radii([f]).radii; return r.length && Math.abs(r[0] - {radius} * mm) < 1e-8; }});\n"
                );
                let script = script
                    .replace("selection.faces", "testFaces")
                    .replace(
                        "if (previewing &&",
                        if previewing {
                            "if (true &&"
                        } else {
                            "if (false &&"
                        },
                    )
                    .replacen(
                        "const settings =",
                        &format!("{frame}{fixture}const settings ="),
                        1,
                    );
                let started = std::time::Instant::now();
                let said = match patiently(&script) {
                    Ok(model) if model.faults > 0 => format!("{} faults", model.faults),
                    Ok(model) => [model.told, model.warned].concat().join(", "),
                    Err(Problem::Asked(why)) => why,
                    Err(problem) => format!("{problem:?}"),
                };
                println!(
                    "{name} (cutaway {previewing}): {said}, {} ms",
                    started.elapsed().as_millis()
                );
                if !said.contains(expected) {
                    wrong.push(format!("{name}: {said}"));
                }
            }
        }
        assert!(wrong.is_empty(), "These came out wrong: {wrong:#?}");
    }
}
