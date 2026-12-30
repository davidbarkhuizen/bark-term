//! The system prompt: what a model is told before a dialog begins.
//!
//! It is one line on purpose. In trials, more did not help. What concerns a
//! tool is in the description of that tool.

const PLACE: &str = "You are working with a user in yoke, an LLM-integrated work environment.";

pub fn prompt(instructions: &str) -> String {
    if instructions.is_empty() {
        return PLACE.into();
    }
    format!("{PLACE}\n\nInstructions of the user:\n{instructions}")
}
