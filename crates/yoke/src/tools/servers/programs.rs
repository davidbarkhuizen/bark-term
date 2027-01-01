//! Programs that a model has written, which a tool server runs for it. None
//! runs before the user has agreed to that in the dialog, unless nobody is
//! asked there.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::{Place, Servers};

pub const REFUSED: &str = "the user refused";
pub(super) const STOPPED: &str = "the user stopped this";
pub(super) const NOT_ASKED: &str = "the user has not agreed to programs there yet. Call this again \
                                    to have them asked";

/// Where programs run.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Where {
    server: String,
    /// The name of the machine, if the server says that it is on another one.
    machine: Option<String>,
}

/// For the user.
pub fn shown(places: &BTreeSet<Where>) -> String {
    let one = |place: &Where| match &place.machine {
        Some(machine) => format!("on {machine}"),
        None => format!("with {}", place.server),
    };
    let mut all: Vec<_> = places.iter().map(one).collect();
    all.sort();
    all.dedup();
    all.join(" and ")
}

/// Where the programs of one step may run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum May {
    /// Nowhere.
    #[default]
    Refused,
    Only(BTreeSet<Where>),
    /// Nobody is asked.
    Anywhere,
}

/// The same, until the user takes it back.
#[derive(Clone, Debug, Default)]
pub struct Programs {
    pub may: May,
    stopped: Arc<AtomicBool>,
}

impl Programs {
    /// Without a question, and nobody takes it back.
    pub fn anywhere() -> Self {
        Self {
            may: May::Anywhere,
            ..Self::default()
        }
    }

    pub(super) fn is_refused(&self) -> bool {
        self.may == May::Refused
    }

    pub(super) fn are_stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }

    pub(super) fn may_run(&self, server: &str, place: &Place) -> bool {
        !self.are_stopped()
            && match &self.may {
                May::Refused => false,
                May::Only(places) => places.contains(&Where::of(server, place)),
                May::Anywhere => true,
            }
    }
}

/// What the user has agreed to in a dialog. It is not kept in its file.
#[derive(Debug, Default)]
pub struct Agreed {
    pub places: BTreeSet<Where>,
    /// Of the steps since it was last taken back.
    stopped: Arc<AtomicBool>,
}

impl Agreed {
    /// For a step.
    pub fn programs(&self, may: May) -> Programs {
        Programs {
            may,
            stopped: Arc::clone(&self.stopped),
        }
    }

    /// Also stops what runs.
    pub fn take_back(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
        *self = Self::default();
    }
}

impl Where {
    fn of(server: &str, place: &Place) -> Self {
        Self {
            server: server.to_owned(),
            machine: place.machine.clone(),
        }
    }
}

impl Servers {
    /// Where these servers are now. Those that are away are left out.
    pub fn places(&self, names: &BTreeSet<String>) -> BTreeSet<Where> {
        let places = names.iter().filter_map(|name| {
            let place = self.place(name).ok()?;
            Some(Where::of(name, &place))
        });
        places.collect()
    }
}
