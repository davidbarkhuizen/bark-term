//! Toolboxes: named sets of tools. A model has the tools of those that are
//! open, and can open those that are on offer.

use serde_json::{Value, json};
use yoke_llm::{Call, Tool};

use super::{Failure, Outcome, external, time, tool, workspace_tools};

const OPEN: &str = "open_toolbox";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toolbox {
    Workspace,
    Time,
    ExternalLlm,
}

/// In the order in which a model sees them.
const ALL: [Toolbox; 3] = [Toolbox::Workspace, Toolbox::Time, Toolbox::ExternalLlm];

impl Toolbox {
    pub fn named(name: &str) -> Option<Self> {
        ALL.into_iter().find(|toolbox| toolbox.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Workspace => "workspace",
            Self::Time => "time",
            Self::ExternalLlm => "external-llm",
        }
    }

    /// The name, and the third party that gets something, if there is one.
    pub fn shown(self) -> String {
        match self {
            Self::ExternalLlm => format!("{}: {}", self.name(), external::PROVIDER),
            _ => self.name().to_owned(),
        }
    }

    /// What it is for, as the model sees it.
    fn purpose(self) -> &'static str {
        match self {
            Self::Workspace => {
                "List, read, search, change, create and replace files in the user's workspace"
            }
            Self::Time => "The current date and time, and sums with dates",
            Self::ExternalLlm => {
                "Ask another language model, online. It can search the web itself, and answers in \
                 its own words"
            }
        }
    }

    fn tools(self, edits: bool) -> Vec<Tool> {
        match self {
            Self::Workspace => workspace_tools(edits),
            Self::Time => time::tools(),
            Self::ExternalLlm => external::tools(),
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

impl State {
    pub const ALL: [Self; 3] = [Self::Off, Self::Offer, Self::Open];

    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Offer => "offer",
            Self::Open => "open",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|state| state.name() == name)
    }
}

/// The state of each toolbox.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Boxes([State; ALL.len()]);

impl Default for Boxes {
    /// Unless the user has said something else.
    fn default() -> Self {
        let mut boxes = Self::NONE;
        boxes.set(Toolbox::Workspace, State::Open);
        boxes.set(Toolbox::Time, State::Offer);
        boxes
    }
}

impl Boxes {
    pub const NONE: Self = Self([State::Off; ALL.len()]);

    pub fn state(&self, toolbox: Toolbox) -> State {
        self.0[toolbox as usize]
    }

    pub fn set(&mut self, toolbox: Toolbox, state: State) {
        self.0[toolbox as usize] = state;
    }

    /// Those that are off are on offer, but not the one for the workspace if
    /// none is open.
    pub fn offer_all(&mut self, workspace: bool) {
        for toolbox in ALL {
            if self.state(toolbox) == State::Off && (workspace || toolbox != Toolbox::Workspace) {
                self.set(toolbox, State::Offer);
            }
        }
    }

    /// Those that the model has opened in these calls are open.
    pub fn open_as_in<'a>(&mut self, calls: impl IntoIterator<Item = &'a (Call, Outcome)>) {
        let opened = calls
            .into_iter()
            .filter(|(call, o)| is_opening(call) && !o.failed);
        for (call, _) in opened {
            if let Some(toolbox) = named_in(call) {
                self.set(toolbox, State::Open);
            }
        }
    }

    pub fn open(&self) -> impl Iterator<Item = Toolbox> {
        ALL.into_iter()
            .filter(|toolbox| self.state(*toolbox) == State::Open)
    }

    /// For the file of a dialog.
    pub fn to_json(self) -> Value {
        let states =
            ALL.map(|toolbox| (toolbox.name().to_owned(), self.state(toolbox).name().into()));
        Value::Object(states.into_iter().collect())
    }

    /// What is not in the file is off. That can be a toolbox from a later yoke.
    pub fn from_json(value: &Value) -> Self {
        let mut boxes = Self::NONE;
        for toolbox in ALL {
            let state = value[toolbox.name()].as_str().and_then(State::parse);
            boxes.set(toolbox, state.unwrap_or_default());
        }
        boxes
    }
}

/// The toolbox that a call wants to open.
fn named_in(call: &Call) -> Option<Toolbox> {
    let arguments: Value = serde_json::from_str(&call.arguments).ok()?;
    Toolbox::named(arguments["name"].as_str()?)
}

/// What a model may use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Allowed {
    pub boxes: Boxes,
    /// The model may propose changes, if the box for the workspace is open.
    pub edits: bool,
}

impl Default for Allowed {
    /// Nothing.
    fn default() -> Self {
        Self {
            boxes: Boxes::NONE,
            edits: false,
        }
    }
}

impl Allowed {
    /// The files of the workspace, and nothing else.
    pub fn workspace(edits: bool) -> Self {
        let mut allowed = Self {
            edits,
            boxes: Boxes::NONE,
        };
        allowed.set(Toolbox::Workspace, State::Open);
        allowed
    }

    pub fn state(&self, toolbox: Toolbox) -> State {
        self.boxes.state(toolbox)
    }

    pub fn set(&mut self, toolbox: Toolbox, state: State) {
        self.boxes.set(toolbox, state);
    }

    /// Whether there is anything that a model could use.
    pub fn any(&self) -> bool {
        self.boxes != Boxes::NONE
    }

    /// Whether the model has heard of toolboxes. If it has opened the last one,
    /// it may still ask for one again.
    pub(super) fn has_boxes(&self) -> bool {
        *self != Self::workspace(self.edits)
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
