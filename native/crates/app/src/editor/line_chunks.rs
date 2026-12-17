//! Fork: something computed from a model's lines, kept per chunk of lines. An edit drops the values of the chunks it
//! touches and merges them into one; the other chunks keep theirs, though their lines move. Used by the word index of
//! word-based suggestions (A4) and the unicode highlights (A3), so a typed key reads a chunk of lines again, not the
//! whole file.

use std::ops::Range;

/// Lines per chunk when the table is built; an edit across chunks merges them.
pub const CHUNK_LINES: usize = 512;

pub struct LineChunks<T> {
    /// The chunks in line order, covering every line; empty until first read.
    chunks: Vec<Chunk<T>>,
    /// What the values were computed with (a pattern, options), set by the reader.
    key: u64,
    next_generation: u64,
}

impl<T> Default for LineChunks<T> {
    fn default() -> Self {
        LineChunks { chunks: Vec::new(), key: 0, next_generation: 0 }
    }
}

struct Chunk<T> {
    lines: usize,
    value: Option<T>,
    /// Changes whenever the chunk does, so a value computed from an older copy of its lines is not stored.
    generation: u64,
}

/// A chunk as a reader sees it: its lines, and its value or the generation to store one under.
pub struct ChunkView<T> {
    pub lines: Range<usize>,
    pub value: Result<T, u64>,
}

impl<T: Clone> LineChunks<T> {
    fn chunk(&mut self, lines: usize) -> Chunk<T> {
        self.next_generation += 1;
        Chunk { lines, value: None, generation: self.next_generation }
    }

    /// `lines` lines in chunks of `CHUNK_LINES`, appended.
    fn push_chunks(&mut self, chunks: &mut Vec<Chunk<T>>, mut lines: usize) {
        while lines > 0 {
            let count = lines.min(CHUNK_LINES);
            chunks.push(self.chunk(count));
            lines -= count;
        }
    }

    /// Lines `start..=end` were replaced by `new_lines` lines: the chunks holding them become one chunk without a value.
    pub fn accept_edit(&mut self, start: usize, end: usize, new_lines: usize) {
        if self.chunks.is_empty() {
            return;
        }
        let (Some(first), Some(last)) = (self.chunk_at(start), self.chunk_at(end)) else { return self.chunks.clear() };
        let covered: usize = self.chunks[first..=last].iter().map(|chunk| chunk.lines).sum();
        let Some(lines) = (covered + new_lines).checked_sub(end + 1 - start) else { return self.chunks.clear() };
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

    /// The chunks of a text of `line_count` lines, built again when they cover another count (a change that did not
    /// come through `accept_edit`) or `key` differs. A chunk without a value grown past twice `CHUNK_LINES` by edits is
    /// split again, as it is read anew anyway.
    pub fn chunks(&mut self, line_count: usize, key: u64) -> Vec<ChunkView<T>> {
        let mut chunks = Vec::with_capacity(self.chunks.len());
        if self.key != key || self.chunks.iter().map(|chunk| chunk.lines).sum::<usize>() != line_count {
            self.key = key;
            self.push_chunks(&mut chunks, line_count);
        } else {
            for chunk in std::mem::take(&mut self.chunks) {
                match chunk.value.is_none() && chunk.lines > 2 * CHUNK_LINES {
                    true => self.push_chunks(&mut chunks, chunk.lines),
                    false => chunks.push(chunk),
                }
            }
        }
        self.chunks = chunks;
        let mut first_line = 0;
        self.chunks
            .iter()
            .map(|chunk| {
                let lines = first_line..first_line + chunk.lines;
                first_line = lines.end;
                ChunkView { lines, value: chunk.value.clone().ok_or(chunk.generation) }
            })
            .collect()
    }

    /// A value computed for the chunk of `generation`, kept unless the chunk changed since.
    pub fn store(&mut self, generation: u64, value: T) {
        if let Some(chunk) = self.chunks.iter_mut().find(|chunk| chunk.generation == generation) {
            chunk.value = Some(value);
        }
    }

    /// Every chunk's value in line order with its first line, the missing ones computed now by `compute`.
    pub fn fill(&mut self, line_count: usize, key: u64, mut compute: impl FnMut(Range<usize>) -> T) -> Vec<(usize, T)> {
        self.chunks(line_count, key)
            .into_iter()
            .map(|view| {
                let value = view.value.unwrap_or_else(|generation| {
                    let value = compute(view.lines.clone());
                    self.store(generation, value.clone());
                    value
                });
                (view.lines.start, value)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The values `fill` gives, as (first line, lines it was computed from), and how many it computed.
    fn fill(chunks: &mut LineChunks<(usize, usize)>, line_count: usize) -> (Vec<(usize, (usize, usize))>, usize) {
        let mut computed = 0;
        let values = chunks.fill(line_count, 7, |lines| {
            computed += 1;
            (lines.start, lines.len())
        });
        (values, computed)
    }

    #[test]
    fn an_edit_drops_the_values_of_its_chunks_alone() {
        let mut chunks = LineChunks::default();
        assert_eq!(fill(&mut chunks, 2000).1, 4);
        assert_eq!(fill(&mut chunks, 2000).1, 0, "kept");
        chunks.accept_edit(700, 700, 1);
        assert_eq!(fill(&mut chunks, 2000).1, 1, "a line changed in place");
        // Enter: the chunk grows by a line, the chunks after it keep their values though their lines moved.
        chunks.accept_edit(10, 10, 2);
        let (values, computed) = fill(&mut chunks, 2001);
        assert_eq!(computed, 1);
        assert_eq!(values.iter().map(|(first, _)| *first).collect::<Vec<_>>(), [0, 513, 1025, 1537]);
        // A deletion across chunks merges them into one.
        chunks.accept_edit(500, 1100, 1);
        let (values, computed) = fill(&mut chunks, 1401);
        assert_eq!((computed, values.len()), (1, 2));
        assert_eq!(values[0], (0, (0, 937)));
    }

    #[test]
    fn a_value_computed_from_lines_an_edit_changed_since_is_not_kept() {
        let mut chunks: LineChunks<u32> = LineChunks::default();
        let views = chunks.chunks(100, 0);
        let Err(generation) = views[0].value else { panic!("a new table has no values") };
        chunks.accept_edit(5, 5, 1);
        chunks.store(generation, 1);
        assert!(chunks.chunks(100, 0)[0].value.is_err(), "the stale value was dropped");
    }

    #[test]
    fn another_key_or_line_count_builds_the_table_again() {
        let mut chunks = LineChunks::default();
        fill(&mut chunks, 10);
        assert_eq!(fill(&mut chunks, 10).1, 0);
        assert!(chunks.chunks(10, 8)[0].value.is_err(), "another key");
        fill(&mut chunks, 10);
        assert_eq!(fill(&mut chunks, 5).1, 1, "lines changed without an edit");
    }

    #[test]
    fn a_grown_chunk_without_a_value_is_split_again() {
        let mut chunks = LineChunks::default();
        fill(&mut chunks, 600);
        chunks.accept_edit(0, 599, 3000);
        let (values, computed) = fill(&mut chunks, 3000);
        assert_eq!((computed, values.len()), (6, 6));
    }
}
