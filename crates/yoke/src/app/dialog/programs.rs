//! Programs that a model has written. The user is asked once in each dialog,
//! before the first one runs, and can take it back.

use std::collections::BTreeSet;

use yoke_llm::Call;

use super::steps::UNTIL_THEN;
use super::{App, Dialog, Update};
use crate::approval::{About, By, Decision, Ruling, Verdict};
use crate::disk::Id;
use crate::llm::Tools;
use crate::prompt::Action;
use crate::tools::servers::{May, NOT_RUN, Programs, Servers, Where, shown_places};
use crate::tools::{Outcome, Served};

/// What a step wants to run, and who has said what about that.
#[derive(Default)]
pub(super) struct Wanted {
    /// Where the user has not agreed to it yet.
    pub places: BTreeSet<Where>,
    by: Option<By>,
    pub verdict: Option<Box<Verdict>>,
}

impl Wanted {
    /// Puts it into the outcomes of the calls that run programs.
    pub fn note(self, served: &Served, calls: &[Call], outcomes: &mut [Outcome]) {
        for (call, outcome) in calls.iter().zip(outcomes) {
            if served
                .tool(&call.name)
                .is_none_or(|tool| tool.runs().is_none())
            {
                continue;
            }
            outcome.by = self.by;
            outcome.verdict.clone_from(&self.verdict);
            let refused = self.verdict.as_ref();
            if refused.is_some_and(|verdict| verdict.answer == Decision::Refuse) {
                outcome.refuse(call, NOT_RUN);
            }
        }
    }
}

impl Dialog {
    /// The calls of the last reply that run programs.
    pub(super) fn calls_that_run(&self) -> Vec<Call> {
        let served = self.served();
        let calls = self.running.iter().flat_map(|running| &running.calls);
        let runs = |call: &&Call| served.tool(&call.name).is_some_and(|t| t.runs().is_some());
        calls.filter(runs).cloned().collect()
    }

    /// Whether the model may run programs somewhere, without a question.
    pub(super) fn may_run_programs(&self) -> bool {
        let runs = !self.served().that_run().is_empty();
        runs && (self.is_yolo() || !self.agreed.places.is_empty())
    }

    pub(super) fn question_about_programs(&self) -> Option<(String, BTreeSet<Where>)> {
        let places = self.running.as_ref()?.programs.places.clone();
        let question = format!("Let this dialog run programs {}?", shown_places(&places));
        Some((question, places))
    }
}

impl App {
    /// Before a step whose calls run programs on these servers.
    pub(super) fn ask_about_programs(&mut self, id: Id, servers: BTreeSet<String>) {
        let Some(dialog) = self.dialog(id) else {
            return;
        };
        let Some(running) = &mut dialog.running else {
            return;
        };
        if let Ruling::Allow(by) = running.decides(About::Programs) {
            running.programs.by = Some(by);
            let programs = dialog.agreed.programs(May::Anywhere);
            self.start_tools(id, programs);
            return;
        }
        let Some(number) = self.does(id, "looking for tool servers") else {
            return;
        };
        let reach = self.servers(id);
        self.in_background(id, move |send| {
            send(Update::Places(number, reach.places(&servers)));
        });
    }

    /// This is where the programs of the step would run.
    pub(super) fn places_found(&mut self, id: Id, mut places: BTreeSet<Where>) {
        let Some(dialog) = self.dialog(id) else {
            return;
        };
        places.retain(|place| !dialog.agreed.places.contains(place));
        let Some(running) = &mut dialog.running else {
            return;
        };
        if places.is_empty() {
            // Otherwise no server is there, and the calls say that.
            let agreed = dialog.agreed.places.clone();
            running.programs.by = (!agreed.is_empty()).then_some(By::User);
            let programs = dialog.agreed.programs(May::Only(agreed));
            self.start_tools(id, programs);
            return;
        }
        running.programs.places = places;
        dialog.version += 1;
        self.rule(id, About::Programs);
    }

    /// `places` is what the user saw.
    pub(in crate::app) fn answer_about_programs(
        &mut self,
        id: Id,
        places: &BTreeSet<Where>,
        agreed: bool,
    ) {
        let asked = self.dialog(id).and_then(|d| d.question_about_programs());
        if asked.is_some_and(|(_, asked)| asked == *places) {
            self.decide_programs(id, agreed.then_some(By::User));
        }
    }

    /// Refused if nobody has allowed it.
    pub(super) fn decide_programs(&mut self, id: Id, by: Option<By>) {
        let Some(dialog) = self
            .dialog(id)
            .filter(|dialog| dialog.is_at(About::Programs))
        else {
            return;
        };
        let Some(running) = &mut dialog.running else {
            return;
        };
        running.programs.by = by;
        let mut places = std::mem::take(&mut running.programs.places);
        places.extend(dialog.agreed.places.iter().cloned());
        let may = match by {
            None => May::Refused,
            Some(By::Yolo) => May::Anywhere,
            Some(By::User) => {
                dialog.agreed.places.clone_from(&places);
                May::Only(places)
            }
            // A classifier has seen only these calls.
            Some(By::Classifier | By::Settings) => May::Only(places),
        };
        let programs: Programs = dialog.agreed.programs(may);
        dialog.version += 1;
        self.start_tools(id, programs);
    }

    /// Ends all that tool servers keep or run for a dialog, which goes on. The
    /// user is asked again before the next program.
    pub(super) fn end_programs(&mut self, id: Id) {
        let folder = self.files.servers.clone();
        let Some(dialog) = self.dialog(id) else {
            return;
        };
        let servers = Servers {
            folder,
            contexts: dialog.contexts.clone(),
            ..Servers::default()
        };
        let (contexts, ends) = servers.begin_anew();
        dialog.contexts = contexts;
        dialog.agreed.take_back();
        self.ending.retain(|end| !end.is_finished());
        self.ending.extend(ends);
    }

    /// In all dialogs, as another workspace is opened.
    pub(in crate::app) fn end_all_programs(&mut self) {
        let dialogs = self.documents.iter().filter(|d| d.dialog.is_some());
        let ids: Vec<_> = dialogs.map(|document| document.id).collect();
        for id in ids {
            self.end_programs(id);
        }
    }

    // ---- the setting ----

    pub(in crate::app) fn toggle_programs(&mut self) {
        if self.llm_start().is_none() {
            return;
        }
        let id = self.document().id;
        let Some(dialog) = self.dialog(id) else {
            return;
        };
        let servers = dialog.served().that_run();
        if dialog.wanted() == Tools::Off {
            self.notice = "turn on tools first: use Change LLM Tools".into();
        } else if servers.is_empty() {
            self.notice = "no tool of this dialog runs programs".into();
        } else if dialog.may_run_programs() {
            let yolo = dialog.is_yolo();
            self.end_programs(id);
            self.notice = if yolo {
                format!("programs are stopped. {UNTIL_THEN}")
            } else {
                "programs are stopped, and you are asked before the next one".into()
            };
        } else if dialog.is_waiting() && dialog.is_at(About::Programs) {
            self.decide_programs(id, Some(By::User));
        } else {
            let reach = self.servers(id);
            self.in_background(id, move |send| {
                send(Update::Agreed(reach.places(&servers)));
            });
        }
    }

    /// The user has allowed programs there before the model wanted any.
    pub(super) fn agreed_to_programs(&mut self, id: Id, places: BTreeSet<Where>) {
        let Some(dialog) = self.dialog(id) else {
            return;
        };
        if dialog.wanted() == Tools::Off {
            return;
        }
        self.notice = if places.is_empty() {
            "the tool server does not run".into()
        } else {
            let shown = shown_places(&places);
            dialog.agreed.places.extend(places);
            format!("the model may run programs {shown}, until this tab closes")
        };
    }
}

pub(super) fn options(id: Id, places: BTreeSet<Where>) -> Vec<(char, &'static str, Action)> {
    // A key of its own, so that a habit from other questions does not allow it.
    vec![
        ('x', "Allow", Action::Programs(id, places.clone(), true)),
        ('r', "Refuse", Action::Programs(id, places, false)),
    ]
}
