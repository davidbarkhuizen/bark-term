//! What the servers send and expect.

use serde_json::{Value, json};

use crate::{Details, From, Kind, Model, Phase, Request, Usage};

/// Something in one line of a reply.
#[derive(Debug, PartialEq, Eq)]
pub enum Part {
    Thinking(String),
    Text(String),
    Usage(Usage),
    /// Why the model stopped writing.
    Reason(String),
    /// The mark at the end of every whole reply.
    End,
}

pub fn path(kind: Kind) -> &'static str {
    match kind {
        Kind::Ollama => "/api/chat",
        Kind::DeepSeek => "/chat/completions",
    }
}

pub fn body(request: &Request) -> Value {
    let messages = request.messages.iter().map(|message| {
        let role = match message.from {
            From::User => "user",
            From::Model => "assistant",
        };
        json!({ "role": role, "content": message.text })
    });
    let mut body = json!({
        "model": request.model,
        "messages": messages.collect::<Vec<_>>(),
        "stream": true,
    });
    let think = request.think.as_deref();
    match request.server.kind() {
        Kind::Ollama => {
            match think {
                Some("on") => body["think"] = true.into(),
                Some("off") => body["think"] = false.into(),
                Some(level) => body["think"] = level.into(),
                None => {}
            }
            if let Some(size) = request.context {
                body["options"] = json!({ "num_ctx": size });
            }
        }
        Kind::DeepSeek => {
            body["stream_options"] = json!({ "include_usage": true });
            if let Some(level) = think {
                let on = if level == "off" {
                    "disabled"
                } else {
                    "enabled"
                };
                body["thinking"] = json!({ "type": on });
                if !matches!(level, "on" | "off") {
                    body["reasoning_effort"] = level.into();
                }
            }
        }
    }
    body
}

/// Reads one line of a reply, or returns the error that it holds.
pub fn parts(kind: Kind, line: &[u8]) -> Result<Vec<Part>, String> {
    let mut line = line.trim_ascii();
    if kind == Kind::DeepSeek {
        // The others are comments, to show that the server is alive.
        let Some(data) = line.strip_prefix(b"data:") else {
            return Ok(Vec::new());
        };
        line = data.trim_ascii();
        if line == b"[DONE]" {
            return Ok(vec![Part::End]);
        }
    }
    if line.is_empty() {
        return Ok(Vec::new());
    }
    let value: Value =
        serde_json::from_slice(line).map_err(|_| "a reply that cannot be read".to_owned())?;
    if let Some(error) = error(&value) {
        return Err(error.to_owned());
    }
    let mut parts = Vec::new();
    let text = |value: &Value| value.as_str().filter(|t| !t.is_empty()).map(str::to_owned);
    let choice = &value["choices"][0];
    let (thinking, answer, reason) = match kind {
        Kind::Ollama => {
            let message = &value["message"];
            (
                &message["thinking"],
                &message["content"],
                &value["done_reason"],
            )
        }
        Kind::DeepSeek => {
            let delta = &choice["delta"];
            (
                &delta["reasoning_content"],
                &delta["content"],
                &choice["finish_reason"],
            )
        }
    };
    parts.extend(text(thinking).map(Part::Thinking));
    parts.extend(text(answer).map(Part::Text));
    let count = |value: &Value| value.as_u64().unwrap_or(0);
    let done = value["done"] == true;
    let usage = &value["usage"];
    if done {
        parts.push(Part::Usage(Usage {
            read: count(&value["prompt_eval_count"]),
            written: count(&value["eval_count"]),
        }));
    } else if usage.is_object() {
        parts.push(Part::Usage(Usage {
            read: count(&usage["prompt_tokens"]),
            written: count(&usage["completion_tokens"]),
        }));
    }
    parts.extend(text(reason).map(Part::Reason));
    if done {
        parts.push(Part::End);
    }
    Ok(parts)
}

/// The message in an error from either server.
pub fn error(value: &Value) -> Option<&str> {
    let error = value.get("error").filter(|error| !error.is_null())?;
    let text = error.as_str().or_else(|| error["message"].as_str());
    Some(text.unwrap_or("an error without a message"))
}

pub fn models(kind: Kind, answer: &Value) -> Vec<Model> {
    let list = match kind {
        Kind::Ollama => &answer["models"],
        Kind::DeepSeek => &answer["data"],
    };
    let model = |value: &Value| {
        let given = |name: &str| value[name].as_str().is_some_and(|text| !text.is_empty());
        Some(match kind {
            Kind::Ollama => Model {
                name: value["name"].as_str()?.to_owned(),
                remote: given("remote_host") || given("remote_model"),
            },
            Kind::DeepSeek => Model {
                name: value["id"].as_str()?.to_owned(),
                remote: true,
            },
        })
    };
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(model)
        .collect()
}

pub fn deepseek_details(models: &Value, model: &str) -> Details {
    let mut all = models["data"].as_array().into_iter().flatten();
    let found = all.find(|value| value["id"] == model);
    let levels = found.and_then(|m| m["effort"]["supported_levels"].as_array());
    let levels = levels.into_iter().flatten().filter_map(Value::as_str);
    let mut think: Vec<String> = levels.map(str::to_owned).collect();
    if !think.is_empty() {
        think.insert(0, "off".into());
    }
    Details {
        remote: Some(true),
        context: found.and_then(|m| m["context_window"].as_u64()),
        think,
    }
}

/// Whether the model is remote is not part of the answer.
pub fn ollama_details(shown: &Value) -> Details {
    let level = |value: &Value| match value {
        Value::Bool(true) => Some("on".to_owned()),
        Value::Bool(false) => Some("off".to_owned()),
        value => value.as_str().map(str::to_owned),
    };
    let think: Vec<_> = match shown["thinking"]["values"].as_array() {
        Some(values) => values.iter().filter_map(level).collect(),
        // Older servers only say that it can think.
        None => {
            let able = shown["capabilities"].as_array();
            let able = able.is_some_and(|all| all.iter().any(|c| c == "thinking"));
            let both = ["off", "on"].map(str::to_owned);
            both.into_iter().filter(|_| able).collect()
        }
    };
    Details {
        remote: None,
        context: shown["serving_context_length"].as_u64(),
        // A single one is no choice.
        think: if think.len() > 1 { think } else { Vec::new() },
    }
}

/// What Ollama is doing, from its list of loaded models.
pub fn phase(running: &Value, model: &str) -> Phase {
    let latest = format!("{model}:latest");
    let models = running["models"].as_array();
    let loaded = models.into_iter().flatten().any(|running| {
        let name = running["name"].as_str();
        name == Some(model) || name == Some(&latest)
    });
    if loaded {
        Phase::ReadingMessages
    } else {
        Phase::LoadingModel
    }
}
