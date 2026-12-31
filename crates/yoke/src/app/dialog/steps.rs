//! What happens between a question and its reply. If the model may use tools,
//! that can be several requests, and what the tools find goes with the next.

use std::borrow::Cow;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use yoke_llm::{Call, Details, Server, Stop, Usage, ask};
use yoke_tui::printable;

use super::{App, AppMessage, Dialog, ONLY_IN_DIALOG, Update, like_a_key};
use crate::approval::{
    self, About, Approval, By, Classifier, Decision, Policy, Proposed, Ruling, Verdict,
};
use crate::dialogs::{End, Exchange, Step};
use crate::disk::Id;
use crate::llm::{Common, Start, Tools};
use crate::notes;
use crate::prompt::{Action, Item, List, Prompt, ToolAnswer};
use crate::tools::external::{self, Asking};
use crate::tools::{self, Asks, Boxes, Limit, Outcome, Served, Servers, State, Toolbox, servers};
use crate::tries::Tries;
use crate::words::{count, size};

pub(super) const REFUSED: &str = "the user refused";

/// An exchange that has not ended.
pub(super) struct Running {
    /// What it began with. A change to the dialog's own applies to the next
    /// question, except that of tools.
    start: Start,
    /// The size of the context, if it is known.
    context: Option<u64>,
    approval: Approval,
    /// A change to the setting applies to the next question.
    pub limit: Limit,
    /// Of the present request.
    pub tries: Tries,
    /// The server was asked again about the model.
    pub asked_details: bool,
    /// Of the request or the tools. What comes with another one is late.
    number: u64,
    doing: Doing,
    /// The same for the header.
    pub what: Cow<'static, str>,
    pub since: Instant,
    /// Of the last reply.
    pub calls: Vec<Call>,
    pub usage: Usage,
    /// This request is the last one, and the model cannot use tools any more.
    last: bool,
    /// Something of the last step has gone to a third party.
    went_outside: bool,
    /// The user has stopped it, but the server has not confirmed that.
    pub stopping: bool,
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
    /// The changes are made in their tabs, and are being saved.
    Saving,
    /// The user has agreed to a question, and a third party answers it.
    Outside {
        _asking: Asking,
    },
    /// A classifier looks at something.
    Deciding(About),
    /// The server is away, and is asked again then.
    Paused {
        until: Instant,
        why: String,
        /// Ends the thread that waits when it is dropped.
        _wake: Sender<()>,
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
    pub fn new(start: Start, context: Option<u64>, approval: Approval, limit: Limit) -> Self {
        Self {
            start,
            context,
            approval,
            limit,
            tries: Tries::default(),
            asked_details: false,
            number: 0,
            doing: Doing::Nothing,
            what: "waiting".into(),
            since: Instant::now(),
            calls: Vec::new(),
            usage: Usage::default(),
            last: false,
            went_outside: false,
            stopping: false,
        }
    }

    /// Changes what the header says.
    pub fn is_now(&mut self, what: &'static str) {
        if self.what != what {
            self.what = what.into();
            self.since = Instant::now();
        }
    }

    fn does(&mut self, doing: Doing, what: impl Into<Cow<'static, str>>) {
        self.doing = doing;
        self.what = what.into();
        self.since = Instant::now();
    }

    /// What is left of a pause before the server is asked again.
    pub fn pause(&self) -> Option<Duration> {
        match self.doing {
            Doing::Paused { until, .. } => Some(until.saturating_duration_since(Instant::now())),
            _ => None,
        }
    }

    /// Why the server is asked again, and how often it was.
    pub fn waits_because(&self) -> Option<(&str, usize)> {
        match &self.doing {
            Doing::Paused { why, .. } => Some((why, self.tries.count)),
            _ => None,
        }
    }

    /// The server has now described the model, which it did not at first.
    pub fn now_known(&mut self, details: &Details, start: &Option<Result<Start, String>>) {
        if let Some(Ok(start)) = start
            && start.server.kind() == self.start.server.kind()
            && start.model == self.start.model
        {
            self.context = self.context.or(details.context);
        }
    }

    pub fn may_go_on(&self) -> bool {
        !self.last
    }

    /// Whether something may be done, as it is set now.
    fn decides(&self, about: About) -> Ruling {
        let policy = Policy {
            approval: self.approval,
            tools: self.start.tools,
            edits: self.start.edits,
        };
        policy.decide(about)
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

    fn is_deciding(&self) -> Option<About> {
        match self.running.as_ref()?.doing {
            Doing::Deciding(about) => Some(about),
            _ => None,
        }
    }

    /// The user or a classifier has to say something about this.
    pub(super) fn is_at(&self, about: About) -> bool {
        self.waits_for().or(self.is_deciding()) == Some(about)
    }

    pub fn is_yolo(&self) -> bool {
        self.approval == Approval::Yolo
    }

    /// What the user must not miss.
    pub fn mark(&self) -> Option<String> {
        match self.approval {
            Approval::Settings => None,
            Approval::Classifier(classifier @ Classifier::StandIn(answer)) => {
                let mark = format!(" {}: {} ", classifier.name(), answer.name());
                Some(mark.to_uppercase())
            }
            Approval::Yolo => Some(" YOLO ".into()),
        }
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

    /// As if the server had refused the key. Returns whether it had.
    #[cfg(test)]
    pub fn refuse_key(&mut self, refused: bool) -> bool {
        std::mem::replace(&mut self.wrong_key, refused)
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
        // What yolo mode offered is not offered without it.
        let mut before = self.exchanges.iter().rev();
        let before = before.find(|exchange| self.is_yolo() || !exchange.yolo);
        let mut boxes = before.map_or_else(|| set.clone(), Exchange::boxes_now);
        // A workspace can be opened or closed in the middle.
        if workspace.is_none() {
            boxes.set(Toolbox::Workspace, State::Off);
        } else if boxes.state(Toolbox::Workspace) == State::Off {
            boxes.set(Toolbox::Workspace, set.state(Toolbox::Workspace));
        }
        if self.is_yolo() {
            boxes.offer_all(workspace.is_some());
        }
        boxes
    }

    /// What tool servers have for the next question. That stays as it was.
    pub(super) fn served(&self) -> Served {
        let last = self.exchanges.last();
        last.map_or_else(Served::default, |exchange| exchange.served.clone())
    }

    /// What is to go to a third party next in the last step.
    fn asks(&self) -> Option<Asks> {
        let calls = &self.exchanges.last()?.steps.last()?.calls;
        calls.iter().find_map(|(_, outcome)| outcome.asks.clone())
    }

    /// What one decision is about, in the last step.
    fn decided_about(&mut self, about: About) -> Vec<&mut Outcome> {
        let step = self.exchanges.last_mut().and_then(|e| e.steps.last_mut());
        let calls = step.into_iter().flat_map(|step| &mut step.calls);
        let one = |(_, outcome): &&mut (Call, Outcome)| match about {
            About::Results => outcome.is_found(),
            About::Question => outcome.asks.is_some(),
            About::Changes => outcome.change.is_some(),
        };
        let most = match about {
            About::Question => 1,
            _ => usize::MAX,
        };
        let outcomes = calls.filter(one).map(|(_, outcome)| outcome);
        outcomes.take(most).collect()
    }

    /// What a classifier has said before the user was asked, for the question.
    fn asks_because(&mut self, about: About) -> String {
        let verdict = self.decided_about(about).into_iter().next();
        let verdict = verdict.and_then(|outcome| outcome.verdict.as_deref());
        verdict.map_or(String::new(), |Verdict { from, reason, .. }| {
            format!(" ({from}: {})", printable(reason))
        })
    }

    /// The same for a classifier.
    fn action(&self, about: About) -> Option<approval::Action> {
        let calls = &self.exchanges.last()?.steps.last()?.calls;
        Some(match about {
            About::Results => approval::Action::Send {
                results: calls
                    .iter()
                    .filter(|(_, outcome)| outcome.is_found())
                    .map(|(call, outcome)| (call.clone(), outcome.result.clone()))
                    .collect(),
                to: self.running.as_ref()?.start.server.to_string(),
                remote: self.remote(),
            },
            About::Question => {
                let Asks { text, to, .. } = self.asks()?;
                approval::Action::AskOutside { question: text, to }
            }
            About::Changes => {
                let changes = calls.iter().filter_map(|(_, o)| o.change.as_ref());
                let proposed = changes.map(|change| Proposed {
                    name: change.name.clone(),
                    kind: change.kind,
                    lines: change.shown.clone(),
                    text: change.text.to_string(),
                });
                approval::Action::Change {
                    changes: proposed.collect(),
                }
            }
        })
    }

    /// Whether the model may use tools for the next question.
    pub(super) fn tools(&self, boxes: &Boxes) -> Tools {
        let able = self.details.as_ref().and_then(|details| details.tools);
        match &self.start {
            Some(Ok(_)) if *boxes == Boxes::NONE || able == Some(false) => Tools::Off,
            Some(Ok(_)) if self.is_yolo() => Tools::On,
            Some(Ok(start)) => start.tools,
            _ => Tools::Off,
        }
    }

    /// What the header says about tools, or nothing if they are off.
    pub(super) fn tools_shown(&self, workspace: Option<&Path>) -> String {
        let wanted = match &self.start {
            Some(Ok(_)) if self.is_yolo() => Tools::On,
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
            } else if matches!(&self.start, Some(Ok(start)) if start.edits || self.is_yolo()) {
                shown += ", edits";
            }
            // The one for the workspace is what everybody expects.
            for toolbox in boxes.open().filter(|t| *t != Toolbox::Workspace) {
                shown += &format!(", {}", toolbox.shown());
            }
            // Before the first question, nobody knows which servers there are.
            let last = self.exchanges.last();
            let looked = last.is_some_and(|last| last.boxes.others().next().is_some());
            let served = self.served();
            for (name, state) in boxes.others() {
                if state == State::Open && (served.has(name) || !looked) {
                    shown += &format!(", {}", served.shown(name));
                } else if looked && !served.has(name) {
                    shown += &format!(", {}: no server", printable(name));
                }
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
        // What is said about steps depends on it.
        self.version += 1;
        if let Some(running) = &mut self.running
            && running.start.server.kind() == start.server.kind()
        {
            running.start.tools = tools;
        }
    }
}

/// Interrupted questions.
impl Dialog {
    /// Whether going on would send what was sent last. The server then still
    /// has it in its cache, and the model does not notice anything.
    pub(super) fn is_same_round(&self, start: &Start, boxes: &Boxes) -> bool {
        self.exchanges.last().is_some_and(|last| {
            last.is_held()
                && last.kind == start.server.kind()
                && last.model == start.model
                && last.think == start.think
                && last.yolo == self.is_yolo()
                && last.edits == (start.edits || self.is_yolo())
                && last.boxes_now() == *boxes
        })
    }

    /// Goes on with the last question after its last completed step.
    pub(super) fn resume(&mut self, mut running: Running) {
        let Some(last) = self.exchanges.last_mut() else {
            return;
        };
        last.steps.retain(|step| step.sent);
        last.thinking.clear();
        last.reply.clear();
        last.usage = None;
        last.end = None;
        if let Some(step) = last.steps.last() {
            running.usage = step.usage;
            // It was already told to answer.
            running.last = step.calls.iter().any(|(_, outcome)| outcome.is_last());
        }
        self.running = Some(running);
        self.version += 1;
        self.page.scroll(isize::MAX);
        self.at_end = true;
    }

    /// Tells the model once that there are only a few steps left. It is told
    /// with the results of the last step.
    pub(super) fn tell_the_limit(&mut self) {
        let (Some(exchange), Some(running)) = (self.exchanges.last_mut(), &self.running) else {
            return;
        };
        let told = exchange.steps.iter().any(|step| step.note.is_some());
        let left = running.limit.left(exchange.steps.len());
        // Those that end anyway say why.
        let left = left.filter(|_| !told && !running.last);
        if let Some(step) = exchange.steps.last_mut().filter(|step| step.sent) {
            step.note = left.map(notes::left);
        }
    }

    pub(super) fn is_paused(&self) -> bool {
        self.running.as_ref().is_some_and(|r| r.pause().is_some())
    }

    /// The key was wrong, and was read again.
    pub(super) fn use_server(&mut self, server: Option<Server>) {
        self.wrong_key = false;
        let Some(server) = server else { return };
        let running = self.running.as_mut().map(|running| &mut running.start);
        let own = self.start.as_mut().and_then(|start| start.as_mut().ok());
        let same = running.into_iter().chain(own);
        for start in same.filter(|start| start.server.kind() == server.kind()) {
            start.server = server.clone();
        }
    }

    /// Ends the last step if it did not get to the model. If something of it
    /// went to a third party, it counts, and this returns its line.
    pub(super) fn close_step(&mut self) -> Option<String> {
        let outside = self.running.as_ref().is_some_and(|r| r.went_outside);
        let step = self.exchanges.last_mut().and_then(|e| e.steps.last_mut());
        let step = step.filter(|step| !step.sent)?;
        // What was not made must not look as if it was.
        for (call, outcome) in &mut step.calls {
            if outcome.change.is_some() {
                *outcome = Outcome::refused(call, "stopped before it was made");
            } else if outcome.asks.is_some() {
                *outcome = Outcome::refused(call, "stopped before it was sent");
            }
        }
        step.sent = outside;
        self.tell_the_limit();
        let step = self.exchanges.last()?.steps.last()?;
        outside.then(|| step.line())
    }
}

impl App {
    pub(super) fn dialog(&mut self, id: Id) -> Option<&mut Dialog> {
        let index = self.index(id)?;
        self.documents[index].dialog.as_deref_mut()
    }

    /// How a dialog reaches tool servers.
    fn servers(&mut self, id: Id) -> Servers {
        let folder = self.files.servers.clone();
        let dialog = self.dialog(id);
        let running = dialog.as_ref().and_then(|dialog| dialog.running.as_ref());
        Servers {
            folder,
            email: running.and_then(|running| running.start.email.clone()),
            kept: dialog.map(|dialog| dialog.kept.clone()).unwrap_or_default(),
        }
    }

    /// Looks for the servers of the toolboxes that are on, unless the dialog
    /// knows them already. Then the model is asked.
    pub(super) fn find_servers(&mut self, id: Id) {
        let servers = self.servers(id);
        let last = self.dialog(id).and_then(|dialog| dialog.exchanges.last());
        let last = last.filter(|exchange| exchange.tools != Tools::Off);
        let (missing, served) =
            last.map_or_else(Default::default, |e| (e.without_server(), e.served.clone()));
        if missing.is_empty() {
            self.ask_model(id);
            return;
        }
        let Some(number) = self.does(id, "looking for tool servers") else {
            return;
        };
        self.ask_server(id, move |send| {
            send(Update::Servers(number, servers.find(&missing, &served)));
        });
    }

    pub(super) fn servers_found(&mut self, id: Id, found: servers::Found) {
        if !found.notices.is_empty() {
            self.notice = printable(&found.notices.join("; "));
        }
        let last = self
            .dialog(id)
            .and_then(|dialog| dialog.exchanges.last_mut());
        if let Some(exchange) = last.filter(|exchange| exchange.served != found.served) {
            exchange.served = found.served;
            let line = exchange.servers_line();
            self.add_to_file(id, line);
        }
        self.ask_model(id);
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
        let offered = offered.map(|e| (e.tools, e.allowed()));
        let system = dialog.system_sent().map(|(system, _)| system.to_owned());
        let Some(running) = &mut dialog.running else {
            return;
        };
        let mut request = running.start.request(messages);
        request.system = system.unwrap_or_default();
        if let Some((tools, allowed)) = offered
            && tools != Tools::Off
        {
            request.tools = allowed.tools();
            request.last = running.last;
        }
        running.number = number;
        let stop = ask(request, move |event| {
            let update = Update::Reply(number, event);
            sender.send(AppMessage::Dialog(id, update)).is_ok()
        });
        running.does(Doing::Asking(stop), "waiting");
    }

    /// The server is away. The request stays the same, so for the model
    /// nothing has happened.
    pub(super) fn wait_for_server(&mut self, id: Id, why: String, pause: Duration) {
        let Some(number) = self.does(id, "waiting for the server: again in") else {
            return;
        };
        let (_wake, woken) = channel();
        if let Some(running) = self.dialog(id).and_then(|dialog| dialog.running.as_mut()) {
            running.doing = Doing::Paused {
                until: Instant::now() + pause,
                why,
                _wake,
            };
        }
        self.ask_server(id, move |send| {
            // Otherwise nobody waits for it any more.
            if woken.recv_timeout(pause) == Err(RecvTimeoutError::Timeout) {
                send(Update::Again(number));
            }
        });
    }

    /// Of a half reply, nothing is kept.
    pub(super) fn ask_again(&mut self, id: Id) {
        let Some(dialog) = self.dialog(id).filter(|dialog| dialog.is_paused()) else {
            return;
        };
        if let Some(exchange) = dialog.exchanges.last_mut() {
            exchange.reply.clear();
            exchange.thinking.clear();
        }
        self.ask_model(id);
    }

    /// The model wants tools to be run.
    pub(super) fn run_tools(&mut self, id: Id) {
        let workspace = self.workspace_for_edits(id);
        let servers = self.servers(id);
        let sender = self.sender.clone();
        let Some(dialog) = self.dialog(id) else {
            return;
        };
        let last = dialog.exchanges.last();
        let steps = last.map_or(0, |exchange| exchange.steps.len());
        let mut allowed = last.map(Exchange::allowed).unwrap_or_default();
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
        let why = if !running.limit.may_go_on(steps) {
            Some(tools::NO_MORE)
        } else if running.decides(About::Results) == Ruling::Refuse {
            Some(REFUSED)
        } else {
            None
        };
        allowed.edits &= running.decides(About::Changes) != Ruling::Refuse;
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
            let workspace = workspace();
            let outcomes = tools::run(workspace.as_ref(), &servers, &mut allowed, &calls, &cancel);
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
        running.went_outside = false;
        if !running.last && !tools::fits(running.context, running.usage, &outcomes) {
            running.last = true;
            outcomes = tools::refuse_found(&calls, outcomes, tools::FULL);
        }
        exchange.steps.push(Step {
            thinking: std::mem::take(&mut exchange.thinking),
            text: std::mem::take(&mut exchange.reply),
            calls: calls.into_iter().zip(outcomes).collect(),
            usage: running.usage,
            sent: false,
            note: None,
        });
        dialog.version += 1;
        self.ask_about_results(id);
    }

    fn ask_about_results(&mut self, id: Id) {
        let Some(dialog) = self.dialog(id) else {
            return;
        };
        let Some(ruling) = dialog.running.as_ref().map(|r| r.decides(About::Results)) else {
            return;
        };
        let step = dialog.exchanges.last().and_then(|e| e.steps.last());
        let found = step.is_some_and(|step| step.calls.iter().any(|(_, o)| o.is_found()));
        match ruling {
            Ruling::Refuse => self.refuse(id),
            Ruling::Allow(by) => self.send_results(id, by),
            _ if !found => self.ask_outside(id),
            Ruling::Ask => self.wait_for_user(id, About::Results),
            Ruling::Classify(classifier) => self.classify(id, About::Results, classifier),
        }
    }

    /// The model may have what the tools found.
    fn send_results(&mut self, id: Id, by: By) {
        let step = self
            .dialog(id)
            .and_then(|dialog| dialog.exchanges.last_mut()?.steps.last_mut());
        let calls = step.into_iter().flat_map(|step| &mut step.calls);
        for (_, outcome) in calls.filter(|(_, outcome)| outcome.is_found()) {
            outcome.by = Some(by);
        }
        self.ask_outside(id);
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
        let ruling = dialog.running.as_ref().map(|r| r.decides(About::Question));
        let step = dialog.exchanges.last().and_then(|e| e.steps.last());
        if !step.is_some_and(|step| step.calls.iter().any(|(_, o)| o.asks.is_some())) {
            self.ask_for_changes(id);
            return;
        }
        match ruling {
            // The user has turned off tools meanwhile.
            Some(Ruling::Refuse) => self.refuse(id),
            Some(Ruling::Allow(by)) => {
                self.wait_for_user(id, About::Question);
                self.allow(id, by);
            }
            Some(Ruling::Classify(classifier)) => self.classify(id, About::Question, classifier),
            _ => self.wait_for_user(id, About::Question),
        }
    }

    /// `asks` is what the user saw.
    pub(in crate::app) fn answer_about_question(&mut self, id: Id, asks: &Asks, agreed: bool) {
        self.decide_question(id, asks, agreed.then_some(By::User));
    }

    /// Refused if nobody has allowed it.
    fn decide_question(&mut self, id: Id, asks: &Asks, by: Option<By>) {
        let servers = self.servers(id);
        let sender = self.sender.clone();
        let Some(dialog) = self
            .dialog(id)
            .filter(|dialog| dialog.waits_for() == Some(About::Question))
        else {
            return;
        };
        let served = dialog.served();
        let step = dialog.exchanges.last_mut().and_then(|e| e.steps.last_mut());
        let (Some(step), Some(running)) = (step, &mut dialog.running) else {
            return;
        };
        let mut calls = step.calls.iter_mut();
        let Some(place) = calls.position(|(_, outcome)| outcome.asks.is_some()) else {
            return;
        };
        let (call, outcome) = &mut step.calls[place];
        if outcome.asks.as_ref() != Some(asks) {
            return;
        }
        dialog.version += 1;
        if by.is_none() {
            outcome.refuse(call, asks.refused());
            self.ask_outside(id);
            return;
        }
        let verdict = outcome.verdict.take();
        *outcome = external::on_its_way(call);
        outcome.by = by;
        outcome.verdict = verdict;
        dialog.runs += 1;
        let number = dialog.runs;
        running.number = number;
        let report = move |outcome| {
            let update = Update::Answered(number, place, Box::new(outcome));
            let _ = sender.send(AppMessage::Dialog(id, update));
        };
        let asking = match served.tool(&call.name) {
            Some(tool) => servers.send(&tool, call, asks, report),
            None => {
                let external = &running.start.external;
                Some(external.ask(call, asks.text.clone(), report))
            }
        };
        let Some(_asking) = asking else {
            outcome.refuse(call, "not sent");
            self.ask_outside(id);
            return;
        };
        running.went_outside = true;
        running.does(Doing::Outside { _asking }, asks.doing());
        // Whatever happens now, it was sent.
        let line = step.asked_line(place, asks);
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
        let mut full = Outcome::refused(call, tools::FULL);
        full.by = outcome.by;
        full.verdict = outcome.verdict.clone();
        *outcome = Outcome {
            by: outcome.by,
            verdict: outcome.verdict.take(),
            ..answer
        };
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
    pub(super) fn ask_for_changes(&mut self, id: Id) {
        let Some(dialog) = self.dialog(id) else {
            return;
        };
        let ruling = dialog.running.as_ref().map(|r| r.decides(About::Changes));
        let step = dialog.exchanges.last().and_then(|e| e.steps.last());
        if !step.is_some_and(|step| step.calls.iter().any(|(_, o)| o.change.is_some())) {
            self.send_step(id);
            return;
        }
        match ruling {
            // The user has stopped edits meanwhile.
            None | Some(Ruling::Refuse) => self.refuse_changes(id, REFUSED),
            Some(Ruling::Allow(by)) => {
                self.wait_for_user(id, About::Changes);
                self.allow(id, by);
            }
            Some(Ruling::Classify(classifier)) => self.classify(id, About::Changes, classifier),
            _ => self.wait_for_user(id, About::Changes),
        }
    }

    /// Answers yes to what waits for the user, in their place.
    fn allow(&mut self, id: Id, by: By) {
        let Some(dialog) = self.dialog(id) else {
            return;
        };
        match dialog.waits_for() {
            None => {}
            Some(About::Results) => self.send_results(id, by),
            Some(About::Changes) => self.decide_changes(id, Some(by)),
            Some(About::Question) => {
                if let Some(asks) = dialog.asks() {
                    self.decide_question(id, &asks, Some(by));
                }
            }
        }
    }

    // ---- the classifier ----

    /// Has the classifier look at what the last step wants to do.
    fn classify(&mut self, id: Id, about: About, classifier: Classifier) {
        let (sender, judge, patience) = (self.sender.clone(), self.judge.clone(), self.patience);
        let Some(action) = self.dialog(id).and_then(|dialog| dialog.action(about)) else {
            return;
        };
        let Some(number) = self.does(id, "deciding") else {
            return;
        };
        if let Some(running) = self.dialog(id).and_then(|dialog| dialog.running.as_mut()) {
            running.doing = Doing::Deciding(about);
        }
        thread::spawn(move || {
            let verdict = approval::verdict(judge, classifier, action, patience);
            let update = Update::Decided(number, verdict);
            let _ = sender.send(AppMessage::Dialog(id, update));
        });
    }

    pub(super) fn decided(&mut self, id: Id, verdict: Verdict) {
        let Some(dialog) = self.dialog(id) else {
            return;
        };
        let Some(about) = dialog.is_deciding() else {
            return;
        };
        let ruling = dialog.running.as_ref().map(|r| r.decides(about));
        if !matches!(ruling, Some(Ruling::Classify(_))) {
            // The user has changed the settings meanwhile.
            self.decide_again(id, about);
            return;
        }
        let answer = verdict.answer;
        for outcome in dialog.decided_about(about) {
            outcome.verdict = Some(Box::new(verdict.clone()));
        }
        self.wait_for_user(id, about);
        match (answer, about) {
            (Decision::Ask, _) => {}
            (Decision::Allow, _) => self.allow(id, By::Classifier),
            (Decision::Refuse, About::Results) => self.refuse(id),
            (Decision::Refuse, About::Question) => {
                if let Some(asks) = self.dialog(id).and_then(|dialog| dialog.asks()) {
                    self.decide_question(id, &asks, None);
                }
            }
            (Decision::Refuse, About::Changes) => self.decide_changes(id, None),
        }
    }

    fn decide_again(&mut self, id: Id, about: About) {
        match about {
            About::Results => self.ask_about_results(id),
            About::Question => self.ask_outside(id),
            About::Changes => self.ask_for_changes(id),
        }
    }

    /// The changes of the last step are in their tabs, and are being saved.
    pub(super) fn is_saving(&mut self, id: Id) -> Option<u64> {
        let number = self.does(id, "saving")?;
        let running = self.dialog(id)?.running.as_mut()?;
        running.doing = Doing::Saving;
        Some(number)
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
        }
        dialog.tell_the_limit();
        let step = dialog.exchanges.last().and_then(|e| e.steps.last());
        if let Some(line) = step.map(Step::line) {
            self.add_to_file(id, line);
        }
        let running = self.dialog(id).and_then(|dialog| dialog.running.as_ref());
        if running.is_some_and(|running| running.stopping) {
            self.stop_exchange(id);
        } else {
            self.ask_model(id);
        }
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
            let harmless = outcome.harmless && outcome.asks.is_none();
            if (all || !own) && !harmless {
                outcome.refuse(call, REFUSED);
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
        let because = dialog.waits_for().map(|about| dialog.asks_because(about));
        let because = because.unwrap_or_default();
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
                let Some(asks) = step.calls.iter().find_map(|(_, o)| o.asks.clone()) else {
                    return;
                };
                let (question, options) = question_for_others(id, asks);
                self.show_question(question + &because, options, expected);
                return;
            }
            About::Changes => {
                let (question, options) = self.question_about_changes(id);
                self.show_question(question + &because, options, expected);
                return;
            }
        }
        let found = step.calls.iter();
        let found = found.filter(|(_, o)| o.change.is_none() && !o.harmless);
        let found: Vec<_> = found.map(|(_, outcome)| outcome.result.len()).collect();
        let bytes: usize = found.iter().sum();
        let results = count(found.len(), "result", "results");
        let to = running.start.server.to_string().replace("http://", "");
        let question = format!("Send {results} ({}) to {to}?{because}", size(bytes as u64));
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
            ToolAnswer::Send => self.send_results(id, By::User),
            ToolAnswer::Always => {
                dialog.set_tools(Tools::On);
                self.send_results(id, By::User);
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
                match &running.doing {
                    Doing::Asking(stop) => stop.stop(),
                    // It is known soon whether the changes were made.
                    Doing::Saving => {}
                    _ => self.stop_exchange(id),
                }
            }
        }
    }

    fn stop_exchange(&mut self, id: Id) {
        if let Some(dialog) = self.dialog(id) {
            dialog.version += 1;
            let line = dialog.close_step();
            dialog.end(End::Stopped);
            if let Some(line) = line {
                self.add_to_file(id, line);
            }
            self.exchange_ended(id);
        }
    }

    // ---- who approves ----

    /// What the settings say about approval counts when it changes. Otherwise
    /// the user has decided something else for this session.
    pub(super) fn common_is_set(&mut self, common: Common) {
        let approval = common.approval;
        self.limit = common.limit;
        if self.approval_set != approval {
            self.approval_set = approval;
            self.set_approval(approval);
        }
    }

    /// Goes back to what was in use before yolo mode.
    pub(in crate::app) fn toggle_yolo(&mut self) {
        self.set_approval(if self.approval == Approval::Yolo {
            self.before_yolo
        } else {
            Approval::Yolo
        });
    }

    /// For all dialogs. In yolo mode, what waits for the user is allowed.
    /// Otherwise it goes on waiting, as they are there already.
    pub(in crate::app) fn set_approval(&mut self, approval: Approval) {
        let before = self.approval;
        if before == approval {
            return;
        }
        if before != Approval::Yolo {
            self.before_yolo = before;
        }
        self.approval = approval;
        let now = match approval {
            Approval::Settings => SETTINGS,
            Approval::Classifier(Classifier::StandIn(answer)) => stands_in(answer),
            Approval::Yolo => YOLO_ON,
        };
        let ended = if before == Approval::Yolo {
            "yolo mode is off: "
        } else {
            ""
        };
        self.notice = format!("{ended}{now}");
        let (mut waiting, mut deciding) = (Vec::new(), Vec::new());
        for document in &mut self.documents {
            let Some(dialog) = &mut document.dialog else {
                continue;
            };
            dialog.approval = approval;
            if let Some(running) = &mut dialog.running {
                running.approval = approval;
            }
            if dialog.is_waiting() {
                waiting.push(document.id);
            }
            if let Some(about) = dialog.is_deciding() {
                deciding.push((document.id, about));
            }
        }
        for (id, about) in deciding {
            self.decide_again(id, about);
        }
        if approval != Approval::Yolo {
            return;
        }
        if let Some(Prompt::Choice { options, .. }) = &self.prompt
            && options.iter().any(|(.., action)| {
                matches!(
                    action,
                    Action::Tools(..) | Action::Edits(..) | Action::Outside(..)
                )
            })
        {
            self.prompt = None;
        }
        for id in waiting {
            self.allow(id, By::Yolo);
        }
    }

    pub(in crate::app) fn change_approval(&mut self) {
        let item = |approval: Approval| {
            let (title, about) = match approval {
                Approval::Settings => ("settings".into(), "what is set for tools and edits"),
                Approval::Classifier(classifier @ Classifier::StandIn(answer)) => (
                    format!("{}: {}", classifier.name(), answer.name()),
                    stands_in(answer),
                ),
                Approval::Yolo => (
                    "yolo".into(),
                    "nothing is asked, and what is off is allowed",
                ),
            };
            let used = if approval == self.approval {
                "in use: "
            } else {
                ""
            };
            Item {
                title,
                note: format!("{used}{about}"),
                action: Action::Approval(approval),
            }
        };
        let stand_ins = Decision::ALL.map(|a| Approval::Classifier(Classifier::StandIn(a)));
        let all = [Approval::Settings].into_iter().chain(stand_ins);
        let items = all.chain([Approval::Yolo]).map(item).collect();
        self.prompt = Some(Prompt::List(List::new("Approval", items)));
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
        if dialog.is_yolo() {
            self.notice = UNTIL_THEN.into();
        } else if tools != Tools::Off {
            self.warn_without_git(id);
        } else if dialog.is_waiting() || dialog.is_deciding().is_some() {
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
fn question_for_others(id: Id, asks: Asks) -> (String, Vec<(char, &'static str, Action)>) {
    let mut question = asks.question();
    let look = external::long_words(&asks.text);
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

const YOLO_ON: &str =
    "yolo mode: nothing is asked any more, and a file can mislead a model. Commit to Git first";
/// For a setting that yolo mode overrides.
pub(super) const UNTIL_THEN: &str = "yolo mode is on, so this counts once that is off";
const SETTINGS: &str = "the settings decide again";

fn stands_in(answer: Decision) -> &'static str {
    match answer {
        Decision::Ask => "you are asked, as with the settings",
        Decision::Allow => {
            "what you would be asked is allowed, and nothing checks it. Commit to Git first"
        }
        Decision::Refuse => "what you would be asked is refused",
    }
}
const NO_GIT: &str = "tools on: this is not a Git repository, so every file in it can be read";
