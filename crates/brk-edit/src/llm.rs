//! The settings and the key for language models, and `--ask`.

use std::collections::VecDeque;
use std::io::{self, BufRead, Write, stdin, stdout};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::mpsc::channel;
use std::{env, fs, thread};

use brk_edit_llm::{Details, ask, details, models};
use brk_edit_llm::{Ending, Event, From, Key, Kind, Message, Phase, Request, Server, Stop};
use brk_edit_tui::printable;
use signal_hook::consts::SIGINT;
use signal_hook::iterator::Signals;
use toml::{Table, Value};

use crate::config;

const KEY_VARIABLE: &str = "DEEPSEEK_API_KEY";
const KEY_FILE: &str = "deepseek.key";

/// What `llm.toml` says. It is not part of `settings.toml`, as older versions
/// refuse a file with a setting that they do not know.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// For new dialogs.
    server: Kind,
    deepseek: Choice,
    ollama: Choice,
    address: String,
    context: Option<u32>,
}

/// What a new dialog starts with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Choice {
    /// Empty if the user has not chosen one.
    model: String,
    think: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            server: Kind::DeepSeek,
            deepseek: Choice {
                model: "deepseek-flash".into(),
                think: Some("high".into()),
            },
            ollama: Choice::default(),
            address: "http://localhost:11434".into(),
            context: None,
        }
    }
}

impl Settings {
    fn read(folder: &Path) -> Result<Self, String> {
        let text = config::read(&folder.join("llm.toml"))
            .and_then(|text| text.map_or(Ok(Self::default()), |text| Self::parse(&text)));
        text.map_err(|error| format!("llm.toml: {error}"))
    }

    fn parse(text: &str) -> Result<Self, String> {
        let mut settings = Self::default();
        for (section, values) in config::table(text)? {
            if section == "server" {
                let kind = values.as_str().and_then(kind);
                settings.server = kind.ok_or("server must be \"ollama\" or \"deepseek\"")?;
                continue;
            }
            let Value::Table(values) = values else {
                return Err(format!("there is no setting \"{section}\""));
            };
            match section.as_str() {
                "deepseek" => settings
                    .deepseek
                    .set(values, |name, _| Err(unknown(name)))?,
                "ollama" => settings.ollama.set(values, |name, value| {
                    match name {
                        "address" => {
                            let address = value.as_str().ok_or("address must be text")?;
                            Server::ollama(address)?;
                            settings.address = address.to_owned();
                        }
                        "num-ctx" => {
                            let size = value.as_integer().and_then(|n| u32::try_from(n).ok());
                            let size = size.filter(|size| *size > 0);
                            settings.context =
                                Some(size.ok_or("num-ctx must be a number of tokens")?);
                        }
                        _ => return Err(unknown(name)),
                    }
                    Ok(())
                })?,
                _ => return Err(format!("there is no section \"{section}\"")),
            }
        }
        if !matches!(
            settings.deepseek.think.as_deref(),
            None | Some("off" | "low" | "high" | "max")
        ) {
            return Err("think for deepseek must be off, low, high or max".into());
        }
        Ok(settings)
    }

    fn server(&self, kind: Kind, folder: &Path) -> Result<Server, String> {
        match kind {
            Kind::Ollama => Server::ollama(&self.address),
            Kind::DeepSeek => {
                read_key(env::var(KEY_VARIABLE).ok(), &folder.join(KEY_FILE)).map(Server::deepseek)
            }
        }
    }
}

/// What a dialog starts with.
#[derive(Clone)]
pub struct Start {
    pub server: Server,
    pub model: String,
    pub think: Option<String>,
    context: Option<u32>,
}

impl Start {
    pub fn request(&self, messages: Vec<Message>) -> Request {
        Request {
            server: self.server.clone(),
            model: self.model.clone(),
            think: self.think.clone(),
            context: self.context,
            messages,
        }
    }

    /// What the server says about the model. Waits for its answer.
    pub fn details(&self) -> Option<Details> {
        let mut details = details(&self.server, &self.model).ok()?;
        // Ollama is told to use this size instead.
        details.context = self.context.map(u64::from).or(details.context);
        Some(details)
    }
}

/// The server that a dialog is to use, and perhaps the model and thinking.
pub type Want = (Kind, Option<(String, Option<String>)>);

/// Reads what is needed to ask the server that is wanted, or else the one in
/// the settings. The model is empty if none is set.
pub fn start(folder: &Path, want: Option<Want>) -> Result<Start, String> {
    let settings = Settings::read(folder)?;
    let (kind, wanted) = want.unwrap_or((settings.server, None));
    let server = settings.server(kind, folder)?;
    let (choice, context) = match kind {
        Kind::Ollama => (settings.ollama, settings.context),
        Kind::DeepSeek => (settings.deepseek, None),
    };
    let (model, think) = wanted.unwrap_or((choice.model, choice.think));
    Ok(Start {
        server,
        model,
        think,
        context,
    })
}

/// What `llm.toml` begins with.
pub const TEMPLATE: &str = "\
# Settings for dialogs with language models. New dialogs use them.

# The server: \"deepseek\", or \"ollama\" for your own.
server = \"deepseek\"

[deepseek]
# The key does not go here, but in deepseek.key beside this file, which only
# you may be able to read, or in the variable DEEPSEEK_API_KEY.
model = \"deepseek-flash\"
# off, low, high or max
think = \"high\"

[ollama]
address = \"http://localhost:11434\"
# Leave out to choose from the models that the server has.
# model = \"\"
# off, on, or a level that the model has. Leave out for the model's own default.
# think = \"on\"
# The size of the context, in tokens. Leave out for the model's own.
# num-ctx = 32768
";

pub fn check(text: &str) -> Result<(), String> {
    Settings::parse(text).map(drop)
}

pub fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Ollama => "ollama",
        Kind::DeepSeek => "deepseek",
    }
}

pub fn kind(name: &str) -> Option<Kind> {
    match name {
        "ollama" => Some(Kind::Ollama),
        "deepseek" => Some(Kind::DeepSeek),
        _ => None,
    }
}

impl Choice {
    fn set(
        &mut self,
        values: Table,
        mut other: impl FnMut(&str, &Value) -> Result<(), String>,
    ) -> Result<(), String> {
        for (name, value) in values {
            let text = || value.as_str().map(str::to_owned);
            match name.as_str() {
                "model" => self.model = text().ok_or("model must be the name of a model")?,
                "think" => self.think = Some(text().ok_or("think must be a level, as text")?),
                _ => other(&name, &value)?,
            }
        }
        Ok(())
    }
}

fn unknown(name: &str) -> String {
    format!("there is no setting \"{name}\" there")
}

/// The key from the environment or, failing that, from a file that only the
/// user can read.
fn read_key(variable: Option<String>, file: &Path) -> Result<Key, String> {
    if let Some(text) = variable.filter(|text| !text.trim().is_empty()) {
        return Key::new(&text).ok_or(format!("{KEY_VARIABLE} does not hold a key"));
    }
    let shown = printable(&file.to_string_lossy());
    let missing = || format!("there is no DeepSeek key: put it in {shown}, or in {KEY_VARIABLE}");
    let details = match fs::metadata(file) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(missing()),
        details => details.map_err(|error| format!("cannot read {shown}: {error}"))?,
    };
    if details.permissions().mode() & 0o077 != 0 {
        return Err(format!("others can read the key: run chmod 600 {shown}"));
    }
    let text = fs::read_to_string(file).map_err(|e| format!("cannot read {shown}: {e}"))?;
    if text.trim().is_empty() {
        return Err(missing());
    }
    Key::new(&text).ok_or(format!("{shown} does not hold a key"))
}

/// What `--ask` waits for.
enum Next {
    Question(String),
    NoMore,
    Reply(Event),
    Interrupt,
}

/// Asks each line of the input, as one dialog. This tries a server without the
/// editor.
pub fn ask_each_line(server: &str) -> io::Result<()> {
    let kind = kind(server);
    let kind = kind.ok_or_else(|| io::Error::other("the server must be ollama or deepseek"))?;
    let folder = config::folder().ok_or_else(|| io::Error::other("HOME is not set"))?;
    let failed = |error: String| io::Error::other(printable(&error));
    let start = start(&folder, Some((kind, None))).map_err(failed)?;
    if start.model.is_empty() {
        let names = models(&start.server).map_err(failed)?.into_iter();
        let names = names.map(|m| m.name).collect::<Vec<_>>().join(", ");
        return Err(failed(format!(
            "set the model in llm.toml, to one of: {names}"
        )));
    }
    let remote = if start.server.is_remote() {
        " (remote)"
    } else {
        ""
    };
    eprintln!("{}{remote}, {}", start.server, printable(&start.model));

    let (send, next) = channel();
    let mut signals = Signals::new([SIGINT])?;
    let interrupts = send.clone();
    thread::spawn(move || {
        for _ in signals.forever() {
            let _ = interrupts.send(Next::Interrupt);
        }
    });
    let questions = send.clone();
    thread::spawn(move || {
        for line in stdin().lock().lines().map_while(Result::ok) {
            let _ = questions.send(Next::Question(line));
        }
        let _ = questions.send(Next::NoMore);
    });

    let mut dialog = Vec::new();
    let mut questions = VecDeque::new();
    let mut more = true;
    let mut reply = String::new();
    let mut running: Option<Stop> = None;
    let mut failed = false;
    let mut out = stdout();
    loop {
        if running.is_none() {
            if let Some(text) = questions.pop_front() {
                dialog.push(Message {
                    from: From::User,
                    text,
                });
                let request = start.request(dialog.clone());
                let events = send.clone();
                running = Some(ask(request, move |event| {
                    events.send(Next::Reply(event)).is_ok()
                }));
            } else if !more {
                break;
            }
        }
        let event = match next.recv().map_err(io::Error::other)? {
            Next::Question(text) => {
                if !text.trim().is_empty() {
                    questions.push_back(text);
                }
                continue;
            }
            Next::NoMore => {
                more = false;
                continue;
            }
            Next::Interrupt => match &running {
                Some(stop) => {
                    stop.stop();
                    continue;
                }
                None => break,
            },
            Next::Reply(event) => event,
        };
        let ended = match event {
            Event::Waiting(phase) => {
                let phase = match phase {
                    Phase::Sent => "waiting",
                    Phase::LoadingModel => "loading the model",
                    Phase::ReadingMessages => "reading the messages",
                };
                eprintln!("[{phase}]");
                continue;
            }
            // Not part of the reply, so it can be left out with 2>/dev/null.
            Event::Thinking(text) => {
                eprint!("{}", lines(&text));
                continue;
            }
            Event::Text(text) => {
                if reply.is_empty() {
                    eprintln!("\n[reply]");
                }
                write!(out, "{}", lines(&text))?;
                out.flush()?;
                reply += &text;
                continue;
            }
            Event::Done(usage, ending) => {
                dialog.push(Message {
                    from: From::Model,
                    text: std::mem::take(&mut reply),
                });
                let cut = match ending {
                    Ending::Whole => "",
                    Ending::CutOff => ", cut off by a limit on its length",
                };
                format!("{} tokens read, {} written{cut}", usage.read, usage.written)
            }
            Event::Stopped => "stopped".into(),
            Event::Failed(why) => {
                failed = true;
                printable(&why)
            }
        };
        if dialog.last().is_some_and(|last| last.from == From::User) {
            // What has no whole reply is not part of the dialog.
            dialog.pop();
            reply.clear();
        }
        writeln!(out)?;
        eprintln!("[{ended}]");
        running = None;
    }
    if failed {
        return Err(io::Error::other("not every question was answered"));
    }
    Ok(())
}

/// Text from a model, made safe for the terminal.
fn lines(text: &str) -> String {
    let lines: Vec<_> = text.split('\n').map(printable).collect();
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_for_models_are_read_and_mistakes_explained() {
        assert_eq!(Settings::parse(""), Ok(Settings::default()));
        assert_eq!(Settings::parse(TEMPLATE), Ok(Settings::default()));
        let text = "[deepseek]\nmodel = 'x'\nthink = 'off'\n\
            [ollama]\naddress = 'http://jebel.local:11434'\nmodel = 'y'\nthink = 'on'\nnum-ctx = 8192";
        let settings = Settings::parse(text).unwrap();
        let choice = |model: &str, think: &str| Choice {
            model: model.into(),
            think: Some(think.into()),
        };
        assert_eq!(settings.deepseek, choice("x", "off"));
        assert_eq!(settings.ollama, choice("y", "on"));
        assert_eq!(settings.address, "http://jebel.local:11434");
        assert_eq!(settings.context, Some(8192));
        assert_eq!(settings.server, Kind::DeepSeek);
        let settings = Settings::parse("server = 'ollama'").unwrap();
        assert_eq!(settings.server, Kind::Ollama);
        for (text, expected) in [
            ("[ollama]\nx =", "line 2"),
            ("model = 'x'", "no setting \"model\""),
            ("server = 'other'", "server must be"),
            ("[other]", "no section \"other\""),
            ("[deepseek]\naddress = 'http://x'", "no setting \"address\""),
            ("[deepseek]\nkey = 'x'", "no setting \"key\""),
            ("[deepseek]\nthink = 'xhigh'", "think for deepseek"),
            ("[ollama]\nmodel = 1", "model must be"),
            ("[ollama]\naddress = 'jebel'", "not an address"),
            ("[ollama]\nnum-ctx = 0", "num-ctx must be"),
        ] {
            let error = Settings::parse(text).unwrap_err();
            assert!(error.contains(expected), "{error}");
        }
    }

    #[test]
    fn the_key_must_be_private() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join(KEY_FILE);
        let error = |variable: Option<&str>| {
            let result = read_key(variable.map(str::to_owned), &file);
            result.err().unwrap_or_default()
        };
        assert!(error(None).contains("there is no DeepSeek key"));
        fs::write(&file, "secret\n").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
        assert!(error(None).contains("chmod 600"));
        // The environment comes first, unless it is empty.
        assert_eq!(error(Some("other")), "");
        assert!(error(Some("")).contains("chmod 600"));
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(error(None), "");
        fs::write(&file, "se cret").unwrap();
        let message = error(None);
        assert!(message.contains("does not hold a key") && !message.contains("cret "));
        fs::write(&file, "\n").unwrap();
        assert!(error(None).contains("there is no DeepSeek key"));
    }
}
