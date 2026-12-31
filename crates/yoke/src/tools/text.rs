//! What is done to text before the user agrees to send it, and to what comes
//! back from a stranger.

/// Text without a space that is longer than this looks like a key.
const WORD: usize = 30;

/// One paragraph in which everything can be seen. What cannot be seen could
/// carry something out that the user has not agreed to.
pub(super) fn clean(text: &str) -> String {
    let text: String = text.replace('\u{2800}', " ");
    let seen = text.chars().filter(|c| c.is_whitespace() || !is_hidden(*c));
    let seen: String = seen.collect();
    seen.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Characters that control, format or mark others, or that show nothing or
/// nothing known.
pub(super) fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{ad}' | '\u{34f}' | '\u{600}'..='\u{605}' | '\u{61c}' | '\u{6dd}' | '\u{70f}'
            | '\u{890}'..='\u{891}' | '\u{8e2}' | '\u{115f}'..='\u{1160}'
            | '\u{17b4}'..='\u{17b5}' | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{3164}'
            | '\u{e000}'..='\u{f8ff}' | '\u{fdd0}'..='\u{fdef}' | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}' | '\u{110bd}' | '\u{110cd}'
            | '\u{13430}'..='\u{1343f}' | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{10ffff}')
        // The last two of each plane are no characters.
        || c as u32 & 0xfffe == 0xfffe
}

/// What the user should look at twice: keys and encoded text look like this.
/// The parts of an address are looked at one by one, and those that are only
/// words, as in the address of an article, are left out.
pub fn long_words(question: &str) -> Vec<&str> {
    let long = |word: &&str| word.chars().count() > WORD;
    let words = question.split(' ').filter(long);
    let parts = words.flat_map(|word| {
        let address = word.contains("://");
        let parts = word.split(move |c| address && matches!(c, '/' | '?' | '&' | '='));
        parts.filter(move |part| long(part) && !(address && is_words(part)))
    });
    parts.collect()
}

fn is_words(part: &str) -> bool {
    let mut words = part.split(|c: char| c.is_ascii_punctuation());
    words.all(|word| {
        let length = word.chars().count();
        length <= 8 && word.chars().all(|c| c.is_ascii_digit())
            || length <= 20 && word.chars().all(char::is_alphabetic)
    })
}

/// What is left of a stranger's text without what cannot be seen.
pub(super) fn readable(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    let seen = |c: &char| matches!(c, '\n' | '\t') || !is_hidden(*c);
    text.chars().filter(seen).collect()
}

#[cfg(test)]
mod tests;
