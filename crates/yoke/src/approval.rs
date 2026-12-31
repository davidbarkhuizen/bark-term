//! Who approves what a model does. Everything that can need approval is
//! decided here, so that no tool can get around it.

use std::sync::Arc;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread;
use std::time::Duration;

use yoke_llm::Call;

use crate::llm::Tools;
use crate::tools::Kind;

/// What a model wants to do, in the order in which it is decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum About {
    /// What the tools found is sent to the model.
    Results,
    /// A question goes to a third party. Each is decided alone.
    Question,
    /// Files are changed.
    Changes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Refuse,
    /// The user decides.
    Ask,
}

impl Decision {
    pub const ALL: [Self; 3] = [Self::Ask, Self::Allow, Self::Refuse];

    /// For the settings and the file of a dialog.
    pub fn name(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Refuse => "refuse",
            Self::Ask => "ask",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|answer| answer.name() == name)
    }
}

/// Who has allowed something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Settings,
    User,
    Classifier,
    Yolo,
}

impl By {
    const ALL: [Self; 4] = [Self::Settings, Self::User, Self::Classifier, Self::Yolo];

    /// For the file of a dialog.
    pub fn name(self) -> &'static str {
        match self {
            Self::Settings => "settings",
            Self::User => "user",
            Self::Classifier => "classifier",
            Self::Yolo => "yolo",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|by| by.name() == name)
    }
}

/// How approval works, for all dialogs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Approval {
    /// What the user has set for each dialog.
    #[default]
    Settings,
    /// The same, but this answers where the user would be asked.
    Classifier(Classifier),
    /// Everything is allowed, without a question.
    Yolo,
}

/// Something that looks at what a model wants to do. There is no real one yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Classifier {
    /// Looks at nothing, and always gives this answer.
    StandIn(Decision),
}

/// What is to be done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ruling {
    Allow(By),
    Refuse,
    /// The user decides.
    Ask,
    /// This decides, which takes a while.
    Classify(Classifier),
}

/// Everything that a decision depends on.
#[derive(Clone, Copy, Debug)]
pub struct Policy {
    pub approval: Approval,
    pub tools: Tools,
    pub edits: bool,
}

impl Policy {
    pub fn decide(self, about: About) -> Ruling {
        if self.approval == Approval::Yolo {
            return Ruling::Allow(By::Yolo);
        }
        // The settings come first, so that no classifier can get around them.
        match (self.by_settings(about), self.approval) {
            (Decision::Allow, _) => Ruling::Allow(By::Settings),
            (Decision::Refuse, _) => Ruling::Refuse,
            (Decision::Ask, Approval::Classifier(classifier)) => Ruling::Classify(classifier),
            (Decision::Ask, _) => Ruling::Ask,
        }
    }

    fn by_settings(self, about: About) -> Decision {
        match (about, self.tools) {
            (About::Results | About::Question, Tools::Off) => Decision::Refuse,
            (About::Results, Tools::On) => Decision::Allow,
            // Whatever the setting for tools is, nothing goes to a third party
            // before the user has agreed to it.
            (About::Results, Tools::Ask) | (About::Question, _) => Decision::Ask,
            (About::Changes, _) if self.edits => Decision::Ask,
            (About::Changes, _) => Decision::Refuse,
        }
    }
}

/// What a classifier gets: all of what would be done, and nothing of what the
/// model says about it, as that could be meant to persuade.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Send {
        /// Each call, and what came of it.
        results: Vec<(Call, String)>,
        to: String,
        /// Not on the user's network. None if that is not known.
        remote: Option<bool>,
    },
    AskOutside {
        question: String,
        to: String,
    },
    /// All changes of a step, in order.
    Change {
        changes: Vec<Proposed>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proposed {
    /// Where the file is in the workspace.
    pub name: String,
    pub kind: Kind,
    /// The lines that go and come, and some around them.
    pub lines: Vec<String>,
    /// The whole file afterwards.
    pub text: String,
}

/// What a classifier has answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verdict {
    /// The name of the classifier.
    pub from: String,
    pub answer: Decision,
    /// For the user. The model never gets it, as it could say how to get
    /// around the classifier.
    pub reason: String,
}

impl Classifier {
    /// The user sees it wherever this has decided.
    pub fn name(self) -> &'static str {
        match self {
            Self::StandIn(_) => "stand-in",
        }
    }

    /// Can take long, or fail.
    fn classify(self, _: &Action) -> Result<(Decision, String), String> {
        match self {
            Self::StandIn(answer) => Ok((answer, format!("set to {}", answer.name()))),
        }
    }
}

/// Runs a classifier. The tests have others.
pub type Judge =
    Arc<dyn Fn(Classifier, &Action) -> Result<(Decision, String), String> + Send + Sync>;

pub fn judge() -> Judge {
    Arc::new(Classifier::classify)
}

/// How long to wait for a classifier.
pub const PATIENCE: Duration = Duration::from_secs(30);

/// Waits for what the classifier says. Whatever goes wrong, the user is asked.
pub fn verdict(judge: Judge, classifier: Classifier, action: Action, limit: Duration) -> Verdict {
    let (send, answer) = channel();
    thread::spawn(move || {
        let _ = send.send(judge(classifier, &action));
    });
    let (answer, reason) = match answer.recv_timeout(limit) {
        Ok(Ok(answer)) => answer,
        Ok(Err(why)) => (Decision::Ask, why),
        Err(RecvTimeoutError::Timeout) => {
            let reason = format!("no answer in {} s", limit.as_secs());
            (Decision::Ask, reason)
        }
        Err(RecvTimeoutError::Disconnected) => (Decision::Ask, "it broke off".into()),
    };
    Verdict {
        from: classifier.name().into(),
        answer,
        reason,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [About; 3] = [About::Results, About::Question, About::Changes];

    #[test]
    fn the_settings_decide_about_every_action() {
        use Decision::{Allow, Ask, Refuse};
        for (tools, edits, expected) in [
            (Tools::Off, false, [Refuse, Refuse, Refuse]),
            (Tools::Ask, false, [Ask, Ask, Refuse]),
            (Tools::On, false, [Allow, Ask, Refuse]),
            // Tools can be turned off after a change was proposed.
            (Tools::Off, true, [Refuse, Refuse, Ask]),
            (Tools::Ask, true, [Ask, Ask, Ask]),
            (Tools::On, true, [Allow, Ask, Ask]),
        ] {
            let decided = |approval| {
                let policy = Policy {
                    approval,
                    tools,
                    edits,
                };
                ALL.map(|about| policy.decide(about))
            };
            let rulings = |ask| {
                expected.map(|decision| match decision {
                    Allow => Ruling::Allow(By::Settings),
                    Refuse => Ruling::Refuse,
                    Ask => ask,
                })
            };
            let context = format!("{tools:?}, {edits}");
            let settings = decided(Approval::Settings);
            assert_eq!(settings, rulings(Ruling::Ask), "{context}");
            assert_eq!(decided(Approval::Yolo), [Ruling::Allow(By::Yolo); 3]);
            // A classifier is only asked where the user would be.
            for answer in Decision::ALL {
                let classifier = Classifier::StandIn(answer);
                let expected = rulings(Ruling::Classify(classifier));
                let decided = decided(Approval::Classifier(classifier));
                assert_eq!(decided, expected, "{context}");
            }
        }
    }

    #[test]
    fn whatever_goes_wrong_the_user_is_asked() {
        let action = || Action::AskOutside {
            question: "which?".into(),
            to: "somebody".into(),
        };
        let stand_in = Classifier::StandIn(Decision::Allow);
        let long = Duration::from_secs(10);
        let given = verdict(judge(), stand_in, action(), long);
        assert_eq!(
            (given.answer, &*given.reason),
            (Decision::Allow, "set to allow")
        );
        assert_eq!(given.from, "stand-in");

        let failing: Judge = Arc::new(|_, _| Err("no model".into()));
        let breaking: Judge = Arc::new(|_, _| panic!("on purpose"));
        let slow: Judge = Arc::new(|_, _| {
            thread::sleep(Duration::from_secs(2));
            Ok((Decision::Allow, String::new()))
        });
        for (judge, limit, reason) in [
            (failing, long, "no model"),
            (breaking, long, "it broke off"),
            (slow, Duration::ZERO, "no answer in 0 s"),
        ] {
            let given = verdict(judge, stand_in, action(), limit);
            assert_eq!((given.answer, &*given.reason), (Decision::Ask, reason));
        }
    }
}
