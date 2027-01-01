//! What a server says of itself, which decides what the user is asked. So what
//! is not clear is not offered.

use serde_json::{Map, Value, json};

use super::super::boxes::every;
use super::super::text::is_hidden;
use super::super::{Toolbox, number, truth, whole};
use super::{INTERFACE, OTHER_VERSION};
use crate::words::names;

/// The argument that yoke adds to every tool of a server.
pub const FIRST: &str = "first_character";

const TOOLS: usize = 40;
const NAME: usize = 40;
const DESCRIPTION: usize = 1_000;
const PURPOSE: usize = 200;
const PARTY: usize = 40;
const SECONDS: u64 = 600;
const PROBLEMS: usize = 10;

/// What is not offered, with its box if that is known, and why.
pub type Refused = Vec<(Option<String>, String)>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Info {
    pub name: String,
    /// It keeps a state for each dialog.
    pub context: bool,
    /// Name and purpose.
    pub boxes: Vec<(String, String)>,
    pub tools: Vec<Tool>,
    pub problems: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tool {
    pub name: String,
    pub toolbox: String,
    description: String,
    /// A JSON schema, with only what yoke knows.
    parameters: Value,
    pub uses: Uses,
    pub seconds: u64,
}

/// What a tool does with the user's data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Uses {
    pub sends_to: Option<String>,
    /// It can run programs that a model has written.
    pub runs: bool,
    /// These arguments are paths.
    pub files: Vec<String>,
    pub returns: Returns,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Returns {
    /// Text that anybody could have written.
    Stranger,
    /// Nothing of the user's, and no stranger's.
    Public,
    /// May have something of the user's.
    Private,
}

names! { Returns { Stranger: "stranger", Public: "public", Private: "private" } }

pub fn is_name(text: &str) -> bool {
    let good = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-".contains(&b);
    (1..=NAME).contains(&text.len()) && text.bytes().all(good)
}

fn name(value: &Value) -> Option<String> {
    value.as_str().filter(|n| is_name(n)).map(str::to_owned)
}

/// Text in which everything can be seen.
pub(super) fn plain(value: &Value, most: usize) -> Option<String> {
    let text = value.as_str()?;
    let good = !text.trim().is_empty() && text.chars().count() <= most;
    (good && !text.chars().any(is_hidden)).then(|| text.to_owned())
}

impl Info {
    /// Also what is left out of it.
    pub fn read(value: &Value) -> Result<(Self, Refused), String> {
        if value["interface"] != INTERFACE {
            return Err(OTHER_VERSION.into());
        }
        let own = name(&value["name"]).ok_or("it has no name")?;
        let context = match &value["context"] {
            Value::Null => false,
            Value::Bool(context) => *context,
            _ => return Err("yoke does not understand its \"context\"".into()),
        };
        let mut refused = Refused::new();
        let mut boxes: Vec<(String, String)> = Vec::new();
        for value in value["boxes"].as_array().into_iter().flatten() {
            let Some(name) = name(&value["name"]) else {
                refused.push((None, "a toolbox has no good name".into()));
                continue;
            };
            let why = match plain(&value["purpose"], PURPOSE) {
                _ if Toolbox::named(&name).is_some() => "yoke has one of this name",
                _ if boxes.iter().any(|(known, _)| *known == name) => "it is there twice",
                None => "its purpose is not clear",
                Some(purpose) => {
                    boxes.push((name, purpose));
                    continue;
                }
            };
            let why = format!("the toolbox {name} is not offered: {why}");
            refused.push((Some(name), why));
        }
        let mut tools: Vec<Tool> = Vec::new();
        let given = value["tools"].as_array().ok_or("it has no tools")?;
        if given.len() > TOOLS {
            return Err(format!("it has more than {TOOLS} tools"));
        }
        let twice = |name: &str| {
            let same = given.iter().filter(|tool| tool["name"] == name);
            same.count() > 1
        };
        for value in given {
            let toolbox = value["box"].as_str().map(str::to_owned);
            let shown = name(&value["name"]).unwrap_or_else(|| "without a good name".into());
            let read = Tool::read(value).and_then(|tool| {
                if twice(&tool.name) {
                    Err("it is there twice".into())
                } else if !boxes.iter().any(|(name, _)| *name == tool.toolbox) {
                    Err("it is in no toolbox".to_owned())
                } else {
                    Ok(tool)
                }
            });
            match read {
                Ok(tool) => tools.push(tool),
                Err(why) => {
                    let why = format!("the tool {shown} is not offered: {why}");
                    refused.push((toolbox, why));
                }
            }
        }
        let problems = value["problems"].as_array().into_iter().flatten();
        let problems = problems.filter_map(|problem| plain(problem, PURPOSE));
        let info = Self {
            name: own,
            context,
            boxes,
            tools,
            problems: problems.take(PROBLEMS).collect(),
        };
        Ok((info, refused))
    }

    /// In the form in which it is read. Problems are only for now.
    pub fn to_json(&self) -> Value {
        let boxes = self.boxes.iter();
        let boxes = boxes.map(|(name, purpose)| json!({ "name": name, "purpose": purpose }));
        let mut info = json!({
            "interface": INTERFACE,
            "name": self.name,
            "boxes": boxes.collect::<Vec<_>>(),
            "tools": self.tools.iter().map(Tool::to_json).collect::<Vec<_>>(),
        });
        // Older versions cannot read a dialog with it.
        if self.context {
            info["context"] = true.into();
        }
        info
    }
}

impl Uses {
    fn read(value: &Value) -> Result<Self, String> {
        let fields = value.as_object().ok_or("it does not say what it uses")?;
        let mut uses = Self {
            sends_to: None,
            runs: false,
            files: Vec::new(),
            returns: Returns::Private,
        };
        for (field, value) in fields {
            let wrong = || format!("yoke does not understand its \"{field}\"");
            match field.as_str() {
                "sends_to" => uses.sends_to = Some(plain(value, PARTY).ok_or_else(wrong)?),
                "files" => {
                    let files = value.as_array().ok_or_else(wrong)?.iter();
                    let files = files.map(|name| name.as_str().map(str::to_owned));
                    uses.files = files.collect::<Option<_>>().ok_or_else(wrong)?;
                }
                "returns" => {
                    let returns = value.as_str().and_then(Returns::parse);
                    uses.returns = returns.ok_or_else(wrong)?;
                }
                "runs" => uses.runs = value.as_bool().ok_or_else(wrong)?,
                _ => return Err(wrong()),
            }
        }
        if !fields.contains_key("returns") {
            return Err("it does not say what it returns".into());
        }
        if uses.runs && uses.sends_to.is_some() {
            return Err("it runs programs and sends to others, which are two questions".into());
        }
        if !uses.files.is_empty() {
            if uses.sends_to.is_some() {
                return Err("it could send a file of yours to others".into());
            }
            uses.returns = Returns::Private;
        }
        Ok(uses)
    }

    fn to_json(&self) -> Value {
        let mut uses = json!({ "returns": self.returns.name() });
        if let Some(party) = &self.sends_to {
            uses["sends_to"] = party.as_str().into();
        }
        // Older versions cannot read a dialog with it.
        if self.runs {
            uses["runs"] = true.into();
        }
        if !self.files.is_empty() {
            uses["files"] = self.files.clone().into();
        }
        uses
    }
}

impl Tool {
    fn read(value: &Value) -> Result<Self, String> {
        let name = name(&value["name"]).ok_or("it has no good name")?;
        if every().iter().any(|tool| tool.name == name) {
            return Err("yoke has one of this name".into());
        }
        let description = plain(&value["description"], DESCRIPTION);
        let parameters = parameters(&value["parameters"])?;
        let uses = Uses::read(&value["uses"])?;
        for file in &uses.files {
            let kind = &parameters["properties"][file];
            let list = kind["type"] == "array" && kind["items"]["type"] == "string";
            if kind["type"] != "string" && !list {
                return Err(format!("{file} is no path"));
            }
        }
        let seconds = value["seconds"].as_u64();
        Ok(Self {
            name,
            toolbox: value["box"].as_str().unwrap_or_default().to_owned(),
            description: description.ok_or("its description is not clear")?,
            parameters,
            uses,
            seconds: seconds
                .filter(|seconds| (1..=SECONDS).contains(seconds))
                .ok_or("it does not say how long it takes")?,
        })
    }

    fn to_json(&self) -> Value {
        json!({
            "name": self.name,
            "box": self.toolbox,
            "description": self.description,
            "parameters": self.parameters,
            "uses": self.uses.to_json(),
            "seconds": self.seconds,
        })
    }

    /// With the argument for long results.
    pub fn for_model(&self) -> yoke_llm::Tool {
        let mut parameters = self.parameters.clone();
        parameters["properties"][FIRST] = json!({
            "type": "integer",
            "description": "Where to go on in a long result, which says so. Give the same other \
                            arguments again. Default: 1",
        });
        yoke_llm::Tool {
            name: self.name.clone().into(),
            description: self.description.clone(),
            parameters,
        }
    }

    /// Arguments whose names are known, with the types that the tool wants.
    pub fn fit(&self, given: Map<String, Value>) -> Result<Map<String, Value>, String> {
        let known = &self.parameters["properties"];
        let needed = self.parameters["required"].as_array().into_iter().flatten();
        let missing = needed.filter_map(Value::as_str).find(|name| {
            let empty = given.get(*name).is_none_or(|value| *value == "");
            empty && known[*name]["type"] != "object"
        });
        if let Some(name) = missing {
            return Err(format!("{name} is missing"));
        }
        let given = given.into_iter().map(|(name, value)| {
            let value = fit(&name, value, &known[&name])?;
            Ok((name, value))
        });
        given.collect()
    }
}

/// What yoke knows of a schema. The server checks the rest.
fn parameters(value: &Value) -> Result<Value, String> {
    if value["type"] != "object" {
        return Err("its arguments are no object".into());
    }
    let mut properties = Map::new();
    for (name, value) in value["properties"].as_object().into_iter().flatten() {
        let wrong = || "yoke does not understand its arguments".to_owned();
        if !is_name(name) || name == FIRST {
            return Err(wrong());
        }
        let description = plain(&value["description"], DESCRIPTION).ok_or_else(wrong)?;
        let mut property = Map::new();
        let kind = value["type"].as_str().ok_or_else(wrong)?;
        property.insert("type".into(), kind.into());
        property.insert("description".into(), description.into());
        match kind {
            "string" => {
                if let Some(all) = value.get("enum") {
                    let all = all.as_array().ok_or_else(wrong)?.iter();
                    let all = all.map(|one| plain(one, NAME).map(Value::from));
                    let all = all.collect::<Option<Vec<_>>>().ok_or_else(wrong)?;
                    property.insert("enum".into(), all.into());
                }
            }
            "integer" | "number" => {
                for limit in ["minimum", "maximum"] {
                    if let Some(number) = value.get(limit).filter(|v| v.is_number()) {
                        property.insert(limit.into(), number.clone());
                    }
                }
            }
            "boolean" => {}
            "array" => {
                let kind = &value["items"]["type"];
                if !["string", "integer", "number", "boolean"]
                    .iter()
                    .any(|k| kind == k)
                {
                    return Err(wrong());
                }
                property.insert("items".into(), json!({ "type": kind }));
            }
            "object" if value["additionalProperties"]["type"] == "string" => {
                let texts = json!({ "type": "string" });
                property.insert("additionalProperties".into(), texts);
            }
            _ => return Err(wrong()),
        }
        properties.insert(name.clone(), property.into());
    }
    let required = value["required"].as_array().into_iter().flatten();
    let required = required.map(|name| {
        let name = name.as_str().filter(|name| properties.contains_key(*name));
        name.map(Value::from)
            .ok_or("it needs an argument that it does not describe")
    });
    let required: Vec<Value> = required.collect::<Result<_, _>>()?;
    Ok(json!({ "type": "object", "properties": properties, "required": required }))
}

/// Some models send numbers and the like as text.
fn fit(name: &str, value: Value, kind: &Value) -> Result<Value, String> {
    let wrong = |what: &str| Err(format!("{name} must be {what}"));
    match kind["type"].as_str().unwrap_or_default() {
        "string" => {
            let Some(text) = value.as_str() else {
                return wrong("text");
            };
            if let Some(all) = kind["enum"].as_array()
                && !all.iter().any(|one| one == text)
            {
                let all: Vec<_> = all.iter().filter_map(Value::as_str).collect();
                return wrong(&format!("one of {}", all.join(", ")));
            }
            Ok(value)
        }
        "integer" => {
            let Some(number) = whole(&value).filter(|n| n.abs() < 1e15) else {
                return wrong("a whole number");
            };
            in_range(name, number, kind)?;
            Ok((number as i64).into())
        }
        "number" => {
            let Some(number) = number(&value).filter(|n| n.is_finite()) else {
                return wrong("a number");
            };
            in_range(name, number, kind)?;
            Ok(number.into())
        }
        "boolean" => match truth(&value) {
            Some(on) => Ok(on.into()),
            None => wrong("true or false"),
        },
        "array" => {
            let Value::Array(list) = value else {
                return wrong("a list");
            };
            let list = list.into_iter().map(|one| fit(name, one, &kind["items"]));
            list.collect()
        }
        _ => {
            let texts = value
                .as_object()
                .is_some_and(|v| v.values().all(Value::is_string));
            if texts {
                Ok(value)
            } else {
                wrong("an object whose values are text")
            }
        }
    }
}

fn in_range(name: &str, number: f64, kind: &Value) -> Result<(), String> {
    if let Some(least) = kind["minimum"].as_f64().filter(|least| number < *least) {
        return Err(format!("{name} must be at least {least}"));
    }
    if let Some(most) = kind["maximum"].as_f64().filter(|most| number > *most) {
        return Err(format!("{name} must be at most {most}"));
    }
    Ok(())
}
