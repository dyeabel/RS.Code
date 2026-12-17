//! textModel.ts `removeUnusualLineTerminators`: LINE SEPARATOR and PARAGRAPH SEPARATOR (strings.ts
//! `UNUSUAL_LINE_TERMINATORS`) are deleted, as one edit each.

use super::{ContentChanged, EditReason, OpenEditor, Position};

fn is_unusual_line_terminator(c: char) -> bool {
    matches!(c, '\u{2028}' | '\u{2029}')
}

pub fn has_unusual_line_terminators(lines: &[String]) -> bool {
    // An ASCII line, most of them, is passed over a word at a time.
    lines.iter().any(|line| contains_unusual_line_terminators(line))
}

/// `strings.containsUnusualLineTerminators`.
pub fn contains_unusual_line_terminators(text: &str) -> bool {
    !text.is_ascii() && text.contains(is_unusual_line_terminator)
}

impl OpenEditor {
    pub fn remove_unusual_line_terminators(&mut self) -> Option<ContentChanged> {
        let mut edits = Vec::new();
        for (line, text) in self.document().lines.iter().enumerate() {
            for (column, _) in text.chars().enumerate().filter(|(_, c)| is_unusual_line_terminator(*c)) {
                edits.push((Position::new(line, column), Position::new(line, column + 1), String::new(), false));
            }
        }
        // `resetMightContainUnusualLineTerminators`, before the edits.
        self.text_model_mut().might_contain_unusual_line_terminators = false;
        self.execute_edits(edits, None, EditReason::Unknown("removeUnusualLineTerminators"))
    }

    /// Fork: `mightContainUnusualLineTerminators`, then the lines read to be sure; a read that finds none clears the
    /// flag, so an edit that removed them by hand neither prompts nor has every later change read the lines.
    pub fn has_unusual_line_terminators(&self) -> bool {
        let mut model = self.model.borrow_mut();
        if !model.might_contain_unusual_line_terminators {
            return false;
        }
        let found = has_unusual_line_terminators(&model.document.lines);
        model.might_contain_unusual_line_terminators = found;
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Selection;
    use crate::editor::edit::tests::editor;

    #[test]
    fn removes_every_ls_and_ps_and_keeps_the_cursor_on_its_text() {
        let mut editor = editor("a\u{2028}b\u{2029}c\nplain\n\u{2029}", "\n");
        assert!(editor.has_unusual_line_terminators(), "found when the text is read");
        editor.selections = vec![Selection::caret(Position::new(0, 4))];
        let change = editor.remove_unusual_line_terminators().expect("edited");
        assert_eq!(editor.document().lines, ["abc", "plain", ""]);
        assert_eq!(editor.selections, [Selection::caret(Position::new(0, 2))]);
        assert!(!editor.text_model().might_contain_unusual_line_terminators, "cleared by the removal");
        assert!(!editor.has_unusual_line_terminators());
        assert!(!change.is_undoing);
        editor.undo();
        assert!(editor.last_change_was_undo());
        assert!(editor.text_model().might_contain_unusual_line_terminators, "the undo inserted them again");
        assert!(editor.has_unusual_line_terminators());
    }

    /// Fork: typing LS sets the flag; deleting it by hand leaves it set until a check finds none.
    #[test]
    fn a_typed_ls_is_found_and_a_check_without_one_clears_the_flag() {
        let mut editor = editor("plain", "\n");
        assert!(!editor.text_model().might_contain_unusual_line_terminators);
        editor.selections = vec![Selection::caret(Position::new(0, 5))];
        editor.type_text("\u{2028}").expect("typed");
        assert!(editor.has_unusual_line_terminators());
        editor.delete_left(&crate::editor::word_operations::NO_AUTO_CLOSING).expect("deleted");
        assert!(editor.text_model().might_contain_unusual_line_terminators);
        assert!(!editor.has_unusual_line_terminators());
        assert!(!editor.text_model().might_contain_unusual_line_terminators);
    }
}
