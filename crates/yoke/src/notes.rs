//! What yoke tells a model by itself. It is always shown to the user, and what
//! was sent once stays the same.

use crate::dialogs::{End, Exchange};
use crate::words::{count, stopped_after};

/// For the user who only wants the model to go on.
pub const GO_ON: &str = "Go on.";

const KEPT: &str = "The tool calls above and their results are yours, and still count: do not repeat them without a reason.";

/// For the message after a question that was interrupted.
pub fn interrupted(steps: usize, by_user: bool) -> String {
    let why = if by_user {
        "as the user stopped you"
    } else {
        "by an error that had nothing to do with your work"
    };
    let steps = count(steps, "step", "steps");
    format!(
        "[yoke: you were interrupted after {steps}, {why}. {KEPT} What you wrote after them is not here. The user now writes:]"
    )
}

/// For the message after a question that reached the limit.
pub fn limited(steps: usize) -> String {
    let steps = count(steps, "step", "steps");
    format!(
        "[yoke: the limit for one question stopped you after {steps}. You can use tools again now. {KEPT} The user now writes:]"
    )
}

/// What the next question begins with, if something has to be said about this
/// one.
pub fn after(exchange: &Exchange) -> Option<String> {
    if let Some(steps) = stopped_after(exchange) {
        return Some(limited(steps));
    }
    let by_user = matches!(exchange.end, Some(End::Stopped));
    let steps = exchange.completed();
    exchange.is_held().then(|| interrupted(steps, by_user))
}

/// A message with a note before it.
pub fn before(note: Option<&str>, text: String) -> String {
    match note {
        Some(note) => format!("{note}\n\n{text}"),
        None => text,
    }
}
