//! Fork (A4): the words of a model for `$textualSuggest` (word-based suggestions), kept per chunk of lines.
//!
//! editorWebWorker.ts reads every word of the model on each request from its mirror of the text. Here a request
//! copied every line on the main thread and scanned them all again off it, on each typed key: 16 ms and 600 ms on a
//! 760k-line file. An edit now drops the words of the chunks it touches; a request takes the other chunks' words as
//! they are and copies only the dropped chunks' lines, which the background task splits into words and hands back.
//! The words come out in the order and with the limit of the worker's scan.

use std::ops::Range;
use std::sync::Arc;

use super::line_chunks::LineChunks;

/// The distinct words of a chunk that are not numbers, in the order they first appear.
pub type ChunkWords = Arc<[Box<str>]>;

/// The words of each chunk of the model's lines, keyed by the word pattern they were split with (`Arc::as_ptr`, 0 for
/// the default).
#[derive(Default)]
pub struct WordIndex(LineChunks<ChunkWords>);

/// A chunk as a request reads it: its words, or a copy of its lines to split.
pub enum WordPart {
    Words(ChunkWords),
    Lines { generation: u64, lines: Vec<String> },
}

impl WordIndex {
    /// Lines `start..=end` were replaced by `new_lines` lines: the chunks holding them lose their words.
    pub fn accept_edit(&mut self, start: usize, end: usize, new_lines: usize) {
        self.0.accept_edit(start, end, new_lines);
    }

    /// The chunks of `lines` for a request: the words kept, and a copy of the lines of the others.
    pub fn parts(&mut self, lines: &[String], pattern: usize) -> Vec<WordPart> {
        self.0
            .chunks(lines.len(), pattern as u64)
            .into_iter()
            .map(|view| match view.value {
                Ok(words) => WordPart::Words(words),
                Err(generation) => WordPart::Lines { generation, lines: lines[view.lines].to_vec() },
            })
            .collect()
    }

    /// Words a request split for the chunk of `generation`, kept unless the chunk changed since.
    pub fn store(&mut self, generation: u64, words: ChunkWords) {
        self.0.store(generation, words);
    }
}

impl super::OpenEditor {
    /// The chunks of the model's text for a word-based suggestion request (`WordIndex::parts`).
    pub fn word_parts(&self, pattern: usize) -> Vec<WordPart> {
        let model = self.model.borrow();
        model.word_index.borrow_mut().parts(&model.document.lines, pattern)
    }

    /// Keeps the words a request split for the model's chunk of `generation`.
    pub fn store_words(&self, generation: u64, words: ChunkWords) {
        self.model.borrow().word_index.borrow_mut().store(generation, words);
    }
}

/// The distinct words of `lines` that are not numbers, in the order they first appear (the worker's `words` with
/// its `isNaN(Number(word))` filter). `words_of` gives the byte ranges of a line's words.
pub fn chunk_words(words_of: impl Fn(&str) -> Vec<Range<usize>>, lines: &[String]) -> ChunkWords {
    let mut known = std::collections::HashSet::new();
    let mut words: Vec<Box<str>> = Vec::new();
    for line in lines {
        for Range { start, end } in words_of(line) {
            let word = &line[start..end];
            if !is_number(word) && known.insert(word) {
                words.push(word.into());
            }
        }
    }
    words.into()
}

/// `!isNaN(Number(word))`. Rust also parses `nan` and `inf`, which are words here, and no `0x`, `0o` or `0b`.
fn is_number(word: &str) -> bool {
    let radix = match word.get(..2) {
        Some("0x" | "0X") => 16,
        Some("0o" | "0O") => 8,
        Some("0b" | "0B") => 2,
        _ => return word.trim_start_matches(['+', '-']) == "Infinity" || (word.contains(|c: char| c.is_ascii_digit()) && word.parse::<f64>().is_ok()),
    };
    word.len() > 2 && word[2..].chars().all(|digit| digit.is_digit(radix))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(index: &mut WordIndex, lines: &[String]) -> Vec<String> {
        let pattern = &*crate::editor::in_place_replace::DEFAULT_WORD_REGEXP;
        let mut out = Vec::new();
        for part in index.parts(lines, 0) {
            let chunk = match part {
                WordPart::Words(words) => words,
                WordPart::Lines { generation, lines } => {
                    let words = chunk_words(|line| crate::editor::pattern_word_bytes(pattern, line), &lines);
                    index.store(generation, words.clone());
                    words
                }
            };
            out.extend(chunk.iter().map(|word| word.to_string()));
        }
        out
    }

    fn uncached(index: &mut WordIndex, lines: &[String]) -> usize {
        index.parts(lines, 0).iter().filter(|part| matches!(part, WordPart::Lines { .. })).count()
    }

    #[test]
    fn an_edit_drops_the_words_of_its_chunks_alone() {
        let mut lines: Vec<String> = (0..2000).map(|line| format!("word{line} 12")).collect();
        let mut index = WordIndex::default();
        assert_eq!(words(&mut index, &lines).len(), 2000, "numbers are left out");
        assert_eq!(uncached(&mut index, &lines), 0);

        // Typing on line 700 drops its chunk only.
        lines[700].push_str(" typed");
        index.accept_edit(700, 700, 1);
        assert_eq!(uncached(&mut index, &lines), 1);
        assert!(words(&mut index, &lines).contains(&"typed".to_string()));
        assert_eq!(uncached(&mut index, &lines), 0);

        // Enter splits a line; the chunks after it keep their words though their lines moved.
        lines.splice(10..=10, ["word10".to_string(), " 12 enter".to_string()]);
        index.accept_edit(10, 10, 2);
        assert_eq!(uncached(&mut index, &lines), 1);
        let all = words(&mut index, &lines);
        assert_eq!(all.iter().filter(|word| *word == "enter").count(), 1);
        assert_eq!(all, words(&mut WordIndex::default(), &lines), "as a scan of every line");

        // A deletion across chunks merges them.
        lines.splice(500..=1100, [String::new()]);
        index.accept_edit(500, 1100, 1);
        assert_eq!(uncached(&mut index, &lines), 1);
        assert_eq!(words(&mut index, &lines), words(&mut WordIndex::default(), &lines));
    }

    #[test]
    fn words_split_from_lines_an_edit_changed_since_are_not_kept() {
        let mut lines: Vec<String> = (0..100).map(|line| format!("old{line}")).collect();
        let mut index = WordIndex::default();
        let parts = index.parts(&lines, 0);
        let WordPart::Lines { generation, .. } = &parts[0] else { panic!("a new index has no words") };
        lines[5] = "new".into();
        index.accept_edit(5, 5, 1);
        index.store(*generation, Arc::from(vec!["old5".into()]));
        assert!(words(&mut index, &lines).contains(&"new".to_string()), "the stale words were dropped");
    }

    #[test]
    fn other_lines_or_another_pattern_build_the_index_again() {
        let lines: Vec<String> = (0..10).map(|line| format!("w{line}")).collect();
        let mut index = WordIndex::default();
        words(&mut index, &lines);
        assert_eq!(uncached(&mut index, &lines), 0);
        assert_eq!(index.parts(&lines, 1).len(), 1);
        assert_eq!(uncached(&mut index, &lines), 1, "another pattern");
        assert_eq!(uncached(&mut index, &lines[..5]), 1, "lines changed without an edit");
    }
}
