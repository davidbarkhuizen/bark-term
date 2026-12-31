//! Dialogs with language models, kept in files. All of it happens on a thread
//! of its own.
//!
//! A file has a line of JSON for each message, and is locked while its dialog
//! is open.

use std::collections::HashMap;
use std::fs::{self, DirBuilder, File, OpenOptions, TryLockError};
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use jiff::Timestamp;
use serde_json::{Value, json};
use yoke_llm::{Call, Kind, Usage};

use crate::approval::{By, Decision, Verdict};
use crate::disk::Id;
use crate::llm::{self, Tools};
use crate::notes;
use crate::tools::{Allowed, Asks, Boxes, Outcome, Served, is_edit};
use crate::words::stopped_after;

const EXTENSION: &str = "jsonl";

/// Raised when an older yoke could not read the files, or this one could not
/// read older files. Only this one is read.
const VERSION: u64 = 3;

/// Text from a file, as it was when it was attached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attachment {
    /// The file and the lines.
    pub name: String,
    pub text: String,
}

/// A question and what came back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exchange {
    pub question: String,
    /// In whole seconds, as in the file. None if that does not say.
    pub asked: Option<SystemTime>,
    pub attached: Vec<Attachment>,
    pub kind: Kind,
    pub model: String,
    pub think: Option<String>,
    pub tools: Tools,
    /// The model could propose changes.
    pub edits: bool,
    /// It was asked in yolo mode, so the three above and the toolboxes are not
    /// what the user has set.
    pub yolo: bool,
    /// Its steps count even if it is interrupted. Those from before yoke 0.2.5
    /// do not have it, and what is sent of them stays the same.
    pub keeps: bool,
    /// What yoke told the model before the question.
    pub note: Option<String>,
    /// The toolboxes when it was asked.
    pub boxes: Boxes,
    /// What tool servers have for this dialog. It counts from here on.
    pub served: Served,
    /// The system prompt of the dialog. Only the first question has it, and
    /// those that went to another model than the one before.
    pub system: String,
    /// What came before the reply, if the model used tools.
    pub steps: Vec<Step>,
    pub thinking: String,
    pub reply: String,
    pub usage: Option<Usage>,
    /// None while the reply arrives.
    pub end: Option<End>,
}

/// A request that ended in calls, and what came of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub thinking: String,
    pub text: String,
    pub calls: Vec<(Call, Outcome)>,
    pub usage: Usage,
    /// The model knows what came of the calls.
    pub sent: bool,
    /// What yoke told the model below the results.
    pub note: Option<String>,
}

fn call_to_json((call, outcome): &(Call, Outcome)) -> Value {
    json!({
        "id": call.id,
        "name": call.name,
        "arguments": call.arguments,
        "result": outcome.result,
        "failed": outcome.failed,
        "why": outcome.why,
        "by": outcome.by.map(By::name),
        "verdict": outcome.verdict.as_ref().map(|verdict| json!({
            "from": verdict.from,
            "answer": verdict.answer.name(),
            "reason": verdict.reason,
        })),
    })
}

impl Step {
    /// The note below the result of the call with this place, if it is there.
    pub fn note_at(&self, place: usize) -> Option<&str> {
        let note = self.note.as_deref()?;
        let outcomes = self.calls.iter().map(|(_, outcome)| outcome);
        (notes::place(outcomes) == place).then_some(note)
    }

    pub fn line(&self) -> String {
        let calls = self.calls.iter().map(call_to_json);
        let line = json!({
            "from": "step",
            "time": time(SystemTime::now()),
            "thinking": self.thinking,
            "text": self.text,
            "calls": calls.collect::<Vec<_>>(),
            "note": self.note,
            "tokens_read": self.usage.read,
            "tokens_written": self.usage.written,
        });
        format!("{line}\n")
    }

    /// For something that goes to a third party now, as it may be the last
    /// that is heard of this step. An older yoke takes it for the end of a
    /// reply that was stopped, and what comes later in the file replaces that.
    pub fn asked_line(&self, place: usize, asks: &Asks) -> String {
        let call = &self.calls[place];
        let line = json!({
            "from": "asked",
            "time": time(SystemTime::now()),
            "to": asks.to,
            "question": asks.text,
            "calls": [call_to_json(call)],
            "thinking": "",
            "text": "",
            "end": "stopped",
            "tokens_read": self.usage.read,
            "tokens_written": self.usage.written,
        });
        format!("{line}\n")
    }

    fn read(line: &Value) -> Option<Self> {
        let text = |value: &Value| value.as_str().map(str::to_owned);
        let calls = line["calls"].as_array()?.iter().map(|line| {
            let call = Call {
                id: text(&line["id"])?,
                name: text(&line["name"])?,
                arguments: text(&line["arguments"])?,
            };
            let failed = line["failed"].as_bool()?;
            let result = text(&line["result"])?;
            let mut outcome = Outcome::again(&call, result, failed, text(&line["why"]));
            outcome.by = line["by"].as_str().and_then(By::parse);
            let verdict = &line["verdict"];
            outcome.verdict = verdict["answer"]
                .as_str()
                .and_then(Decision::parse)
                .zip(text(&verdict["from"]).zip(text(&verdict["reason"])))
                .map(|(answer, (from, reason))| {
                    Box::new(Verdict {
                        from,
                        answer,
                        reason,
                    })
                });
            Some((call, outcome))
        });
        Some(Self {
            thinking: text(&line["thinking"])?,
            text: text(&line["text"])?,
            calls: calls.collect::<Option<_>>()?,
            usage: Usage {
                read: line["tokens_read"].as_u64()?,
                written: line["tokens_written"].as_u64()?,
            },
            sent: true,
            note: text(&line["note"]),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    Whole,
    CutOff,
    Stopped,
    Failed(String),
}

impl Exchange {
    /// The toolboxes, with those that the model has opened since.
    pub fn boxes_now(&self) -> Boxes {
        let mut boxes = self.boxes.clone();
        boxes.open_as_in(self.steps.iter().flat_map(|step| &step.calls));
        boxes
    }

    /// What the model may use now.
    pub fn allowed(&self) -> Allowed {
        Allowed {
            boxes: self.boxes_now(),
            edits: self.edits,
            served: self.served.clone(),
        }
    }

    /// The toolboxes that are on, but that no server has.
    pub fn without_server(&self) -> Vec<String> {
        let others = self.boxes.others().map(|(name, _)| name);
        let missing = others.filter(|name| !self.served.has(name));
        missing.map(str::to_owned).collect()
    }

    /// Whether the model has changed files, and knows it.
    pub fn made_changes(&self) -> bool {
        let steps = self.steps.iter().filter(|step| step.sent);
        let mut calls = steps.flat_map(|step| &step.calls);
        calls.any(|(call, outcome)| is_edit(call) && !outcome.failed)
    }

    /// How many steps the model knows the results of. The one in which it was
    /// told that there are no more does not count.
    pub fn completed(&self) -> usize {
        let sent = self.steps.iter().filter(|step| step.sent).count();
        stopped_after(self).unwrap_or(sent)
    }

    pub fn is_replied(&self) -> bool {
        matches!(self.end, Some(End::Whole | End::CutOff))
    }

    /// It was interrupted, but its steps count, and it can go on.
    pub fn is_held(&self) -> bool {
        let ended = self.end.is_some() && !self.is_replied();
        ended && self.keeps && self.steps.iter().any(|step| step.sent)
    }

    /// Whether it goes with later questions. Without a reply, there are only
    /// steps, and they need a model that may use tools.
    pub fn counts(&self, tools: bool) -> bool {
        // If it does not know what it changed, it may do that again.
        self.is_replied() || (tools && (self.is_held() || self.made_changes()))
    }

    /// The question with what yoke says before it, which is about steps.
    pub fn sent_with_note(&self, tools: bool) -> String {
        let note = self.note.as_deref().filter(|_| tools);
        notes::before(note, self.sent())
    }

    /// The question as the model gets it, after what is attached.
    pub fn sent(&self) -> String {
        let mut sent = String::new();
        for Attachment { name, text } in &self.attached {
            // Longer than any fence in the text, so that it cannot end early.
            let runs = text.split(|c| c != '`').map(str::len);
            let fence = "`".repeat(runs.max().unwrap_or(0).max(2) + 1);
            let end = if text.ends_with('\n') { "" } else { "\n" };
            sent += &format!("{name}:\n{fence}\n{text}{end}{fence}\n\n");
        }
        sent + &self.question
    }

    pub fn question_line(&self) -> String {
        let attached = self.attached.iter();
        let attached = attached.map(|a| json!({ "name": a.name, "text": a.text }));
        let line = json!({
            "from": "user",
            "time": self.asked.map(time),
            "server": llm::kind_name(self.kind),
            "model": self.model,
            "think": self.think,
            "tools": self.tools.name(),
            "edits": self.edits,
            "yolo": self.yolo,
            "keeps": self.keeps,
            "note": self.note,
            "boxes": self.boxes.to_json(),
            "system": self.system,
            "text": self.question,
            "attached": attached.collect::<Vec<_>>(),
        });
        format!("{line}\n")
    }

    /// For what was found about tool servers. An older yoke takes it for the
    /// end of a reply that was stopped, and what comes later replaces that.
    pub fn servers_line(&self) -> String {
        let line = json!({
            "from": "servers",
            "time": time(SystemTime::now()),
            "servers": self.served.to_json(),
            "thinking": "",
            "text": "",
            "end": "stopped",
        });
        format!("{line}\n")
    }

    pub fn reply_line(&self) -> String {
        let (end, why) = match &self.end {
            Some(End::Whole) => ("whole", None),
            Some(End::CutOff) => ("cut off", None),
            Some(End::Stopped) | None => ("stopped", None),
            Some(End::Failed(why)) => ("failed", Some(why)),
        };
        let line = json!({
            "from": "model",
            "time": time(SystemTime::now()),
            "thinking": self.thinking,
            "text": self.reply,
            "end": end,
            "why": why,
            "tokens_read": self.usage.map(|usage| usage.read),
            "tokens_written": self.usage.map(|usage| usage.written),
        });
        format!("{line}\n")
    }

    fn from_question(line: &Value) -> Option<Self> {
        let attached = line["attached"].as_array().into_iter().flatten();
        let attached = attached.map(|a| {
            Some(Attachment {
                name: a["name"].as_str()?.to_owned(),
                text: a["text"].as_str()?.to_owned(),
            })
        });
        Some(Self {
            question: line["text"].as_str()?.to_owned(),
            asked: line["time"].as_str().and_then(parse_time),
            attached: attached.collect::<Option<_>>()?,
            kind: llm::kind(line["server"].as_str()?)?,
            model: line["model"].as_str()?.to_owned(),
            think: line["think"].as_str().map(str::to_owned),
            tools: Tools::parse(line["tools"].as_str()?)?,
            edits: line["edits"].as_bool().unwrap_or(false),
            yolo: line["yolo"].as_bool().unwrap_or(false),
            keeps: line["keeps"].as_bool().unwrap_or(false),
            note: line["note"].as_str().map(str::to_owned),
            boxes: Boxes::from_json(&line["boxes"]),
            served: Served::default(),
            system: line["system"].as_str().unwrap_or("").to_owned(),
            steps: Vec::new(),
            thinking: String::new(),
            reply: String::new(),
            usage: None,
            end: Some(End::Failed("no reply was kept".into())),
        })
    }

    fn add_reply(&mut self, line: &Value) -> Option<()> {
        self.reply = line["text"].as_str()?.to_owned();
        self.thinking = line["thinking"].as_str()?.to_owned();
        self.end = Some(match line["end"].as_str()? {
            "whole" => End::Whole,
            "cut off" => End::CutOff,
            "stopped" => End::Stopped,
            _ => End::Failed(line["why"].as_str().unwrap_or("failed").to_owned()),
        });
        let read = line["tokens_read"].as_u64();
        let written = line["tokens_written"].as_u64();
        self.usage = read
            .zip(written)
            .map(|(read, written)| Usage { read, written });
        Some(())
    }
}

/// A file in the list.
#[derive(Debug)]
pub struct Entry {
    pub file: PathBuf,
    /// The first question.
    pub question: String,
    pub workspace: PathBuf,
    pub used: SystemTime,
}

pub enum Job {
    /// Adds a line, and creates the file for the first one.
    Add {
        id: Id,
        workspace: PathBuf,
        line: String,
    },
    Close(Id),
    List,
    Open {
        id: Id,
        file: PathBuf,
    },
    /// How many could be cleared?
    Count,
    Clear,
    /// Answers once all before it is done.
    Finish(Sender<()>),
}

pub enum Done {
    /// This dialog is not being kept.
    NotKept(Id, io::Error),
    Listed(Vec<Entry>),
    Opened(Id, Vec<Exchange>),
    /// It is open here, as this one.
    AlreadyOpen(Id),
    NotOpened(String),
    Counted {
        files: usize,
        bytes: u64,
    },
    Cleared {
        deleted: usize,
        /// They are open, or cannot be deleted.
        left: usize,
    },
}

/// Starts the thread. It ends when the sender is dropped.
pub fn start(folder: PathBuf, respond: impl Fn(Done) + Send + 'static) -> Sender<Job> {
    let (sender, jobs) = channel();
    thread::spawn(move || {
        // None if writing failed: a file with a gap would mislead.
        let mut open: HashMap<Id, Option<Log>> = HashMap::new();
        for job in jobs {
            match job {
                Job::Add {
                    id,
                    workspace,
                    line,
                } => {
                    let log = match open.remove(&id) {
                        Some(None) => Ok(None),
                        Some(log) => Ok(log),
                        None => Log::create(&folder, &workspace).map(Some),
                    };
                    let log = log.and_then(|mut log| {
                        if let Some(log) = &mut log {
                            log.add(&line)?;
                        }
                        Ok(log)
                    });
                    open.insert(
                        id,
                        log.unwrap_or_else(|error| {
                            respond(Done::NotKept(id, error));
                            None
                        }),
                    );
                }
                Job::Close(id) => drop(open.remove(&id)),
                Job::List => respond(Done::Listed(list(&folder))),
                Job::Open { id, file } => {
                    let same = |log: &Option<Log>| log.as_ref().is_some_and(|l| l.path == file);
                    let here = open.iter().find(|(_, log)| same(log));
                    respond(if let Some((id, _)) = here {
                        Done::AlreadyOpen(*id)
                    } else {
                        match Log::open(file) {
                            Ok((log, exchanges)) => {
                                open.insert(id, Some(log));
                                Done::Opened(id, exchanges)
                            }
                            Err(why) => Done::NotOpened(why),
                        }
                    });
                }
                Job::Count => {
                    let sizes = files(&folder).into_iter().filter_map(|file| {
                        let file = File::open(file).ok()?;
                        file.try_lock().ok()?;
                        Some(file.metadata().ok()?.len())
                    });
                    let sizes: Vec<_> = sizes.collect();
                    respond(Done::Counted {
                        files: sizes.len(),
                        bytes: sizes.iter().sum(),
                    });
                }
                Job::Clear => {
                    let (mut deleted, mut left) = (0, 0);
                    for path in files(&folder) {
                        // Nobody can open it while it is locked here.
                        let locked = File::open(&path).is_ok_and(|file| {
                            file.try_lock().is_ok() && fs::remove_file(&path).is_ok()
                        });
                        if locked {
                            deleted += 1;
                        } else {
                            left += 1;
                        }
                    }
                    respond(Done::Cleared { deleted, left });
                }
                Job::Finish(done) => drop(done.send(())),
            }
        }
    });
    sender
}

/// The file of an open dialog. The lock ends with it.
struct Log {
    file: File,
    path: PathBuf,
}

impl Log {
    fn create(folder: &Path, workspace: &Path) -> io::Result<Self> {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)?;
        let start = file_name(SystemTime::now());
        let mut number = 1;
        loop {
            let name = match number {
                1 => format!("{start}.{EXTENSION}"),
                _ => format!("{start}-{number}.{EXTENSION}"),
            };
            number += 1;
            let path = folder.join(name);
            let mut options = OpenOptions::new();
            let options = options.append(true).create_new(true).mode(0o600);
            let file = match options.open(&path) {
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                file => file?,
            };
            // Another yoke may clear it before it is locked.
            if file.try_lock().is_err() || file.metadata()?.nlink() == 0 {
                continue;
            }
            let mut log = Self { file, path };
            let first = json!({
                "yoke_dialog": VERSION,
                "time": time(SystemTime::now()),
                "workspace": workspace.to_string_lossy(),
            });
            log.add(&format!("{first}\n"))?;
            return Ok(log);
        }
    }

    fn add(&mut self, line: &str) -> io::Result<()> {
        self.file.write_all(line.as_bytes())?;
        self.file.sync_data()
    }

    fn open(path: PathBuf) -> Result<(Self, Vec<Exchange>), String> {
        let failed = |error: io::Error| format!("cannot open the dialog: {error}");
        let options = OpenOptions::new().read(true).append(true).open(&path);
        let mut file = options.map_err(failed)?;
        file.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => "this dialog is open in another yoke".into(),
            TryLockError::Error(error) => failed(error),
        })?;
        if file.metadata().map_err(failed)?.nlink() == 0 {
            return Err("this dialog was just deleted".into());
        }
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(failed)?;
        // The last line is cut off if the program or the computer failed.
        let whole = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
        let mut exchanges = parse(&bytes[..whole])?;
        if whole < bytes.len() {
            file.set_len(whole as u64).map_err(failed)?;
        }
        let mut log = Self { file, path };
        // Something went to a third party, and then yoke ended. The model has
        // to know that it asked.
        if let Some(last) = exchanges.last_mut().filter(|last| last.keeps)
            && let Some(step) = last.steps.last_mut().filter(|step| !step.sent)
        {
            step.sent = true;
            log.add(&step.line()).map_err(failed)?;
        }
        Ok((log, exchanges))
    }
}

fn parse(bytes: &[u8]) -> Result<Vec<Exchange>, String> {
    let mut exchanges: Vec<Exchange> = Vec::new();
    let mut started = false;
    for (i, line) in bytes.split_inclusive(|b| *b == b'\n').enumerate() {
        let bad = || format!("line {} of the dialog's file cannot be read", i + 1);
        let line: Value = serde_json::from_slice(line).map_err(|_| bad())?;
        if !started {
            match line["yoke_dialog"].as_u64() {
                Some(VERSION) => started = true,
                Some(..VERSION) => {
                    return Err("this dialog is from yoke 0.1, and only that can open it".into());
                }
                Some(_) => return Err("this dialog is from a newer yoke".into()),
                None => return Err(bad()),
            }
        } else if line["from"] == "user" {
            let mut next = Exchange::from_question(&line).ok_or_else(bad)?;
            if let Some(last) = exchanges.last() {
                next.served = last.served.clone();
            }
            exchanges.push(next);
        } else {
            let last = exchanges.last_mut().ok_or_else(bad)?;
            if line["from"] == "step" {
                // It has all that was asked in it.
                last.steps.pop_if(|step| !step.sent);
                last.steps.push(Step::read(&line).ok_or_else(bad)?);
                // It went on after an interruption.
                last.reply.clear();
                last.thinking.clear();
                last.usage = None;
            } else if line["from"] == "servers" {
                last.served = Served::from_json(&line["servers"]).ok_or_else(bad)?;
            } else if line["from"] == "asked" {
                let mut step = Step::read(&line).ok_or_else(bad)?;
                step.sent = false;
                match last.steps.last_mut().filter(|step| !step.sent) {
                    Some(before) => before.calls.append(&mut step.calls),
                    None => last.steps.push(step),
                }
            } else {
                last.add_reply(&line).ok_or_else(bad)?;
            }
        }
    }
    if exchanges.is_empty() {
        return Err("there is nothing in this dialog".into());
    }
    Ok(exchanges)
}

fn files(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten();
    let files = entries.filter_map(|entry| Some(entry.ok()?.path()));
    files
        .filter(|file| file.extension().is_some_and(|e| e == EXTENSION))
        .collect()
}

/// All that can be read, the last used first.
fn list(folder: &Path) -> Vec<Entry> {
    let entry = |path: PathBuf| {
        let file = File::open(&path).ok()?;
        let used = file.metadata().ok()?.modified().ok()?;
        let mut lines = BufReader::new(file).lines();
        let mut next = || serde_json::from_str::<Value>(&lines.next()?.ok()?).ok();
        let (first, second) = (next()?, next()?);
        Some(Entry {
            file: path,
            question: second["text"].as_str()?.to_owned(),
            workspace: first["workspace"].as_str()?.into(),
            used,
        })
    };
    let mut all: Vec<_> = files(folder).into_iter().filter_map(entry).collect();
    all.sort_by_key(|entry| std::cmp::Reverse(entry.used));
    all
}

/// Year, month, day, hour, minute and second, in UTC.
fn utc(time: SystemTime) -> [u64; 6] {
    let seconds = time
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let mut days = seconds / 86_400;
    let leap = |year: u64| year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let mut year = 1970;
    while days >= 365 + u64::from(leap(year)) {
        days -= 365 + u64::from(leap(year));
        year += 1;
    }
    let february = 28 + u64::from(leap(year));
    let mut month = 1;
    for length in [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30] {
        if days < length {
            break;
        }
        days -= length;
        month += 1;
    }
    let (hour, minute) = (seconds / 3_600 % 24, seconds / 60 % 60);
    [year, month, days + 1, hour, minute, seconds % 60]
}

fn time(time: SystemTime) -> String {
    let [year, month, day, hour, minute, second] = utc(time);
    format!("{year}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

fn parse_time(text: &str) -> Option<SystemTime> {
    text.parse::<Timestamp>().ok()?.try_into().ok()
}

/// Without the part of a second that files do not have.
pub fn now() -> SystemTime {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    UNIX_EPOCH + Duration::from_secs(since.unwrap_or_default().as_secs())
}

/// The same without marks, for names.
fn file_name(at: SystemTime) -> String {
    time(at).replace(['-', ':'], "")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::external;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::mpsc::Receiver;

    fn exchange(question: &str, reply: &str, end: End) -> Exchange {
        Exchange {
            question: question.into(),
            asked: Some(UNIX_EPOCH + Duration::from_secs(1_798_553_002)),
            attached: vec![Attachment {
                name: "a.rs, line 2".into(),
                text: "x\n".into(),
            }],
            kind: Kind::Ollama,
            model: "small".into(),
            think: Some("low".into()),
            tools: Tools::Off,
            edits: false,
            yolo: false,
            keeps: true,
            note: Some("[yoke: before]".into()),
            boxes: Boxes::default(),
            served: Served::default(),
            system: "be kind".into(),
            steps: Vec::new(),
            thinking: "hm".into(),
            reply: reply.into(),
            usage: Some(Usage {
                read: 1,
                written: 2,
            }),
            end: Some(end),
        }
    }

    struct Keeper(Sender<Job>, Receiver<Done>);

    fn keeper(folder: &Path) -> Keeper {
        let (send, done) = channel();
        let jobs = start(folder.to_owned(), move |d| drop(send.send(d)));
        Keeper(jobs, done)
    }

    impl Keeper {
        fn add(&self, id: Id, exchange: &Exchange) {
            let steps = exchange.steps.iter().map(Step::line);
            let lines = [exchange.question_line()].into_iter().chain(steps);
            for line in lines.chain([exchange.reply_line()]) {
                let workspace = "/p".into();
                self.0
                    .send(Job::Add {
                        id,
                        workspace,
                        line,
                    })
                    .unwrap();
            }
            self.finish();
        }

        fn finish(&self) {
            let (send, done) = channel();
            self.0.send(Job::Finish(send)).unwrap();
            done.recv_timeout(Duration::from_secs(10)).unwrap();
        }

        fn ask(&self, job: Job) -> Done {
            self.0.send(job).unwrap();
            self.1.recv_timeout(Duration::from_secs(10)).unwrap()
        }

        fn open(&self, id: Id, file: &Path) -> Result<Vec<Exchange>, String> {
            let file = file.to_owned();
            match self.ask(Job::Open { id, file }) {
                Done::Opened(opened, exchanges) => {
                    assert_eq!(opened, id);
                    Ok(exchanges)
                }
                Done::NotOpened(why) => Err(why),
                _ => panic!("not an answer to that"),
            }
        }
    }

    #[test]
    fn dialogs_come_back_whole_and_go_on() {
        let place = tempfile::tempdir().unwrap();
        let folder = place.path().join("state/dialogs");
        let first = keeper(&folder);
        let one = exchange("a\n\"é\"", "b\u{1b}", End::Whole);
        first.add(1, &one);
        // Another one in the same second has another name.
        first.add(2, &exchange("other", "", End::Stopped));
        let all = files(&folder);
        assert_eq!(all.len(), 2);
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&folder), mode(&all[0])), (0o700, 0o600));
        let Done::Listed(entries) = first.ask(Job::List) else {
            panic!();
        };
        let entry = entries.iter().find(|e| e.question == one.question).unwrap();
        assert_eq!(entry.workspace, Path::new("/p"));
        let file = &entry.file;

        // It is open in one, and so not in another.
        let second = keeper(&folder);
        let open = first.ask(Job::Open {
            id: 9,
            file: file.clone(),
        });
        assert!(matches!(open, Done::AlreadyOpen(1)));
        assert!(second.open(1, file).unwrap_err().contains("another"));
        first.0.send(Job::Close(1)).unwrap();
        first.finish();
        assert_eq!(second.open(1, file).unwrap(), std::slice::from_ref(&one));
        let two = exchange("c", "d", End::Failed("why".into()));
        second.add(1, &two);
        second.0.send(Job::Close(1)).unwrap();
        second.finish();

        // The end of a line is missing, and then a whole reply.
        let good = fs::read(file).unwrap();
        fs::write(file, [&good[..], b"{\"from\": \"us"].concat()).unwrap();
        assert_eq!(first.open(1, file).unwrap(), [one.clone(), two]);
        assert_eq!(fs::read(file).unwrap(), good);
        first.0.send(Job::Close(1)).unwrap();
        first.finish();
        let lines: Vec<_> = good.split_inclusive(|b| *b == b'\n').collect();
        fs::write(file, lines[..4].concat()).unwrap();
        let exchanges = first.open(1, file).unwrap();
        assert_eq!(exchanges[0], one);
        assert_eq!(
            exchanges[1].end,
            Some(End::Failed("no reply was kept".into()))
        );
    }

    #[test]
    fn steps_come_back_as_they_were_sent() {
        let place = tempfile::tempdir().unwrap();
        let keeper = keeper(place.path());
        let call = |id: &str, name: &str| Call {
            id: id.into(),
            name: name.into(),
            arguments: r#"{"path":"é\"\n"}"#.into(),
        };
        let ran = |id, result: &str, why: Option<&str>| {
            let call = call(id, "read_file");
            let why = why.map(str::to_owned);
            let outcome = Outcome::again(&call, result.into(), why.is_some(), why);
            (call, outcome)
        };
        let step = Step {
            thinking: "hm".into(),
            text: "I'll look".into(),
            calls: vec![
                ran("x", "1: a\n", None),
                ran("y", "error: no", Some("outside")),
            ],
            usage: Usage {
                read: 3,
                written: 4,
            },
            sent: true,
            note: Some("[yoke: soon]".into()),
        };
        let mut one = exchange("a", "b", End::Whole);
        one.tools = Tools::Ask;
        one.steps = vec![step.clone(), step];
        keeper.add(1, &one);
        keeper.0.send(Job::Close(1)).unwrap();
        let file = files(place.path()).remove(0);
        assert_eq!(keeper.open(2, &file).unwrap(), [one.clone()]);
        keeper.0.send(Job::Close(2)).unwrap();
        keeper.finish();

        // It failed between two steps.
        let text = fs::read_to_string(&file).unwrap();
        let lines: Vec<_> = text.split_inclusive('\n').collect();
        fs::write(&file, lines[..3].concat()).unwrap();
        let cut = keeper.open(3, &file).unwrap().remove(0);
        assert_eq!(cut.steps, one.steps[..1]);
        assert_eq!(cut.end, Some(End::Failed("no reply was kept".into())));
        keeper.0.send(Job::Close(3)).unwrap();
    }

    #[test]
    fn a_question_for_others_is_known_even_if_nothing_came_of_it() {
        let place = tempfile::tempdir().unwrap();
        let keeper = keeper(place.path());
        let ask = |question: &str| {
            let call = Call {
                id: question.into(),
                name: "query_external_llm".into(),
                arguments: json!({ "question": question }).to_string(),
            };
            let outcome = external::on_its_way(&call);
            (call, outcome)
        };
        let asks = |question: &str| Asks {
            text: question.into(),
            to: external::PROVIDER.into(),
            tool: None,
        };
        let mut step = Step {
            thinking: String::new(),
            text: String::new(),
            calls: vec![ask("one"), ask("two")],
            usage: Usage {
                read: 3,
                written: 4,
            },
            sent: false,
            note: None,
        };
        let mut asked = exchange("a", "b", End::Whole);
        asked.tools = Tools::Ask;
        let start = [
            asked.question_line(),
            step.asked_line(0, &asks("one")),
            step.asked_line(1, &asks("two")),
        ];
        assert!(start[1].contains(r#""question":"one""#) && start[1].contains("brave.ai"));
        let head = "{\"yoke_dialog\":3,\"workspace\":\"/p\"}\n".to_owned() + &start.concat();
        let file = place.path().join("a.jsonl");
        let read = |id, more: &str| {
            fs::write(&file, head.clone() + more).unwrap();
            let exchange = keeper.open(id, &file).unwrap().remove(0);
            keeper.0.send(Job::Close(id)).unwrap();
            keeper.finish();
            exchange
        };
        // It ended while the second one was on its way. The step counts from
        // now on, and is in the file.
        step.sent = true;
        let after = read(1, "");
        assert!(after.is_held());
        assert_eq!(after.steps, [step.clone()]);
        assert!(
            fs::read_to_string(&file)
                .unwrap()
                .contains(r#""from":"step""#)
        );
        // The step has both, and is not there twice.
        asked.steps = vec![step.clone()];
        assert_eq!(read(2, &(step.line() + &asked.reply_line())), asked);

        // An older yoke reads these lines as the end of a reply.
        for line in &start[1..] {
            let line = serde_json::from_str(line).unwrap();
            asked.add_reply(&line).unwrap();
            assert_eq!(asked.end, Some(End::Stopped));
        }
    }

    #[test]
    fn files_that_are_no_dialog_are_refused() {
        let place = tempfile::tempdir().unwrap();
        let file = place.path().join("a.jsonl");
        let keeper = keeper(place.path());
        for (text, expected) in [
            ("", "nothing"),
            ("{}\n", "line 1"),
            ("{\"yoke_dialog\":2,\"project\":\"/p\"}\n", "from yoke 0.1"),
            ("{\"yoke_dialog\":3}\n", "nothing"),
            ("{\"yoke_dialog\":3}\nx\n", "line 2"),
            ("{\"yoke_dialog\":3}\n{\"from\":\"model\"}\n", "line 2"),
            ("{\"yoke_dialog\":3}\n{\"from\":\"step\"}\n", "line 2"),
            ("{\"yoke_dialog\":4}\n", "newer"),
        ] {
            fs::write(&file, text).unwrap();
            let error = keeper.open(1, &file).unwrap_err();
            assert!(error.contains(expected), "{error}");
            assert_eq!(fs::read_to_string(&file).unwrap(), text);
        }
    }

    #[test]
    fn clearing_leaves_open_dialogs_and_other_files() {
        let place = tempfile::tempdir().unwrap();
        let folder = place.path();
        let (one, two) = (keeper(folder), keeper(folder));
        for id in 1..=3 {
            one.add(id, &exchange("a", "b", End::Whole));
        }
        two.add(1, &exchange("a", "b", End::Whole));
        fs::write(folder.join("notes.txt"), "").unwrap();
        for id in 1..=2 {
            one.0.send(Job::Close(id)).unwrap();
        }
        let Done::Counted { files: 2, bytes } = one.ask(Job::Count) else {
            panic!();
        };
        assert!(bytes > 100);
        let cleared = two.ask(Job::Clear);
        assert!(matches!(
            cleared,
            Done::Cleared {
                deleted: 2,
                left: 2
            }
        ));
        assert!(folder.join("notes.txt").exists());
        // The open ones go on.
        one.add(3, &exchange("c", "d", End::Whole));
        assert_eq!(files(folder).len(), 2);
    }

    #[test]
    fn a_dialog_that_cannot_be_kept_says_so_once() {
        let place = tempfile::tempdir().unwrap();
        let file = place.path().join("file");
        fs::write(&file, "").unwrap();
        let keeper = keeper(&file.join("dialogs"));
        keeper.add(1, &exchange("a", "b", End::Whole));
        assert!(matches!(keeper.1.try_recv(), Ok(Done::NotKept(1, _))));
        assert!(keeper.1.try_recv().is_err());
    }

    #[test]
    fn attachments_come_before_the_question() {
        let mut exchange = exchange("why?", "", End::Whole);
        let text = "```\ncode\n````".into();
        let name = "b.md".into();
        exchange.attached.push(Attachment { name, text });
        assert_eq!(
            exchange.sent_with_note(true),
            "[yoke: before]\n\na.rs, line 2:\n```\nx\n```\n\n\
             b.md:\n`````\n```\ncode\n````\n`````\n\nwhy?"
        );
    }

    #[test]
    fn a_question_that_went_on_has_only_its_last_reply() {
        let place = tempfile::tempdir().unwrap();
        let keeper = keeper(place.path());
        let mut one = exchange("a", "half", End::Failed("gone".into()));
        one.tools = Tools::On;
        let step = Step {
            thinking: "hm".into(),
            text: String::new(),
            calls: Vec::new(),
            usage: Usage::default(),
            sent: true,
            note: Some("[yoke: soon]".into()),
        };
        let head = "{\"yoke_dialog\":3,\"workspace\":\"/p\"}\n".to_owned();
        let begun = head + &one.question_line() + &step.line() + &one.reply_line() + &step.line();
        let file = place.path().join("a.jsonl");
        // yoke ended after the second step.
        fs::write(&file, &begun).unwrap();
        let read = keeper.open(1, &file).unwrap().remove(0);
        assert!(read.is_held() && read.steps.len() == 2);
        assert_eq!((read.reply.as_str(), read.usage), ("", None));
        keeper.0.send(Job::Close(1)).unwrap();
        // It went on to its end.
        (one.reply, one.end) = ("all".into(), Some(End::Whole));
        fs::write(&file, begun + &one.reply_line()).unwrap();
        one.steps = vec![step.clone(), step];
        assert_eq!(keeper.open(2, &file).unwrap(), [one]);
    }

    #[test]
    fn times_are_in_utc() {
        for (seconds, expected) in [
            (0, "1970-01-01T00:00:00Z"),
            (951_782_399, "2000-02-28T23:59:59Z"),
            (951_782_400, "2000-02-29T00:00:00Z"),
            (1_798_553_002, "2026-12-29T14:03:22Z"),
            (1_798_761_599, "2026-12-31T23:59:59Z"),
            (4_107_542_400, "2100-03-01T00:00:00Z"),
        ] {
            let at = UNIX_EPOCH + Duration::from_secs(seconds);
            assert_eq!(time(at), expected);
            assert_eq!(parse_time(expected), Some(at));
        }
        let at = UNIX_EPOCH + Duration::from_secs(1_798_553_002);
        assert_eq!(file_name(at), "20261229T140322Z");
    }
}
