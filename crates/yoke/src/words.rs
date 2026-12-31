//! Words about parts of a dialog, which are the same on screen and in an export.

use yoke_llm::Call;
use yoke_tui::printable;

use crate::approval::By;
use crate::dialogs::{Attachment, Exchange};
use crate::tools::{self, Outcome};

/// The most characters of a note in its row.
const NOTE: usize = 50;

/// After how many steps a question had to end, if it did for that reason. The
/// limit may have been another one then, so the steps themselves have to tell.
pub fn stopped_after(exchange: &Exchange) -> Option<usize> {
    let (last, before) = exchange.steps.split_last()?;
    let refused = |(_, outcome): &(Call, Outcome)| {
        outcome.failed && outcome.result.strip_prefix("error: ") == Some(tools::NO_MORE)
    };
    (!last.calls.is_empty() && last.calls.iter().all(refused)).then_some(before.len())
}

/// The row for a note from yoke to the model.
pub fn told(note: &str) -> String {
    let words = note.trim_start_matches("[yoke: ").trim_end_matches(']');
    format!("yoke told the model: {}", first_words(words, NOTE))
}

/// A call and what came of it, safe to show.
pub fn row(call: &Call, outcome: &Outcome) -> String {
    let mut label = printable(&outcome.label);
    match (outcome.by, &outcome.verdict) {
        (Some(By::Yolo), _) => label += " [yolo]",
        (Some(By::Classifier), Some(verdict)) => {
            label += &format!(" [{}]", printable(&verdict.from));
        }
        _ => {}
    }
    if outcome.asks.is_some() {
        return label;
    }
    if !outcome.failed && tools::is_edit(call) {
        return label;
    }
    if !outcome.failed {
        return format!("{label} ({})", size(outcome.result.len() as u64));
    }
    let error = outcome.result.trim_start_matches("error: ");
    let why = outcome.why.as_deref().unwrap_or(error);
    format!("{label}: {}", printable(why))
}

pub fn label(attachment: &Attachment) -> String {
    let size = size(attachment.text.len() as u64);
    format!("{} ({size})", printable(&attachment.name))
}

pub fn size(bytes: u64) -> String {
    match bytes {
        0..1_000_000 => format!("{} KB", bytes.div_ceil(1_000)),
        _ => format!("{:.1} MB", bytes as f64 / 1e6),
    }
}

pub fn count(number: usize, one: &str, many: &str) -> String {
    format!("{number} {}", if number == 1 { one } else { many })
}

/// A number of tokens, in few characters.
pub fn tokens(count: u64) -> String {
    match count {
        0..1_000 => count.to_string(),
        1_000..1_000_000 => format!("{}k", count / 1_000),
        _ => format!("{}M", count / 1_000_000),
    }
}

/// The first words of a message, safe to show.
pub fn first_words(text: &str, most: usize) -> String {
    let mut words = String::new();
    for word in text.split_whitespace() {
        let word = printable(word);
        let gap = usize::from(!words.is_empty());
        if words.chars().count() + gap + word.chars().count() > most {
            if words.is_empty() {
                words.extend(word.chars().take(most));
            }
            return words + "…";
        }
        if gap > 0 {
            words.push(' ');
        }
        words += &word;
    }
    words
}

/// What all the requests for a reply have read and written.
pub fn total(exchange: &Exchange) -> String {
    let all = exchange.steps.iter().map(|step| step.usage);
    let all = all.chain(exchange.usage);
    let (read, written) = all.fold((0, 0), |(r, w), u| (r + u.read, w + u.written));
    let (read, written) = (tokens(read), tokens(written));
    let requests = match exchange.steps.len() + 1 {
        1 => "1 request".into(),
        count => format!("{count} requests"),
    };
    format!("{requests}, {read} tokens read, {written} written")
}

pub fn thought(text: &str) -> String {
    format!("thinking: {} characters", text.chars().count())
}
