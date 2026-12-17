//! Fork (A4): the words of a model for `$textualSuggest` (word-based suggestions), kept per chunk of lines.
//!
//! editorWebWorker.ts reads every word of the model on each request from its mirror of the text. Here a request
//! copied every line on the main thread and scanned them all again off it, on each typed key: 16 ms and 600 ms on a
//! 760k-line file. An edit now drops the words of the chunks it touches; a request takes the other chunks' words as
//! they are and copies only the dropped chunks' lines, which the background task splits into words and hands back.
//! The words come out in the order and with the limit of the worker's scan.

use std::ops::Range;
use std::sync::Arc;

/// Lines per chunk when the index is built; an edit across chunks merges them.
const CHUNK_LINES: usize = 512;

/// The distinct words of a chunk that are not numbers, in the order they first appear.
pub type ChunkWords = Arc<[Box<str>]>;

#[derive(Default)]
pub struct WordIndex {
    /// The chunks in line order, covering every line; empty until the first request.
    chunks: Vec<Chunk>,
    /// The word pattern the words were split with (`Arc::as_ptr`, 0 for the default).
    pattern: usize,
    next_generation: u64,
}

struct Chunk {
    lines: usize,
    words: Option<ChunkWords>,
    /// Changes whenever the chunk does, so words computed from an older copy of its lines are not stored.
    generation: u64,
}

/// A chunk as a request reads it: its words, or a copy of its lines to split.
pub enum WordPart {
    Words(ChunkWords),
    Lines { generation: u64, lines: Vec<String> },
}

impl WordIndex {
    fn chunk(&mut self, lines: usize) -> Chunk {
        self.next_generation += 1;
        Chunk { lines, words: None, generation: self.next_generation }
    }

    fn rebuild(&mut self, line_count: usize, pattern: usize) {
        self.pattern = pattern;
        self.chunks.clear();
        let mut left = line_count;
        while left > 0 {
            let lines = left.min(CHUNK_LINES);
            let chunk = self.chunk(lines);
            self.chunks.push(chunk);
            left -= lines;
        }
    }

    /// Lines `start..=end` were replaced by `new_lines` lines: the chunks holding them become one chunk without words.
    pub fn accept_edit(&mut self, start: usize, end: usize, new_lines: usize) {
        if self.chunks.is_empty() {
            return;
        }
        let Some(first) = self.chunk_at(start) else { return self.chunks.clear() };
        let Some(last) = self.chunk_at(end) else { return self.chunks.clear() };
        let covered: usize = self.chunks[first..=last].iter().map(|chunk| chunk.lines).sum();
        let Some(lines) = (covered + new_lines).checked_sub(end - start + 1) else { return self.chunks.clear() };
        let merged = self.chunk(lines);
        self.chunks.splice(first..=last, [merged]);
    }

    /// The index of the chunk holding `line`.
    fn chunk_at(&self, line: usize) -> Option<usize> {
        let mut first_line = 0;
        for (index, chunk) in self.chunks.iter().enumerate() {
            if line < first_line + chunk.lines {
                return Some(index);
            }
            first_line += chunk.lines;
        }
        None
    }

    /// The chunks of `lines` for a request, the index built (again) when it covers other lines or another pattern.
    /// A chunk grown past twice `CHUNK_LINES` by edits is split again, as its words are read anew anyway.
    pub fn parts(&mut self, lines: &[String], pattern: usize) -> Vec<WordPart> {
        if self.pattern != pattern || self.chunks.iter().map(|chunk| chunk.lines).sum::<usize>() != lines.len() {
            self.rebuild(lines.len(), pattern);
        }
        let mut chunks = Vec::with_capacity(self.chunks.len());
        for chunk in std::mem::take(&mut self.chunks) {
            if chunk.words.is_none() && chunk.lines > 2 * CHUNK_LINES {
                let mut left = chunk.lines;
                while left > 0 {
                    let lines = left.min(CHUNK_LINES);
                    chunks.push(self.chunk(lines));
                    left -= lines;
                }
            } else {
                chunks.push(chunk);
            }
        }
        self.chunks = chunks;
        let mut first_line = 0;
        let mut parts = Vec::with_capacity(self.chunks.len());
        for chunk in &self.chunks {
            let range = first_line..first_line + chunk.lines;
            first_line = range.end;
            parts.push(match &chunk.words {
                Some(words) => WordPart::Words(words.clone()),
                None => WordPart::Lines { generation: chunk.generation, lines: lines[range].to_vec() },
            });
        }
        parts
    }

    /// Words a request split for the chunk of `generation`, kept unless the chunk changed since.
    pub fn store(&mut self, generation: u64, words: ChunkWords) {
        if let Some(chunk) = self.chunks.iter_mut().find(|chunk| chunk.generation == generation) {
            chunk.words = Some(words);
        }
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
/// its `isNaN(Number(word))` filter).
pub fn chunk_words(pattern: &onig::Regex, lines: &[String]) -> ChunkWords {
    let mut known = std::collections::HashSet::new();
    let mut words: Vec<Box<str>> = Vec::new();
    for line in lines {
        for Range { start, end } in super::pattern_word_bytes(pattern, line) {
            let word = &line[start..end];
            if word.parse::<f64>().is_err() && known.insert(word) {
                words.push(word.into());
            }
        }
    }
    words.into()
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
                    let words = chunk_words(pattern, &lines);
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
