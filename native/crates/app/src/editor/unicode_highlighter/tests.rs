use super::*;

fn options() -> UnicodeHighlighterOptions {
    UnicodeHighlighterOptions { ambiguous_characters: true, invisible_characters: true, ..Default::default() }
}

fn ranges(result: &UnicodeHighlights) -> Vec<String> {
    result.ranges.iter().map(|(start, end)| format!("[{},{} -> {},{}]", start.line + 1, start.column + 1, end.line + 1, end.column + 1)).collect()
}

// unicodeTextModelHighlighter.test.ts
#[test]
fn compute_unicode_highlights_168068() {
    let lines = ["", "\tFor\u{a0}å\u{a0}gi\u{a0}et\u{a0}eksempel", ""].map(String::from);
    let result = compute_unicode_highlights(&lines, 0, &options());
    assert_eq!(ranges(&result), ["[2,5 -> 2,6]", "[2,7 -> 2,8]", "[2,10 -> 2,11]", "[2,13 -> 2,14]"]);
    assert_eq!((result.ambiguous_character_count, result.invisible_character_count, result.non_basic_ascii_character_count, result.has_more), (0, 4, 0, false));
}

#[test]
fn ambiguous_characters_depend_on_the_word_and_the_locales() {
    // Cyrillic а in an ASCII word looks like a.
    let result = compute_unicode_highlights(&["let vаlue = 1;".into()], 0, &options());
    assert_eq!((ranges(&result), result.ambiguous_character_count), (vec!["[1,6 -> 1,7]".to_string()], 1));
    // A word of Cyrillic letters only is not mixed with ASCII.
    assert!(compute_unicode_highlights(&["привет мир".into()], 0, &options()).ranges.is_empty());
    // Russian makes the Cyrillic look-alikes common.
    let russian = UnicodeHighlighterOptions { allowed_locales: vec!["ru".into()], ..options() };
    assert!(compute_unicode_highlights(&["let vаlue = 1;".into()], 0, &russian).ranges.is_empty());
    let allowed = UnicodeHighlighterOptions { allowed_code_points: vec!['а'], ..options() };
    assert!(compute_unicode_highlights(&["let vаlue = 1;".into()], 0, &allowed).ranges.is_empty());
}

#[test]
fn ascii_controls_still_reach_the_unicode_highlighter() {
    let all = UnicodeHighlighterOptions { non_basic_ascii: true, ..options() };
    let result = compute_unicode_highlights(&["\t ordinary text".into(), "x\x00\x7f".into()], 5, &all);
    assert_eq!(ranges(&result), ["[7,2 -> 7,3]", "[7,3 -> 7,4]"]);
}

#[test]
fn non_basic_ascii_marks_every_other_character_and_stops_at_the_cap() {
    let all = UnicodeHighlighterOptions { non_basic_ascii: true, ..options() };
    let result = compute_unicode_highlights(&["é\tx\u{200b}".into()], 0, &all);
    assert_eq!((ranges(&result), result.non_basic_ascii_character_count), (vec!["[1,1 -> 1,2]".to_string(), "[1,4 -> 1,5]".to_string()], 2));
    let result = compute_unicode_highlights(&["\u{200b}".repeat(1001)], 0, &options());
    assert_eq!((result.ranges.len(), result.invisible_character_count, result.has_more), (1000, 1001, true));
}

// unicodeTextModelHighlighter.test.ts "matches whole code points when highlighting non-basic ASCII (#269591)" (1.150.0).
// The port's columns are chars, so a column is a whole code point; upstream's sixth line, lone surrogates, cannot be
// a Rust string.
#[test]
fn matches_whole_code_points_when_highlighting_non_basic_ascii() {
    let allowed = UnicodeHighlighterOptions { non_basic_ascii: true, include_comments: true, include_strings: true, allowed_code_points: vec!['\u{1D448}', '\u{1D703}', '\u{2018}', '\u{B0}'], ..options() };
    let lines = ["𝑈", "𝑈a", "𝑈𝜃", "‘°", "𝑈😀😀"].map(String::from);
    let result = compute_unicode_highlights(&lines, 0, &allowed);
    assert_eq!((ranges(&result), result.non_basic_ascii_character_count, result.ambiguous_character_count, result.invisible_character_count), (vec!["[5,2 -> 5,3]".to_string(), "[5,3 -> 5,4]".to_string()], 2, 0, 0));
}

// unicodeTextModelHighlighter.test.ts "matches supplementary ambiguous characters once in the candidate scan" (1.150.0).
#[test]
fn matches_supplementary_ambiguous_characters_once() {
    let allowed = UnicodeHighlighterOptions { invisible_characters: false, include_comments: true, include_strings: true, allowed_code_points: vec!['\u{1D448}'], ..options() };
    let result = compute_unicode_highlights(&["a𝑈𝐀b".into()], 0, &allowed);
    assert_eq!((ranges(&result), result.ambiguous_character_count), (vec!["[1,3 -> 1,4]".to_string()], 1));
}

/// Fork (A3): highlights kept per chunk across random edits match the ones of the whole text, the cap included.
#[test]
fn highlights_kept_per_chunk_match_the_ones_of_the_whole_text() {
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below as u64) as usize
    };
    let shapes = ["plain text", "a\u{0430}b", "x\u{200B}y", "caf\u{e9}", "\u{3053}\u{3093}", "", "\u{2018}q\u{2019}", "tab\there"];
    for options in [options(), UnicodeHighlighterOptions { non_basic_ascii: true, ..options() }] {
        let mut lines: Vec<String> = (0..1800).map(|_| shapes[next(shapes.len())].repeat(1 + next(3))).collect();
        let mut chunks: crate::editor::line_chunks::LineChunks<ChunkMarks> = Default::default();
        let highlighter = CodePointHighlighter::new(&options);
        for _ in 0..60 {
            let start = next(lines.len());
            let end = (start + next(3)).min(lines.len() - 1);
            let new_lines = 1 + next(3);
            lines.splice(start..=end, (0..new_lines).map(|_| shapes[next(shapes.len())].to_string()));
            chunks.accept_edit(start, end, new_lines);
            let kept = chunks.fill(lines.len(), 1, |range| chunk_marks(&lines[range], &highlighter));
            assert_eq!(merge_chunk_marks(&kept), compute_unicode_highlights(&lines, 0, &options), "after replacing {start}..={end} by {new_lines} lines");
        }
    }
}

/// Fork (A3): the model's highlights follow typing as a computation of the whole text does.
#[test]
fn the_models_highlights_follow_its_edits() {
    let mut editor = crate::editor::edit::tests::editor(&"a\u{0430}b\nplain\n".repeat(700), "\n");
    let options = options();
    assert_eq!(editor.unicode_highlights(&options), compute_unicode_highlights(&editor.document().lines, 0, &options));
    editor.move_to(Position::new(900, 0), false);
    editor.type_text("\u{0435}x\n\u{200B}").expect("typed");
    let highlights = editor.unicode_highlights(&options);
    assert_eq!(highlights, compute_unicode_highlights(&editor.document().lines, 0, &options));
    assert!(highlights.ranges.contains(&(Position::new(901, 0), Position::new(901, 1))));
}

/// rscode#1421: highlighting a minified single-line file looked up a word per candidate over the whole line. It now stops
/// at the cap without any word lookup under `nonBasicASCII`, and finds the ambiguous characters of a long line.
#[test]
fn a_very_long_line_is_highlighted_without_indexing_it_per_candidate() {
    let lines = ["abc123中文".repeat(100_000)];
    let result = compute_unicode_highlights(&lines, 0, &UnicodeHighlighterOptions { non_basic_ascii: true, ..options() });
    assert_eq!(result.ranges.len(), MAX_RESULT_LENGTH);
    assert!(result.has_more);
    let ambiguous = format!("{}а", "abc".repeat(200_000));
    let result = compute_unicode_highlights(&[ambiguous], 0, &options());
    assert_eq!(result.ranges, vec![(Position::new(0, 600_000), Position::new(0, 600_001))]);
}
