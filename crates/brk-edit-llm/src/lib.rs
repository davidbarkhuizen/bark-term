//! Dialogs with language models, on Ollama or DeepSeek.
//!
//! This crate knows nothing about files, terminals or drawing.

mod ask;
mod server;
mod wire;

pub use ask::{Stop, ask};
pub use server::{Details, Key, Kind, Model, Server, details, models};

/// One question, with the dialog before it.
pub struct Request {
    pub server: Server,
    pub model: String,
    /// `on`, `off`, or a level that the model has. None for its default.
    pub think: Option<String>,
    /// The size of the context in tokens, for Ollama. None for the model's own.
    pub context: Option<u32>,
    pub messages: Vec<Message>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub from: From,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum From {
    User,
    Model,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Nothing of the reply has arrived yet.
    Waiting(Phase),
    Thinking(String),
    Text(String),
    /// The last event is this, `Stopped` or `Failed`.
    Done(Usage, Ending),
    Stopped,
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Sent,
    LoadingModel,
    ReadingMessages,
}

/// Counted in tokens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub read: u64,
    pub written: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    Whole,
    /// It reached a limit on its length.
    CutOff,
}

#[cfg(test)]
mod tests;
