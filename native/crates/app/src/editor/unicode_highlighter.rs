//! editor/contrib/unicodeHighlighter and editor/common/services/unicodeTextModelHighlighter.ts: the characters
//! `editor.unicodeHighlight` marks, with the ambiguous and invisible character tables of base/common/strings.ts.

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, LazyLock};

use super::smart_select::pattern_word_at_byte;
use super::in_place_replace::DEFAULT_WORD_REGEXP;
use super::folding::tracked;
use super::{Position, TextModel};

#[cfg(test)]
mod tests;

/// `UnicodeHighlighterOptions` with `allowedLocales` already resolved (`_os`, `_vscode`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct UnicodeHighlighterOptions {
    pub non_basic_ascii: bool,
    pub ambiguous_characters: bool,
    pub invisible_characters: bool,
    pub include_comments: bool,
    pub include_strings: bool,
    pub allowed_code_points: Vec<char>,
    pub allowed_locales: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HighlightReason {
    NonBasicAscii,
    Invisible,
    Ambiguous,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct UnicodeHighlights {
    /// Line and char range of each highlighted character.
    pub ranges: Vec<(Position, Position)>,
    pub has_more: bool,
    pub ambiguous_character_count: usize,
    pub invisible_character_count: usize,
    pub non_basic_ascii_character_count: usize,
}

impl UnicodeHighlights {
    /// The highlights shown at model version `version` moved through the model's edits since, as unicodeHighlighter.ts
    /// decorations of stickiness `NeverGrowsWhenTypingAtEdges` move; `None` when the log no longer holds those edits.
    pub fn moved(&self, model: &TextModel, version: u32) -> Option<Self> {
        let mut ranges = self.ranges.clone();
        for (start, end, new_end) in model.edits_since(version)? {
            for (range_start, range_end) in &mut ranges {
                *range_start = tracked(*range_start, start, end, new_end, false);
                *range_end = tracked(*range_end, start, end, new_end, true);
            }
        }
        Some(UnicodeHighlights {
            ranges,
            has_more: self.has_more,
            ambiguous_character_count: self.ambiguous_character_count,
            invisible_character_count: self.invisible_character_count,
            non_basic_ascii_character_count: self.non_basic_ascii_character_count,
        })
    }
}

/// The highlight cap of `computeUnicodeHighlights`; past it the banner offers to turn the highlight off.
const MAX_RESULT_LENGTH: usize = 1000;

impl UnicodeHighlights {
    /// One highlighted char as `computeUnicodeHighlights` adds it: counted, then marked unless the cap is reached,
    /// which ends the search (false).
    fn push(&mut self, at: Position, reason: HighlightReason) -> bool {
        match reason {
            HighlightReason::Ambiguous => self.ambiguous_character_count += 1,
            HighlightReason::Invisible => self.invisible_character_count += 1,
            HighlightReason::NonBasicAscii => self.non_basic_ascii_character_count += 1,
        }
        if self.ranges.len() >= MAX_RESULT_LENGTH {
            self.has_more = true;
            return false;
        }
        self.ranges.push((at, Position::new(at.line, at.column + 1)));
        true
    }
}

/// Fork (A3): the highlighted chars of a chunk of lines as (line in the chunk, column, reason), the first
/// `MAX_RESULT_LENGTH + 1` alone: no merge of the chunks needs more of one to reach the cap.
pub type ChunkMarks = Arc<[(usize, usize, HighlightReason)]>;

struct UnicodeData {
    /// Locale (`_common`, `_default`, `de`, ...) to confusable code point and the ASCII it looks like.
    ambiguous: HashMap<String, Vec<u32>>,
    invisible: HashSet<u32>,
}

static DATA: LazyLock<UnicodeData> = LazyLock::new(|| {
    let value: serde_json::Value = serde_json::from_str(include_str!("unicode_data.json")).expect("valid unicode data");
    let numbers = |value: &serde_json::Value| value.as_array().expect("array").iter().map(|n| n.as_u64().expect("code point") as u32).collect::<Vec<_>>();
    let ambiguous = value["ambiguous"].as_object().expect("ambiguous map").iter().map(|(locale, pairs)| (locale.clone(), numbers(pairs))).collect();
    UnicodeData { ambiguous, invisible: numbers(&value["invisible"]).into_iter().collect() }
});

fn pairs_to_map(pairs: &[u32]) -> HashMap<u32, u32> {
    pairs.chunks(2).map(|pair| (pair[0], pair[1])).collect()
}

/// strings.ts `AmbiguousCharacters.getInstance`: `_common` merged with the confusables every given locale shares,
/// `_default` when no locale has its own table.
pub fn ambiguous_characters(locales: &[String]) -> HashMap<u32, u32> {
    let data = &DATA.ambiguous;
    let mut filtered: Vec<&str> = locales.iter().map(String::as_str).filter(|locale| !locale.starts_with('_') && data.contains_key(*locale)).collect();
    if filtered.is_empty() {
        filtered = vec!["_default"];
    }
    let mut language_specific: Option<HashMap<u32, u32>> = None;
    for locale in filtered {
        let map = pairs_to_map(&data[locale]);
        language_specific = Some(match language_specific {
            None => map,
            Some(previous) => previous.into_iter().filter(|(key, _)| map.contains_key(key)).collect(),
        });
    }
    let mut map = pairs_to_map(&data["_common"]);
    map.extend(language_specific.unwrap_or_default());
    map
}

/// unicodeTextModelHighlighter.ts `notAmbiguousInLocales`: the locales that, added, make `c` unambiguous.
pub fn not_ambiguous_in_locales(c: char, allowed_locales: &[String]) -> Vec<String> {
    let mut result = Vec::new();
    for locale in DATA.ambiguous.keys().filter(|locale| !locale.starts_with('_')) {
        let mut locales = allowed_locales.to_vec();
        locales.push(locale.clone());
        if !ambiguous_characters(&locales).contains_key(&(c as u32)) {
            result.push(locale.clone());
        }
    }
    // The data file lists the locales sorted, the order `getLocales` keeps.
    result.sort();
    result
}

pub fn is_invisible_character(c: char) -> bool {
    DATA.invisible.contains(&(c as u32))
}

fn is_allowed_invisible_character(c: char) -> bool {
    matches!(c, ' ' | '\n' | '\t')
}

/// strings.ts `isBasicASCII` for one char.
pub(super) fn is_basic_ascii(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | '\x20'..='\x7E')
}

/// `CodePointHighlighter`.
pub struct CodePointHighlighter<'a> {
    options: &'a UnicodeHighlighterOptions,
    pub ambiguous: HashMap<u32, u32>,
    /// Fork: `is_candidate` of each ASCII char, so that the scan of a line past ASCII asks no set for its ASCII chars
    /// (a minified file's line is megabytes).
    ascii_candidates: [bool; 128],
}

impl<'a> CodePointHighlighter<'a> {
    pub fn new(options: &'a UnicodeHighlighterOptions) -> Self {
        let mut highlighter = CodePointHighlighter { options, ambiguous: ambiguous_characters(&options.allowed_locales), ascii_candidates: [false; 128] };
        let ascii_candidates = std::array::from_fn(|byte| highlighter.check_candidate(char::from(byte as u8)));
        highlighter.ascii_candidates = ascii_candidates;
        highlighter
    }

    /// `getCandidateCodePoints`: whether `c` is worth checking at all.
    fn is_candidate(&self, c: char) -> bool {
        match self.ascii_candidates.get(c as usize) {
            Some(candidate) => *candidate,
            None => self.check_candidate(c),
        }
    }

    fn check_candidate(&self, c: char) -> bool {
        if self.options.non_basic_ascii {
            return !is_basic_ascii(c);
        }
        if self.options.allowed_code_points.contains(&c) {
            return false;
        }
        (self.options.invisible_characters && is_invisible_character(c) && !is_allowed_invisible_character(c))
            || (self.options.ambiguous_characters && self.ambiguous.contains_key(&(c as u32)))
    }

    /// `shouldHighlightNonBasicASCII`.
    pub fn reason(&self, c: char, word_context: Option<&str>) -> Option<HighlightReason> {
        if self.options.allowed_code_points.contains(&c) {
            return None;
        }
        if self.options.non_basic_ascii {
            return Some(HighlightReason::NonBasicAscii);
        }
        let mut has_basic_ascii = false;
        let mut has_non_confusable_non_basic_ascii = false;
        for word_char in word_context.unwrap_or_default().chars() {
            let basic = is_basic_ascii(word_char);
            has_basic_ascii |= basic;
            if !basic && !self.ambiguous.contains_key(&(word_char as u32)) && !is_invisible_character(word_char) {
                has_non_confusable_non_basic_ascii = true;
            }
        }
        // Don't allow mixing weird looking characters with ASCII.
        if !has_basic_ascii && has_non_confusable_non_basic_ascii {
            return None;
        }
        if self.options.invisible_characters && !is_allowed_invisible_character(c) && is_invisible_character(c) {
            return Some(HighlightReason::Invisible);
        }
        if self.options.ambiguous_characters && self.ambiguous.contains_key(&(c as u32)) {
            return Some(HighlightReason::Ambiguous);
        }
        None
    }
}

/// `UnicodeTextModelHighlighter.computeUnicodeHighlights` over `lines` (the document, or a viewport's lines
/// starting at `first_line`).
/// Fork: the editor reads the highlights by chunk (`OpenEditor::unicode_highlights`); this scan of the whole text
/// is what the tests check that against.
#[cfg(test)]
pub fn compute_unicode_highlights(lines: &[String], first_line: usize, options: &UnicodeHighlighterOptions) -> UnicodeHighlights {
    let highlighter = CodePointHighlighter::new(options);
    let mut result = UnicodeHighlights::default();
    highlighted_chars(lines, &highlighter, |line, column, reason| result.push(Position::new(first_line + line, column), reason));
    result
}

/// Fork (A3): `compute_unicode_highlights` of a chunk, as `ChunkMarks`.
pub fn chunk_marks(lines: &[String], highlighter: &CodePointHighlighter) -> ChunkMarks {
    let mut marks = Vec::new();
    highlighted_chars(lines, highlighter, |line, column, reason| {
        marks.push((line, column, reason));
        marks.len() <= MAX_RESULT_LENGTH
    });
    marks.into()
}

/// The highlights of chunks in line order, each with its first line, as `compute_unicode_highlights` of the whole text.
pub fn merge_chunk_marks(chunks: &[(usize, ChunkMarks)]) -> UnicodeHighlights {
    let mut result = UnicodeHighlights::default();
    for (first_line, marks) in chunks {
        for &(line, column, reason) in marks.iter() {
            if !result.push(Position::new(first_line + line, column), reason) {
                return result;
            }
        }
    }
    result
}

impl super::OpenEditor {
    /// Fork (A3): `compute_unicode_highlights` of the whole model, from the chunks of `TextModel::unicode_chunks` the
    /// edits since the last call left, the others' kept.
    pub fn unicode_highlights(&self, options: &UnicodeHighlighterOptions) -> UnicodeHighlights {
        let model = self.model.borrow();
        let lines = &model.document.lines;
        let mut hasher = std::hash::DefaultHasher::new();
        options.hash(&mut hasher);
        let mut highlighter = None;
        let chunks = model.unicode_chunks.borrow_mut().fill(lines.len(), hasher.finish(), |range| chunk_marks(&lines[range], highlighter.get_or_insert_with(|| CodePointHighlighter::new(options))));
        merge_chunk_marks(&chunks)
    }
}

/// `computeUnicodeHighlights`' scan: `each` gets the line index in `lines`, the column and the reason of each
/// highlighted char in order, and ends the scan by returning false.
fn highlighted_chars(lines: &[String], highlighter: &CodePointHighlighter, mut each: impl FnMut(usize, usize, HighlightReason) -> bool) {
    for (index, line) in lines.iter().enumerate() {
        // `mightContainNonBasicASCII` per line: every candidate is outside basic ASCII.
        // Every byte of a multibyte code point is above 0x7f. Keep ASCII controls
        // in the candidate set without decoding each character of ordinary lines.
        if line.bytes().all(|byte| is_basic_ascii(char::from(byte))) {
            continue;
        }
        for (column, (byte, c)) in line.char_indices().enumerate() {
            if !highlighter.is_candidate(c) {
                continue;
            }
            // The word does not count when it ends before the character.
            let word = pattern_word_at_byte(&DEFAULT_WORD_REGEXP, line, column, byte).filter(|word| word.end > column);
            // From the character's byte, not the line's start: a minified line is megabytes.
            let word: Option<String> = word.map(|word| {
                let back = column - word.start;
                let start = if back == 0 { byte } else { line[..byte].char_indices().rev().nth(back - 1).map_or(0, |(offset, _)| offset) };
                line[start..].chars().take(word.len()).collect()
            });
            let Some(reason) = highlighter.reason(c, word.as_deref()) else { continue };
            if !each(index, column, reason) {
                return;
            }
        }
    }
}
