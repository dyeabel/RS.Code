//! Editor commands by their upstream id (coreCommands.ts and the editor contributions).

use super::{OpenEditor, Reveal, Viewport};

/// The ids `run` knows: multicursor.ts, coreCommands.ts and folding.ts actions. Their keys and `when` clauses
/// are upstream's default keybindings (keybindings/default-macos.json).
pub const IDS: &[&str] = &[
    "editor.action.insertCursorAbove",
    "editor.action.insertCursorBelow",
    "editor.action.insertCursorAtEndOfEachLineSelected",
    "editor.action.addCursorsToBottom",
    "editor.action.addCursorsToTop",
    "editor.action.focusNextCursor",
    "editor.action.focusPreviousCursor",
    "removeSecondaryCursors",
    "cancelSelection",
    "cursorColumnSelectLeft",
    "cursorColumnSelectRight",
    "cursorColumnSelectUp",
    "cursorColumnSelectDown",
    "cursorColumnSelectPageUp",
    "cursorColumnSelectPageDown",
    "cursorPageUp",
    "cursorPageUpSelect",
    "cursorPageDown",
    "cursorPageDownSelect",
    "editor.unfold",
    "editor.unfoldRecursively",
    "editor.fold",
    "editor.foldRecursively",
    "editor.toggleFold",
    "editor.toggleFoldRecursively",
    "editor.foldAll",
    "editor.unfoldAll",
    "editor.foldAllExcept",
    "editor.unfoldAllExcept",
    "editor.foldAllBlockComments",
    "editor.foldAllMarkerRegions",
    "editor.unfoldAllMarkerRegions",
    "editor.gotoParentFold",
    "editor.gotoPreviousFold",
    "editor.gotoNextFold",
    "editor.createFoldingRangeFromSelection",
    "editor.removeManualFoldingRanges",
    "editor.toggleImportFold",
    "editor.foldLevel1",
    "editor.foldLevel2",
    "editor.foldLevel3",
    "editor.foldLevel4",
    "editor.foldLevel5",
    "editor.foldLevel6",
    "editor.foldLevel7",
];

/// Runs `command` on the editor and says what to reveal, or `None` when its precondition does not hold
/// or the id is unknown.
pub fn run(editor: &mut OpenEditor, command: &str, viewport: Viewport) -> Option<Reveal> {
    let page_size = viewport.page_size();
    Some(match command {
        "editor.action.insertCursorAbove" => editor.insert_cursors_vertically(false),
        "editor.action.insertCursorBelow" => editor.insert_cursors_vertically(true),
        "editor.action.insertCursorAtEndOfEachLineSelected" => editor.insert_cursors_at_line_ends(),
        "editor.action.addCursorsToBottom" => editor.add_cursors_to_edge(true),
        "editor.action.addCursorsToTop" => editor.add_cursors_to_edge(false),
        "editor.action.focusNextCursor" => editor.focus_next_cursor(true),
        "editor.action.focusPreviousCursor" => editor.focus_next_cursor(false),
        "removeSecondaryCursors" => return editor.remove_secondary_cursors(),
        "cancelSelection" => return editor.cancel_selection(),
        "cursorColumnSelectLeft" => editor.column_select_horizontally(false),
        "cursorColumnSelectRight" => editor.column_select_horizontally(true),
        "cursorColumnSelectUp" => editor.column_select_vertically(false, 1),
        "cursorColumnSelectDown" => editor.column_select_vertically(true, 1),
        "cursorColumnSelectPageUp" => editor.column_select_vertically(false, page_size),
        "cursorColumnSelectPageDown" => editor.column_select_vertically(true, page_size),
        // coreCommands.ts: `revealAllCursors` after the move.
        "cursorPageUp" | "cursorPageUpSelect" | "cursorPageDown" | "cursorPageDownSelect" => {
            editor.move_vertically_by(command.starts_with("cursorPageDown"), command.ends_with("Select"), page_size);
            Reveal::All
        }
        _ => return editor.run_folding_command(command),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{EditorGroup, TextDocument};

    /// coreCommands.ts `CursorPageDown`, `CursorPageUpSelect`: the cursor moves `pageSize` lines, the anchor stays
    /// with `Select`.
    #[test]
    fn page_down_and_up_move_the_cursor_a_page() {
        let languages = crate::languages::Languages::new(&[]);
        let text = (0..200).map(|line| format!("line {line}")).collect::<Vec<_>>().join("\n");
        let document = TextDocument::from_bytes("file", std::path::Path::new("/a.txt"), text.as_bytes(), None, &languages, &crate::default_settings().lock().unwrap());
        let mut group = EditorGroup::default();
        group.open(document, false);
        let mut viewport = group.viewport;
        viewport.height = viewport.line_height * 22.;
        let editor = group.active_mut().unwrap();
        assert_eq!(viewport.page_size(), 20);
        assert_eq!(run(editor, "cursorPageDown", viewport), Some(Reveal::All));
        assert_eq!(editor.selection().head, crate::editor::Position::new(20, 0));
        run(editor, "cursorPageUpSelect", viewport);
        assert_eq!((editor.selection().anchor, editor.selection().head), (crate::editor::Position::new(20, 0), crate::editor::Position::new(0, 0)));
    }

    #[test]
    fn run_knows_every_registered_id() {
        let languages = crate::languages::Languages::new(&[]);
        let document = TextDocument::from_bytes("file", std::path::Path::new("/a.txt"), b"a\n  b\nc", None, &languages, &crate::default_settings().lock().unwrap());
        let mut group = EditorGroup::default();
        group.open(document, false);
        let viewport = group.viewport;
        let editor = group.active_mut().unwrap();
        for id in IDS {
            // An unknown id and a failed precondition both answer None; the folding ids always answer.
            if id.starts_with("editor.") && !id.starts_with("editor.action.") {
                assert!(run(editor, id, viewport).is_some(), "{id}");
            }
        }
    }
}
