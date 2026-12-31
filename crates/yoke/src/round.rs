//! How far a question has got, and what its model may still do. It is the same
//! for a dialog and for `--ask`.

use yoke_llm::{Call, Usage};

use crate::notes;
use crate::tools::{self, Limit, Outcome};

pub struct Round {
    pub limit: Limit,
    /// The size of the context, if it is known.
    pub context: Option<u64>,
    /// Of the last reply.
    pub usage: Usage,
    /// The next request is the last one, and the model cannot use tools any
    /// more.
    pub last: bool,
}

impl Round {
    pub fn new(limit: Limit, context: Option<u64>) -> Self {
        Self {
            limit,
            context,
            usage: Usage::default(),
            last: false,
        }
    }

    /// Whether calls may be run after this many steps. Otherwise the model has
    /// to answer now.
    pub fn may_run(&mut self, steps: usize) -> bool {
        self.last |= !self.limit.may_go_on(steps);
        !self.last
    }

    /// Whether these results leave room in the context. Otherwise the model has
    /// to answer now.
    pub fn takes(&mut self, outcomes: &[Outcome]) -> bool {
        let fits = tools::fits(self.context, self.usage, outcomes);
        self.last |= !fits;
        fits
    }

    /// What is sent of these results: nothing that was found, if they do not
    /// fit.
    pub fn take(&mut self, calls: &[Call], outcomes: Vec<Outcome>) -> Vec<Outcome> {
        if self.last || self.takes(&outcomes) {
            outcomes
        } else {
            tools::refuse_found(calls, outcomes, tools::FULL)
        }
    }

    /// What the model is told with the results of its last step, once: that
    /// only a few are left. `told` if it was before.
    pub fn note(&self, steps: usize, told: bool) -> Option<String> {
        // One that ends anyway has results that say why.
        let left = self.limit.left(steps).filter(|_| !told && !self.last);
        left.map(notes::left)
    }
}
