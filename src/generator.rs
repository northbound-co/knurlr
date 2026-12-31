//! Generators are folders: a `generator.toml` that lists the settings, and a `script.js` that makes the part.

use anyhow::{Context as _, Result, bail};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

pub type Values = Map<String, Value>;

#[derive(Debug, Clone, Deserialize)]
pub struct Generator {
    pub name: String,
    /// What the part gets called in Plasticity. `{size}` becomes that setting's value.
    pub title: String,
    /// The Plasticity version it was last tested on.
    pub made_for: String,
    /// It changes what's selected in Plasticity instead of making a new part.
    #[serde(default)]
    pub edits: bool,
    /// What you have to click for that, like "round wall".
    #[serde(default)]
    pub works_on: String,
    /// What the button says, if "Make" and the title don't fit.
    pub button: Option<String>,
    /// Helper files from the `shared` folder.
    #[serde(default)]
    pub uses: Vec<String>,
    #[serde(rename = "setting")]
    pub settings: Vec<Setting>,
    #[serde(skip)]
    pub folder: PathBuf,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Setting {
    pub id: String,
    pub label: String,
    #[serde(flatten)]
    pub kind: Kind,
    /// Common values for a number, offered in a dropdown. Without them it gets a slider.
    #[serde(default)]
    pub picks: Vec<f64>,
    /// Where a number starts and what its dropdown offers, for each choice of the "units" setting.
    #[serde(default)]
    pub in_units: BTreeMap<String, InUnits>,
    /// Only show it while other settings have these values.
    #[serde(default)]
    pub show_if: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct InUnits {
    pub default: f64,
    pub picks: Vec<f64>,
}

/// How many millimeters are in one of these.
pub fn millimeters(units: &str) -> Option<f64> {
    match units {
        "mm" => Some(1.0),
        "cm" => Some(10.0),
        "in" => Some(25.4),
        _ => None,
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Kind {
    Choice {
        options: Vec<String>,
        default: String,
    },
    Number {
        min: f64,
        max: f64,
        step: f64,
        default: f64,
        #[serde(default)]
        unit: String,
    },
    Switch {
        default: bool,
    },
}

impl Setting {
    pub fn default_value(&self) -> Value {
        match &self.kind {
            Kind::Choice { default, .. } => default.as_str().into(),
            Kind::Number { default, .. } => (*default).into(),
            Kind::Switch { default } => (*default).into(),
        }
    }

    /// The common values to offer right now.
    pub fn picks(&self, values: &Values) -> &[f64] {
        values
            .get("units")
            .and_then(Value::as_str)
            .and_then(|units| self.in_units.get(units))
            .map_or(&self.picks, |found| &found.picks)
    }

    pub fn is_shown(&self, values: &Values) -> bool {
        self.show_if
            .iter()
            .all(|(id, wanted)| values.get(id) == Some(wanted))
    }
}

impl Generator {
    fn load(folder: &Path) -> Result<Self> {
        let file = folder.join("generator.toml");
        let text =
            fs::read_to_string(&file).with_context(|| format!("Can't read {}", file.display()))?;
        let mut generator: Generator = toml::from_str(&text)
            .with_context(|| format!("Something's off in {}", file.display()))?;
        generator.folder = folder.to_owned();
        Ok(generator)
    }

    pub fn defaults(&self) -> Values {
        self.settings
            .iter()
            .map(|setting| (setting.id.clone(), setting.default_value()))
            .collect()
    }

    /// Whether it has a "units" setting that can be set to this.
    pub fn takes_units(&self, units: &str) -> bool {
        self.settings.iter().any(|setting| {
            setting.id == "units"
                && matches!(&setting.kind, Kind::Choice { options, .. } if options.iter().any(|option| option == units))
        })
    }

    pub fn title(&self, values: &Values) -> String {
        let mut title = self.title.clone();
        for (id, value) in values {
            title = title.replace(&format!("{{{id}}}"), &plain(value));
        }
        title
    }

    /// The whole script, ready to run. It leaves the finished part in `__bodies`.
    pub fn script(&self, values: &Values) -> Result<String> {
        let mut script = String::new();
        for file in self.files() {
            if file.extension().is_some_and(|kind| kind == "js") && !file.ends_with("script.js") {
                script += &fs::read_to_string(&file)
                    .with_context(|| format!("Can't read {}", file.display()))?;
                script.push('\n');
            }
        }
        let body = fs::read_to_string(self.folder.join("script.js"))
            .context("This generator has no script.js")?;
        script += &format!(
            "const settings = {};\nconst __told = [];\nconst tell = message => __told.push(message);\n\
             const __warned = [];\nconst warn = message => __warned.push(message);\n\
             const __taught = [];\nconst teach = message => __taught.push(message);\n\
             const __idle = [];\nconst idle = (...ids) => __idle.push(...ids);\n\
             const ask = message => {{ throw new Error(\"Knurlr: \" + message); }};\nconst wait = message => {{ throw new Error(\"Knurlr waits: \" + message); }};\nconst __bodies = Array.from((() => {{\n{body}\n}})());\n",
            Value::Object(values.clone())
        );
        Ok(script)
    }

    fn files(&self) -> Vec<PathBuf> {
        let shared = self.folder.with_file_name("shared");
        let mut files: Vec<_> = self.uses.iter().map(|name| shared.join(name)).collect();
        files.push(self.folder.join("script.js"));
        files
    }

    /// Changes whenever one of its scripts gets saved, so the preview can keep up while you write one.
    pub fn stamp(&self) -> Option<SystemTime> {
        self.files()
            .iter()
            .filter_map(|file| fs::metadata(file).ok()?.modified().ok())
            .max()
    }
}

/// 10 instead of 10.0.
pub fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.as_f64().unwrap_or_default().to_string(),
        other => other.to_string(),
    }
}

/// Finds the `generators` folder next to the program, or further up while developing.
pub fn load_all() -> Result<Vec<Generator>> {
    let program = std::env::current_exe()?;
    let Some(home) = program
        .ancestors()
        .skip(1)
        .map(|folder| folder.join("generators"))
        .find(|folder| folder.is_dir())
    else {
        bail!("Can't find the generators folder. It belongs next to the program.");
    };
    let mut found = Vec::new();
    for entry in fs::read_dir(&home)? {
        let folder = entry?.path();
        if folder.join("generator.toml").is_file() {
            found.push(Generator::load(&folder)?);
        }
    }
    if found.is_empty() {
        bail!("There's nothing in {}", home.display());
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_generator_loads_and_its_defaults_make_sense() {
        for generator in load_all().unwrap() {
            let values = generator.defaults();
            let script = generator.script(&values).unwrap();
            assert!(script.contains("__bodies"));
            assert!(
                !generator.title(&values).contains('{'),
                "{} has a setting name wrong in its title",
                generator.name
            );
            for setting in &generator.settings {
                match &setting.kind {
                    Kind::Choice { options, default } => {
                        assert!(options.contains(default), "{}", setting.id)
                    }
                    Kind::Number {
                        min, max, default, ..
                    } => assert!((min..=max).contains(&default), "{}", setting.id),
                    Kind::Switch { .. } => {}
                }
                for (units, found) in &setting.in_units {
                    assert!(generator.takes_units(units), "{}: {units}", setting.id);
                    assert!(millimeters(units).is_some());
                    assert!(found.picks.contains(&found.default));
                }
                for other in setting.show_if.keys() {
                    assert!(
                        values.contains_key(other),
                        "{} depends on {other}, which isn't there",
                        setting.id
                    );
                }
            }
        }
    }

    #[test]
    fn whole_numbers_have_no_decimals() {
        assert_eq!(plain(&json!(10.0)), "10");
        assert_eq!(plain(&json!(2.5)), "2.5");
    }
}
