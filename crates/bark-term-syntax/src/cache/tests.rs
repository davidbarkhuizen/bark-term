use super::*;
use crate::Kind;
use bark_term_core::{Buffer, Motion, Selection};

fn all(cache: &mut Cache, rope: &Rope) -> Spans {
    let last = rope.len_lines() - 1;
    while !cache.advance(rope, last, 100) {}
    cache.highlight(rope, 0..rope.len_bytes()).spans
}

#[test]
fn edits_give_the_same_result_as_starting_again() {
    let pieces = [
        "/*",
        "*/",
        "\n",
        "\"",
        "`",
        "${",
        "}",
        "// x\n",
        "let a = 1;\n",
        "'",
        "x\ny\nz\n",
    ];
    for seed in 1..40u64 {
        let mut random = seed;
        let mut next = |n: usize| {
            random = random.wrapping_mul(6364136223846793005).wrapping_add(1);
            (random >> 33) as usize % n
        };
        let text = "const a = `b ${c}`; /* d */\n".repeat(400);
        let mut buffer = Buffer::new(Rope::from_str(&text));
        let mut cache = Cache::new(Language::JavaScript);
        for _ in 0..60 {
            let len = buffer.rope().len_chars() + 1;
            match next(5) {
                0 => {
                    let anchor = next(len);
                    let head = (anchor + next(4_000)).min(len);
                    buffer.set_selections(vec![Selection { anchor, head }]);
                    buffer.delete(Motion::Left);
                }
                1 => drop(buffer.undo()),
                _ => {
                    let cursors = (0..=next(3)).map(|_| Selection::at(next(len)));
                    let cursors = cursors.collect();
                    buffer.set_selections(cursors);
                    buffer.insert(pieces[next(pieces.len())]);
                }
            }
            cache.edit(&buffer.take_edits());
            let rope = buffer.rope();
            // Look at a random place, and do not always finish.
            let line = next(rope.len_lines());
            if cache.advance(rope, line, 1 + next(500)) {
                let range = rope.line_to_byte(line)..rope.line_to_byte(line + 1);
                let mut fresh = Cache::new(Language::JavaScript);
                while !fresh.advance(rope, line, 100) {}
                assert_eq!(
                    cache.highlight(rope, range.clone()).spans,
                    fresh.highlight(rope, range).spans,
                    "seed {seed}"
                );
            }
        }
        let rope = buffer.rope();
        let fresh = all(&mut Cache::new(Language::JavaScript), rope);
        assert_eq!(all(&mut cache, rope), fresh, "seed {seed}");
    }
}

#[test]
fn a_second_edit_does_not_trust_states_from_before_the_first() {
    let mut buffer = Buffer::new(Rope::from_str(&"let a = 1;\n".repeat(5_000)));
    let mut cache = Cache::new(Language::Rust);
    all(&mut cache, buffer.rope());
    // Each time, look only at some later line.
    for (line, text, seen) in [(1_000, "/*", 2_000), (10, "x", 4_000)] {
        let at = buffer.rope().line_to_char(line);
        buffer.set_selections(vec![Selection::at(at)]);
        buffer.insert(text);
        cache.edit(&buffer.take_edits());
        while !cache.advance(buffer.rope(), seen, 100) {}
    }
    let rope = buffer.rope();
    let range = rope.line_to_byte(4_000)..rope.line_to_byte(4_001);
    // The comment is still open here.
    let comment = vec![(range.start..range.end - 1, Kind::Comment)];
    assert_eq!(cache.highlight(rope, range).spans, comment);
}

#[test]
fn a_small_edit_rescans_only_nearby_lines() {
    let mut buffer = Buffer::new(Rope::from_str(&"let a = 1;\n".repeat(100_000)));
    let mut cache = Cache::new(Language::Rust);
    all(&mut cache, buffer.rope());
    buffer.insert("x");
    cache.edit(&buffer.take_edits());
    assert!(cache.advance(buffer.rope(), 99_999, 2 * GAP));
}

#[test]
fn very_long_lines_are_skipped() {
    let text = format!("{}\nlet a = 1;\n", "\"x".repeat(LONG_LINE));
    let rope = Rope::from_str(&text);
    let mut cache = Cache::new(Language::Rust);
    assert_eq!(all(&mut cache, &rope).len(), 2);
    assert!(cache.highlight(&rope, 0..10).long_line);
}
