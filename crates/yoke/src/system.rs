//! The system prompt: what a model is told before a dialog begins.
//!
//! It is short on purpose. In trials, a longer one that also said how to work
//! made no difference but in time. What concerns a tool is in the description
//! of that tool.

use crate::tools::{now, time_zone};

/// For a dialog that begins now. It stays the same for the whole dialog, as a
/// server would otherwise have to read all of it again.
///
/// If the model has a clock, it is not told the time: a small one then takes
/// that for the present, and does not look at the clock.
pub fn prompt(instructions: &str, clock: bool) -> String {
    let mut prompt =
        String::from("You are working with a user in yoke, an LLM-integrated work environment.");
    if !clock {
        prompt += &format!(" This dialog began at {}.", now());
    }
    if let Some(zone) = time_zone() {
        prompt += &format!(" The user's time zone is {zone}.");
    }
    if !instructions.is_empty() {
        prompt += &format!("\n\nInstructions of the user:\n{instructions}");
    }
    prompt
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prompt_says_where_and_when() {
        let own = prompt("Be brief.", true);
        assert!(own.ends_with(".\n\nInstructions of the user:\nBe brief."));
        let place = "You are working with a user in yoke, an LLM-integrated work environment.";
        let without = prompt("", false);
        let rest = without.strip_prefix(place).unwrap();
        let (when, zone) = rest.split_once('.').unwrap();
        let when = when.strip_prefix(" This dialog began at ").unwrap();
        assert!(when.len() == 17 && when.ends_with('Z'), "{when}");
        assert!(zone.is_empty() || zone.starts_with(" The user's time zone is "));
        // With a clock, only what does not change.
        assert_eq!(prompt("", true), format!("{place}{zone}"));
    }
}
