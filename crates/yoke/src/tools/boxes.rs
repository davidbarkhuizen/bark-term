//! Toolboxes: named sets of tools. A model has the tools of those that are
//! open, and can open those that are on offer.

use serde_json::json;
use yoke_llm::{Call, Tool};

use super::{Failure, project_tools, time, tool};

const OPEN: &str = "open_toolbox";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toolbox {
    Project,
    Time,
}

/// In the order in which a model sees them.
const ALL: [Toolbox; 2] = [Toolbox::Project, Toolbox::Time];

impl Toolbox {
    pub fn named(name: &str) -> Option<Self> {
        ALL.into_iter().find(|toolbox| toolbox.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Time => "time",
        }
    }

    /// What it is for, as the model sees it.
    fn purpose(self) -> &'static str {
        match self {
            Self::Project => "List, read, search and change the files of the user's project",
            Self::Time => "The current date and time, and sums with dates",
        }
    }

    fn tools(self, edits: bool) -> Vec<Tool> {
        match self {
            Self::Project => project_tools(edits),
            Self::Time => time::tools(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// The model does not know of it.
    #[default]
    Off,
    /// The model can open it.
    Offer,
    Open,
}

/// What a model may use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Allowed {
    boxes: [State; ALL.len()],
    /// The model may propose changes, if the box for the project is open.
    pub edits: bool,
}

impl Allowed {
    /// The files of the project, and nothing else.
    pub fn project(edits: bool) -> Self {
        let mut allowed = Self {
            edits,
            ..Self::default()
        };
        allowed.set(Toolbox::Project, State::Open);
        allowed
    }

    pub fn state(&self, toolbox: Toolbox) -> State {
        self.boxes[toolbox as usize]
    }

    pub fn set(&mut self, toolbox: Toolbox, state: State) {
        self.boxes[toolbox as usize] = state;
    }

    /// Whether there is anything that a model could use.
    pub fn any(&self) -> bool {
        self.boxes.iter().any(|state| *state != State::Off)
    }

    /// Whether the model has heard of toolboxes. If it has opened the last one,
    /// it may still ask for one again.
    pub(super) fn has_boxes(&self) -> bool {
        *self != Self::project(self.edits)
    }

    fn with(&self, state: State) -> impl Iterator<Item = Toolbox> {
        ALL.into_iter()
            .filter(move |toolbox| self.state(*toolbox) == state)
    }

    /// The tools as the model sees them. The same as long as nothing changes,
    /// for the server's cache.
    pub fn tools(&self) -> Vec<Tool> {
        let open = self.with(State::Open);
        let mut tools: Vec<_> = open.flat_map(|t| t.tools(self.edits)).collect();
        let offered: Vec<_> = self.with(State::Offer).collect();
        if !offered.is_empty() {
            tools.push(opener(&offered));
        }
        tools
    }

    /// Why the model cannot use a tool that is not in its list.
    pub(super) fn missing(&self, name: &str) -> String {
        let has = |toolbox: &Toolbox| toolbox.tools(self.edits).iter().any(|t| t.name == name);
        if let Some(toolbox) = self.with(State::Offer).find(has) {
            return format!("open the toolbox {} first", toolbox.name());
        }
        let names: Vec<_> = self.tools().iter().map(|tool| tool.name).collect();
        format!("no tool named {name}; available: {}", names.join(", "))
    }

    /// Opens a box for the model, and says what is in it.
    pub(super) fn open(&mut self, name: &str) -> Result<String, Failure> {
        let known = Toolbox::named(name).filter(|toolbox| self.state(*toolbox) != State::Off);
        let Some(toolbox) = known else {
            let offered: Vec<_> = self.with(State::Offer).map(Toolbox::name).collect();
            let offered = offered.join(", ");
            return Err(format!("no toolbox named {name}; on offer: {offered}").into());
        };
        let tools: Vec<_> = toolbox.tools(self.edits).iter().map(|t| t.name).collect();
        let tools = tools.join(", ");
        if self.state(toolbox) == State::Open {
            return Ok(format!("{name} is open already. Its tools: {tools}"));
        }
        self.set(toolbox, State::Open);
        Ok(format!("Opened {name}. New tools: {tools}"))
    }
}

/// Every tool that there is, whatever a model may use.
pub(super) fn every() -> Vec<Tool> {
    let tools = ALL.into_iter().flat_map(|toolbox| toolbox.tools(true));
    tools.chain([opener(&ALL)]).collect()
}

pub fn is_opening(call: &Call) -> bool {
    call.name == OPEN
}

fn opener(offered: &[Toolbox]) -> Tool {
    let mut description = "Open a set of further tools. Look here first when the task needs \
                           something that your tools cannot do. Open what you need as early as \
                           you can. Toolboxes:"
        .to_owned();
    for toolbox in offered {
        description += &format!("\n- {}: {}", toolbox.name(), toolbox.purpose());
    }
    let names: Vec<_> = offered.iter().map(|toolbox| toolbox.name()).collect();
    let name = json!({ "type": "string", "enum": names });
    tool(OPEN, &description, json!({ "name": name }), &["name"])
}
