use super::*;

#[test]
fn everything_in_a_clean_text_can_be_seen() {
    for (text, expected) in [
        ("  Why\r\n\n is\tit \u{2028}so? ", "Why is it so?"),
        // These hide behind the letter before them.
        ("a\u{e0041}\u{e007f}b\u{fe01}c\u{200d}d\u{e0101}?", "abcd?"),
        ("a\u{202e}b\u{2066}c\u{0}d\u{1b}[2Je\u{ad}", "abcd[2Je"),
        (
            "a\u{3164}\u{2060}\u{feff}\u{e000}\u{10fffe}b\u{2800}c",
            "ab c",
        ),
        ("Où est le café à 東京? 🙂", "Où est le café à 東京? 🙂"),
        (" \u{200b}\n", ""),
    ] {
        assert_eq!(clean(text), expected);
    }
    let answer = "**So**\r\n\n\tit\u{1b}[2J is.\u{2060}";
    assert_eq!(readable(answer), "**So**\n\n\tit[2J is.");
}

#[test]
fn what_could_be_a_key_is_found() {
    let key = "k".repeat(31);
    let question = format!("is {key} or {} a key?", &key[1..]);
    assert_eq!(long_words(&question), [&*key]);
    // Of an address, only the part that could be one.
    let article = "https://example.com/2026/a-long-title-of-an-article_with-many-words?id=20261231";
    assert_eq!(long_words(article), [""; 0]);
    let address = format!("{article}&key={key}&more=x");
    assert_eq!(long_words(&address), [&*key]);
    let encoded = "c2VjcmV0IHRleHQgb2YgdGhlIHVzZXIgaW4gYW4";
    assert_eq!(
        long_words(&format!("https://a.example/{encoded}/b")),
        [encoded]
    );
}
