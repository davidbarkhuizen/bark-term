//! What happens between a question and its reply. If the model may use tools,
//! that can be several requests, and what the tools find goes with the next.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Instant;

use yoke_llm::{Call, Stop, Usage, ask};

use super::{App, AppMessage, Dialog, ONLY_IN_DIALOG, Update, like_a_key, size};
use crate::app::workspace::count;
use crate::approval::{About, Decision, Policy};
use crate::dialogs::{End, Exchange, Step};
use crate::disk::Id;
use crate::llm::{Start, Tools};
use crate::prompt::{Action, Item, List, Prompt, ToolAnswer};
use crate::tools::external::{self, Asking, PROVIDER};
use crate::tools::{self, Allowed, Boxes, Outcome, State, Toolbox};

pub(super) const REFUSED: &str = "the user refused";

/// An exchange that has not ended.
pub(super) struct Running {
    /// What it began with. A change to the dialog's own applies to the next
    /// question, except that of tools.
    start: Start,
    /// The size of the context, if it is known.
    context: Option<u64>,
    /// Of the request or the tools. What comes with another one is late.
    number: u64,
    doing: Doing,
    /// The same for the header.
    pub what: &'static str,
    pub since: Instant,
    /// Of the last reply.
    pub calls: Vec<Call>,
    pub usage: Usage,
    /// This request is the last one, and the model cannot use tools any more.
    last: bool,
    /// The user has stopped it, but the server has not confirmed that.
    stopping: bool,
}

enum Doing {
    /// Until the first request is on its way.
    Nothing,
    Asking(Stop),
    Working {
        _cancel: Cancel,
    },
    /// The user has agreed to changes, but they are not made yet.
    Changing,
    /// The user has agreed to a question, and a third party answers it.
    Outside {
        _asking: Asking,
    },
    /// For the user to agree.
    Waiting {
        about: About,
        /// The question was shown.
        asked: bool,
    },
}

/// Stops the tools when it is dropped.
struct Cancel(Arc<AtomicBool>);

impl Drop for Cancel {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

impl Running {
    pub fn new(start: Start, context: Option<u64>) -> Self {
        Self {
            start,
            context,
            number: 0,
            doing: Doing::Nothing,
            what: "waiting",
            since: Instant::now(),
            calls: Vec::new(),
            usage: Usage::default(),
            last: false,
            stopping: false,
        }
    }

    /// Changes what the header says.
    pub fn is_now(&mut self, what: &'static str) {
        if self.what != what {
            self.what = what;
            self.since = Instant::now();
        }
    }

    fn does(&mut self, doing: Doing, what: &'static str) {
        self.doing = doing;
        self.what = what;
        self.since = Instant::now();
    }

    pub fn may_go_on(&self) -> bool {
        !self.last
    }

    /// Whether something may be done, as it is set now.
    fn decides(&self, about: About) -> Decision {
        let (tools, edits) = (self.start.tools, self.start.edits);
        Policy::Settings { tools, edits }.decide(about)
    }

    fn is_waiting(&self) -> bool {
        matches!(self.doing, Doing::Waiting { .. })
    }
}

impl Dialog {
    fn waits_for(&self) -> Option<About> {
        match self.running.as_ref()?.doing {
            Doing::Waiting { about, .. } => Some(about),
            _ => None,
        }
    }

    pub(super) fn is_waiting_for_changes(&self) -> bool {
        self.waits_for() == Some(About::Changes)
    }

    /// The user has to say whether something is sent, or whether a file is
    /// changed.
    pub fn is_waiting(&self) -> bool {
        self.running.as_ref().is_some_and(Running::is_waiting)
    }

    #[cfg(test)]
    pub fn is_running(&self, what: &str) -> bool {
        self.running.as_ref().is_some_and(|r| r.what == what)
    }

    #[cfg(test)]
    pub fn is_replying(&self) -> bool {
        self.running.is_some()
    }

    #[cfg(test)]
    pub fn number(&self) -> u64 {
        self.runs
    }

    /// As if the server was changed, without asking the new one. Returns
    /// whether that has tools.
    #[cfg(test)]
    pub fn replace_start(&mut self, start: Result<Start, String>) -> Tools {
        let tools = start.as_ref().map_or(Tools::Off, |start| start.tools);
        self.start = Some(start);
        tools
    }

    pub(super) fn is_late(&self, number: u64) -> bool {
        let running = self.running.as_ref();
        running.is_none_or(|running| running.number != number)
    }

    /// The toolboxes for the next question. The first one decides, and the
    /// model may have opened more since.
    pub(super) fn boxes(&self, workspace: Option<&Path>) -> Boxes {
        let set = match &self.start {
            Some(Ok(start)) => start.toolboxes.boxes(workspace),
            _ => Boxes::NONE,
        };
        let mut boxes = self.exchanges.last().map_or(set, Exchange::boxes_now);
        // A workspace can be opened or closed in the middle.
        if workspace.is_none() {
            boxes.set(Toolbox::Workspace, State::Off);
        } else if boxes.state(Toolbox::Workspace) == State::Off {
            boxes.set(Toolbox::Workspace, set.state(Toolbox::Workspace));
        }
        boxes
    }

    /// Whether the model may use tools for the next question.
    pub(super) fn tools(&self, boxes: Boxes) -> Tools {
        let able = self.details.as_ref().and_then(|details| details.tools);
        match &self.start {
            Some(Ok(start)) if boxes != Boxes::NONE && able != Some(false) => start.tools,
            _ => Tools::Off,
        }
    }

    /// What the header says about tools, or nothing if they are off.
    pub(super) fn tools_shown(&self, workspace: Option<&Path>) -> String {
        let wanted = match &self.start {
            Some(Ok(start)) => start.tools,
            _ => Tools::Off,
        };
        if wanted == Tools::Off {
            String::new()
        } else if self.details.as_ref().and_then(|d| d.tools) == Some(false) {
            "no tools".into()
        } else {
            let boxes = self.boxes(workspace);
            let mut shown = format!("tools: {}", wanted.name());
            if workspace.is_none() {
                shown += ", but no workspace";
            } else if boxes.state(Toolbox::Workspace) == State::Off {
                shown += ", but no files";
            } else if matches!(&self.start, Some(Ok(start)) if start.edits) {
                shown += ", edits";
            }
            // The one for the workspace is what everybody expects.
            for toolbox in boxes.open().filter(|t| *t != Toolbox::Workspace) {
                shown += &format!(", {}", toolbox.shown());
            }
            shown
        }
    }

    pub(super) fn set_edits(&mut self, edits: bool) {
        if let Some(Ok(start)) = &mut self.start {
            start.edits = edits;
        }
        // The tools of a question that has begun stay the same.
        if let Some(running) = &mut self.running {
            running.start.edits &= edits;
        }
    }

    /// Also for the exchange that is running, if it is with the same server.
    fn set_tools(&mut self, tools: Tools) {
        let Some(Ok(start)) = &mut self.start else {
            return;
        };
        start.tools = tools;
        if let Some(running) = &mut self.running
            && running.start.server.kind() == start.server.kind()
        {
            running.start.tools = tools;
        }
    }
}

impl App {
    pub(super) fn dialog(&mut self, id: Id) -> Option<&mut Dialog> {
        let index = self.index(id)?;
        self.documents[index].dialog.as_deref_mut()
    }

    /// Asks the model, with all that has happened so far.
    pub(super) fn ask_model(&mut self, id: Id) {
        let sender = self.sender.clone();
        let Some(dialog) = self.dialog(id) else {
            return;
        };
        dialog.version += 1;
        dialog.runs += 1;
        let number = dialog.runs;
        let messages = dialog.messages();
        let offered = dialog.exchanges.last();
        let offered = offered.map(|e| (e.tools, e.edits, e.boxes_now()));
        let system = dialog.system_sent().map(|(system, _)| system.to_owned());
        let Some(running) = &mut dialog.running else {
            return;
        };
        let mut request = running.start.request(messages);
        request.system = system.unwrap_or_default();
        if let Some((tools, edits, boxes)) = offered
            && tools != Tools::Off
        {
            request.tools = Allowed { boxes, edits }.tools();
            request.last = running.last;
        }
        running.number = number;
        let stop = ask(request, move |event| {
            let update = Update::Reply(number, event);
            sender.send(AppMessage::Dialog(id, update)).is_ok()
        });
        running.does(Doing::Asking(stop), "waiting");
    }

    /// The model wants tools to be run.
    pub(super) fn run_tools(&mut self, id: Id) {
        let workspace = self.workspace_for_edits();
        let sender = self.sender.clone();
        let Some(dialog) = self.dialog(id) else {
            return;
        };
        let last = dialog.exchanges.last();
        let (steps, edits) = last.map_or((0, false), |e| (e.steps.len(), e.edits));
        let boxes = last.map_or(Boxes::NONE, Exchange::boxes_now);
        dialog.runs += 1;
        let number = dialog.runs;
        let Some(running) = &mut dialog.running else {
            return;
        };
        if running.stopping {
            self.stop_exchange(id);
            return;
        }
        running.number = number;
        let why = if !tools::may_go_on(steps) {
            Some(tools::NO_MORE)
        } else if running.decides(About::Results) == Decision::Refuse {
            Some(REFUSED)
        } else {
            None
        };
        let edits = edits && running.start.edits;
        let calls = running.calls.clone();
        if let Some(why) = why {
            running.last = true;
            self.tools_ran(id, tools::refuse_all(&calls, why));
            return;
        }
        let searches = calls.iter().any(tools::is_search);
        let what = if searches {
            "searching"
        } else if calls.iter().all(tools::is_harmless) {
            "using tools"
        } else {
            "reading files"
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let _cancel = Cancel(Arc::clone(&cancel));
        running.does(Doing::Working { _cancel }, what);
        thread::spawn(move || {
            let mut allowed = Allowed { boxes, edits };
            let outcomes = tools::run(workspace().as_ref(), &mut allowed, &calls, &cancel);
            let update = Update::Results(number, outcomes);
            let _ = sender.send(AppMessage::Dialog(id, update));
        });
    }

    pub(super) fn tools_ran(&mut self, id: Id, mut outcomes: Vec<Outcome>) {
        let Some(dialog) = self.dialog(id) else {
            return;
        };
        let (Some(running), Some(exchange)) = (&mut dialog.running, dialog.exchanges.last_mut())
        else {
            return;
        };
        let calls = std::mem::take(&mut running.calls);
        if !running.last && !tools::fits(running.context, running.usage, &outcomes) {
            running.last = true;
            outcomes = tools::refuse_found(&calls, outcomes, tools::FULL);
        }
        // Most errors have nothing in them that the model did not say itself.
        let found = |(call, o): (&Call, &Outcome)| {
            o.change.is_none() && (!o.failed || o.tells) && !tools::is_harmless(call)
        };
        let found = calls.iter().zip(&outcomes).any(found);
        exchange.steps.push(Step {
            thinking: std::mem::take(&mut exchange.thinking),
            text: std::mem::take(&mut exchange.reply),
            calls: calls.into_iter().zip(outcomes).collect(),
            usage: running.usage,
            sent: false,
        });
        dialog.version += 1;
        match running.decides(About::Results) {
            Decision::Refuse => self.refuse(id),
            Decision::Ask if found => self.wait_for_user(id, About::Results),
            _ => self.ask_outside(id),
        }
    }

    pub(super) fn wait_for_user(&mut self, id: Id, about: About) {
        if let Some(running) = self.dialog(id).and_then(|dialog| dialog.running.as_mut()) {
            let asked = false;
            running.does(Doing::Waiting { about, asked }, "waiting for you");
        }
    }

    /// Starts something else for the last step. Returns its number.
    pub(super) fn does(&mut self, id: Id, what: &'static str) -> Option<u64> {
        let dialog = self.dialog(id)?;
        dialog.runs += 1;
        let running = dialog.running.as_mut()?;
        running.number = dialog.runs;
        running.does(Doing::Changing, what);
        Some(running.number)
    }

    /// Goes on with the questions for a third party, one after the other.
    fn ask_outside(&mut self, id: Id) {
        let Some(dialog) = self.dialog(id) else {
            return;
        };
        let decision = dialog.running.as_ref().map(|r| r.decides(About::Question));
        let step = dialog.exchanges.last().and_then(|e| e.steps.last());
        if !step.is_some_and(|step| step.calls.iter().any(|(_, o)| o.asks.is_some())) {
            self.ask_for_changes(id);
            return;
        }
        match decision {
            // The user has turned off tools meanwhile.
            Some(Decision::Refuse) => self.refuse(id),
            _ => self.wait_for_user(id, About::Question),
        }
    }

    /// `question` is what the user saw.
    pub(in crate::app) fn answer_about_question(&mut self, id: Id, question: &str, agreed: bool) {
        let sender = self.sender.clone();
        let Some(dialog) = self
            .dialog(id)
            .filter(|dialog| dialog.waits_for() == Some(About::Question))
        else {
            return;
        };
        let step = dialog.exchanges.last_mut().and_then(|e| e.steps.last_mut());
        let (Some(step), Some(running)) = (step, &mut dialog.running) else {
            return;
        };
        let mut calls = step.calls.iter_mut();
        let Some(place) = calls.position(|(_, outcome)| outcome.asks.is_some()) else {
            return;
        };
        let (call, outcome) = &mut step.calls[place];
        if outcome.asks.as_deref() != Some(question) {
            return;
        }
        dialog.version += 1;
        if !agreed {
            *outcome = Outcome::refused(call, external::REFUSED);
            self.ask_outside(id);
            return;
        }
        *outcome = external::on_its_way(call);
        dialog.runs += 1;
        let number = dialog.runs;
        running.number = number;
        let report = move |outcome| {
            let update = Update::Answered(number, place, outcome);
            let _ = sender.send(AppMessage::Dialog(id, update));
        };
        let question = question.to_owned();
        let _asking = running.start.external.ask(call, question, report);
        running.does(Doing::Outside { _asking }, ASKING);
        // Whatever happens now, it was sent.
        let line = step.asked_line(place);
        self.add_to_file(id, line);
    }

    /// The answer of a third party goes to the model without a question.
    pub(super) fn answered(&mut self, id: Id, place: usize, answer: Outcome) {
        let Some(dialog) = self.dialog(id) else {
            return;
        };
        let step = dialog.exchanges.last_mut().and_then(|e| e.steps.last_mut());
        let (Some(step), Some(running)) = (step, &mut dialog.running) else {
            return;
        };
        let Some((call, outcome)) = step.calls.get_mut(place) else {
            return;
        };
        let full = Outcome::refused(call, tools::FULL);
        *outcome = answer;
        let all: Vec<_> = step.calls.iter().map(|(_, o)| o.clone()).collect();
        if !tools::fits(running.context, running.usage, &all) {
            running.last = true;
            step.calls[place].1 = full;
        }
        dialog.version += 1;
        self.ask_outside(id);
    }

    /// Changes come last, so that nothing can say afterwards that they were
    /// not made.
    fn ask_for_changes(&mut self, id: Id) {
        let Some(dialog) = self.dialog(id) else {
            return;
        };
        let decision = dialog.running.as_ref().map(|r| r.decides(About::Changes));
        let step = dialog.exchanges.last().and_then(|e| e.steps.last());
        if !step.is_some_and(|step| step.calls.iter().any(|(_, o)| o.change.is_some())) {
            self.send_step(id);
            return;
        }
        match decision {
            // The user has stopped edits meanwhile.
            None | Some(Decision::Refuse) => self.refuse_changes(id, REFUSED),
            _ => self.wait_for_user(id, About::Changes),
        }
    }

    /// Goes on with what the tools found. Only now is it in the file, which
    /// says what was sent.
    pub(super) fn send_step(&mut self, id: Id) {
        let Some(dialog) = self.dialog(id) else {
            return;
        };
        let step = dialog.exchanges.last_mut();
        if let Some(step) = step.and_then(|e| e.steps.last_mut()) {
            step.sent = true;
            let line = step.line();
            self.add_to_file(id, line);
        }
        self.ask_model(id);
    }

    fn refuse(&mut self, id: Id) {
        let Some(dialog) = self.dialog(id) else {
            return;
        };
        if let Some(running) = &mut dialog.running {
            running.last |= running.start.tools == Tools::Off;
        }
        let all = dialog.running.as_ref().is_some_and(|running| running.last);
        let step = dialog.exchanges.last_mut().and_then(|e| e.steps.last_mut());
        for (call, outcome) in step.into_iter().flat_map(|step| &mut step.calls) {
            // About changes, and about questions for others, there is another
            // question. What was answered already is not lost.
            let own = outcome.change.is_some() || outcome.asks.is_some();
            let harmless = tools::is_harmless(call) && outcome.asks.is_none();
            if (all || !own) && !harmless {
                *outcome = Outcome::refused(call, REFUSED);
            }
        }
        self.ask_outside(id);
    }

    /// The question about what the tools found, unless it was closed to look
    /// at that first. `expected` if the user wants it now.
    pub(in crate::app) fn ask_about_tools(&mut self, expected: bool) {
        if self.prompt.is_some() || self.wait.is_some() || self.flow.is_some() {
            return;
        }
        let document = self.document();
        let id = document.id;
        let Some(dialog) = &mut document.dialog else {
            return;
        };
        let step = dialog.exchanges.last().and_then(|e| e.steps.last());
        let (Some(step), Some(running)) = (step, &mut dialog.running) else {
            return;
        };
        let Doing::Waiting { asked, about } = &mut running.doing else {
            return;
        };
        if *asked && !expected {
            return;
        }
        *asked = true;
        match about {
            About::Results => {}
            About::Question => {
                let asks = step.calls.iter().find_map(|(_, o)| o.asks.clone());
                let (question, options) = question_for_others(id, asks.unwrap_or_default());
                self.show_question(question, options, expected);
                return;
            }
            About::Changes => {
                let (question, options) = self.question_about_changes(id);
                self.show_question(question, options, expected);
                return;
            }
        }
        let found = step.calls.iter();
        let found = found.filter(|(call, o)| o.change.is_none() && !tools::is_harmless(call));
        let found: Vec<_> = found.map(|(_, outcome)| outcome.result.len()).collect();
        let bytes: usize = found.iter().sum();
        let results = count(found.len(), "result", "results");
        let to = running.start.server.to_string().replace("http://", "");
        let question = format!("Send {results} ({}) to {to}?", size(bytes as u64));
        let action = |answer| Action::Tools(id, answer);
        let options = vec![
            ('s', "Send", action(ToolAnswer::Send)),
            ('a', "Always in this dialog", action(ToolAnswer::Always)),
            ('r', "Refuse", action(ToolAnswer::Refuse)),
        ];
        self.show_question(question, options, expected);
    }

    fn show_question(
        &mut self,
        question: String,
        options: Vec<(char, &'static str, Action)>,
        expected: bool,
    ) {
        if expected {
            self.prompt = Some(Prompt::Choice { question, options });
        } else {
            self.ask(question, options);
        }
    }

    pub(in crate::app) fn answer_about_tools(&mut self, id: Id, answer: ToolAnswer) {
        let Some(dialog) = self
            .dialog(id)
            .filter(|dialog| dialog.waits_for() == Some(About::Results))
        else {
            return;
        };
        match answer {
            ToolAnswer::Send => self.ask_outside(id),
            ToolAnswer::Always => {
                dialog.set_tools(Tools::On);
                self.ask_outside(id);
            }
            ToolAnswer::Refuse => self.refuse(id),
        }
    }

    // ---- stopping ----

    pub(in crate::app) fn stop_reply(&mut self) {
        let document = self.document();
        let id = document.id;
        let Some(dialog) = &mut document.dialog else {
            self.notice = ONLY_IN_DIALOG.into();
            return;
        };
        match &mut dialog.running {
            None => self.notice = "no reply is arriving".into(),
            Some(running) => {
                running.stopping = true;
                if let Doing::Asking(stop) = &running.doing {
                    stop.stop();
                } else {
                    self.stop_exchange(id);
                }
            }
        }
    }

    fn stop_exchange(&mut self, id: Id) {
        if let Some(dialog) = self.dialog(id) {
            dialog.version += 1;
            // What was not made must not look as if it was.
            let step = dialog.exchanges.last_mut().and_then(|e| e.steps.last_mut());
            let step = step.filter(|step| !step.sent);
            for (call, outcome) in step.into_iter().flat_map(|step| &mut step.calls) {
                if outcome.change.is_some() {
                    *outcome = Outcome::refused(call, "stopped before it was made");
                } else if outcome.asks.is_some() {
                    *outcome = Outcome::refused(call, "stopped before it was sent");
                }
            }
            dialog.end(End::Stopped);
            self.exchange_ended(id);
        }
    }

    // ---- the setting ----

    pub(in crate::app) fn change_tools(&mut self) {
        let Some(start) = self.llm_start() else {
            return;
        };
        let details = self.document().dialog.as_ref();
        let details = details.and_then(|dialog| dialog.details.as_ref());
        if details.is_some_and(|details| details.tools == Some(false)) {
            self.notice = "this model cannot use tools".into();
            return;
        }
        let item = |tools: Tools| {
            let about = match tools {
                Tools::Off => "the model sees only what you send",
                Tools::Ask => {
                    "it may use its tools, and you agree before anything of yours is sent"
                }
                Tools::On => "it may use its tools, and what it finds in your files is sent",
            };
            let used = if tools == start.tools { "in use: " } else { "" };
            Item {
                title: tools.name().into(),
                note: format!("{used}{about}"),
                action: Action::LlmTools(tools),
            }
        };
        let items = Tools::ALL.into_iter().map(item).collect();
        self.prompt = Some(Prompt::List(List::new("Tools", items)));
    }

    pub(in crate::app) fn use_tools(&mut self, tools: Tools) {
        let workspace = self.tree.as_ref().map(|tree| tree.root.clone());
        let id = self.document().id;
        let Some(dialog) = self.dialog(id) else {
            return;
        };
        if tools != Tools::Off && dialog.boxes(workspace.as_deref()) == Boxes::NONE {
            self.notice = if workspace.is_none() {
                "open a workspace first"
            } else {
                "all toolboxes are off: see Open LLM Settings"
            }
            .into();
            return;
        }
        dialog.set_tools(tools);
        if tools != Tools::Off {
            self.warn_without_git(id);
        } else if dialog.is_waiting() {
            self.refuse(id);
        }
    }

    /// Without Git, nothing says which files are private.
    pub(super) fn warn_without_git(&self, id: Id) {
        let Some(root) = self.tree.as_ref().map(|tree| tree.root.clone()) else {
            return;
        };
        self.ask_server(id, move |send| {
            let root = root.canonicalize().unwrap_or(root);
            if !root.ancestors().any(|folder| folder.join(".git").exists()) {
                send(Update::Notice(NO_GIT));
            }
        });
    }
}

/// The question is whole here too, as its row may be out of sight.
fn question_for_others(id: Id, asks: String) -> (String, Vec<(char, &'static str, Action)>) {
    let mut question = format!("Send this question to {PROVIDER}? \"{asks}\"");
    let look = external::long_words(&asks);
    if !look.is_empty() {
        question += &format!(" {}", like_a_key(&look));
    }
    // Keys of their own, so that a habit from other questions does not send it.
    let options = vec![
        ('w', "Send", Action::Outside(id, asks.clone(), true)),
        ('r', "Refuse", Action::Outside(id, asks, false)),
    ];
    (question, options)
}

const ASKING: &str = "asking brave.ai";
const NO_GIT: &str = "tools on: this is not a Git repository, so every file in it can be read";
