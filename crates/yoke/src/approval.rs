//! Who approves what a model does. Everything that can need approval is
//! decided here, so that no tool can get around it.

use crate::llm::Tools;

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

/// What decides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    /// What the user has set for the dialog.
    Settings { tools: Tools, edits: bool },
}

impl Policy {
    pub fn decide(self, about: About) -> Decision {
        let Self::Settings { tools, edits } = self;
        match (about, tools) {
            (About::Results | About::Question, Tools::Off) => Decision::Refuse,
            (About::Results, Tools::On) => Decision::Allow,
            // Whatever the setting for tools is, nothing goes to a third party
            // before the user has agreed to it.
            (About::Results, Tools::Ask) | (About::Question, _) => Decision::Ask,
            (About::Changes, _) if edits => Decision::Ask,
            (About::Changes, _) => Decision::Refuse,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            let policy = Policy::Settings { tools, edits };
            let all = [About::Results, About::Question, About::Changes];
            let decided = all.map(|about| policy.decide(about));
            assert_eq!(decided, expected, "{tools:?}, {edits}");
        }
    }
}
