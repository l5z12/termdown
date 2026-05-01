//! Markdown formatting commands. These operate on a `tui_textarea::TextArea`,
//! reading and rewriting current selection or current line.

use tui_textarea::{CursorMove, TextArea};

/// Wrap the current selection (or current word if no selection) with
/// `prefix`/`suffix`. If the cursor is on whitespace and there's no selection,
/// just inserts the markers and places cursor between them.
pub fn wrap_selection_or_word(editor: &mut TextArea<'static>, prefix: &str, suffix: &str) {
    if editor.selection_range().is_some() {
        // Get selected text
        let text = selected_text(editor);
        editor.cut(); // removes selection, places it on yank
        let wrapped = format!("{prefix}{text}{suffix}");
        editor.insert_str(&wrapped);
        return;
    }

    // No selection: try to wrap current word
    if let Some((start, end)) = current_word_range(editor) {
        let (row, col) = editor.cursor();
        let line = editor.lines()[row].clone();
        let word = &line[start..end];
        // Replace line by deleting word and reinserting wrapped version
        // Simpler: move to start, select end-start chars, then wrap
        editor.move_cursor(CursorMove::Jump(row as u16, start as u16));
        editor.start_selection();
        editor.move_cursor(CursorMove::Jump(row as u16, end as u16));
        let _ = word; // keep variable readable
        let text = selected_text(editor);
        editor.cut();
        let wrapped = format!("{prefix}{text}{suffix}");
        editor.insert_str(&wrapped);
        let _ = col;
        return;
    }

    // Empty: just insert markers and place cursor between
    editor.insert_str(prefix);
    let (row, col) = editor.cursor();
    editor.insert_str(suffix);
    editor.move_cursor(CursorMove::Jump(row as u16, col as u16));
}

/// Insert link, wrapping selection if any.
pub fn insert_link(editor: &mut TextArea<'static>) {
    let (text, had_selection) = if editor.selection_range().is_some() {
        let t = selected_text(editor);
        editor.cut();
        (t, true)
    } else if let Some((start, end)) = current_word_range(editor) {
        let row = editor.cursor().0;
        editor.move_cursor(CursorMove::Jump(row as u16, start as u16));
        editor.start_selection();
        editor.move_cursor(CursorMove::Jump(row as u16, end as u16));
        let t = selected_text(editor);
        editor.cut();
        (t, true)
    } else {
        (String::new(), false)
    };
    let label = if text.is_empty() {
        "text"
    } else {
        text.as_str()
    };
    let snippet = format!("[{label}](url)");
    editor.insert_str(&snippet);
    // Place cursor at the "url" placeholder so user can overtype
    let (row, col) = editor.cursor();
    let url_len = "url)".len();
    let url_start = col.saturating_sub(url_len);
    editor.move_cursor(CursorMove::Jump(row as u16, url_start as u16));
    editor.start_selection();
    editor.move_cursor(CursorMove::Jump(row as u16, (url_start + 3) as u16));
    let _ = had_selection;
}

/// Insert a fenced code block at the current cursor position.
pub fn insert_code_block(editor: &mut TextArea<'static>) {
    // Move to start of current line if it's not empty, otherwise just insert
    let (row, _col) = editor.cursor();
    let line = editor.lines()[row].clone();
    let prefix_newline = !line.is_empty();
    let suffix_newline = true;
    let mut block = String::new();
    if prefix_newline {
        block.push('\n');
    }
    block.push_str("```\n");
    let cursor_target_offset = block.len();
    block.push_str("\n```");
    if suffix_newline {
        block.push('\n');
    }
    // Insert at end of current line so we don't break it
    if prefix_newline {
        editor.move_cursor(CursorMove::End);
    }
    editor.insert_str(&block);
    // Move cursor inside the fenced block (between the two ``` lines)
    let (new_row, _) = editor.cursor();
    // After insertion cursor is past the closing fence + maybe newline.
    // Position cursor on the empty line between fences.
    // Number of lines added depends on prefix_newline.
    let lines_back = if suffix_newline { 2 } else { 1 };
    let target_row = new_row.saturating_sub(lines_back);
    editor.move_cursor(CursorMove::Jump(target_row as u16, 0));
    let _ = cursor_target_offset;
}

/// Toggle a per-line prefix (e.g. "- " for bullet, "1. " for numbered) on
/// each selected line, or on the current line.
pub fn toggle_list_prefix(editor: &mut TextArea<'static>, prefix: &str) {
    let (start_row, end_row) = selection_or_current_line_range(editor);
    let mut lines = editor.lines().to_vec();
    // Determine if every target line already has the prefix; if so, remove it.
    let all_have = (start_row..=end_row).all(|r| line_has_prefix(&lines[r], prefix));
    for line in lines.iter_mut().take(end_row + 1).skip(start_row) {
        if all_have {
            if let Some(rest) = line.strip_prefix(prefix) {
                *line = rest.to_string();
            }
        } else if !line_has_prefix(line, prefix) {
            *line = format!("{prefix}{line}");
        }
    }
    replace_all_lines(editor, lines, start_row);
}

/// Toggle a "> " blockquote prefix on each selected line (or current line).
pub fn toggle_blockquote(editor: &mut TextArea<'static>) {
    toggle_list_prefix(editor, "> ");
}

/// Set the heading level of the current line. `level == 0` removes any heading.
pub fn set_heading(editor: &mut TextArea<'static>, level: u8) {
    let (row, _col) = editor.cursor();
    let mut lines = editor.lines().to_vec();
    let line = &lines[row];
    // Strip existing leading #'s + space
    let stripped = strip_heading_prefix(line);
    let new_line = if level == 0 {
        stripped.to_string()
    } else {
        let hashes = "#".repeat(level as usize);
        if stripped.is_empty() {
            format!("{hashes} ")
        } else {
            format!("{hashes} {stripped}")
        }
    };
    lines[row] = new_line;
    replace_all_lines(editor, lines, row);
}

/// Insert a horizontal rule.
pub fn insert_hr(editor: &mut TextArea<'static>) {
    editor.move_cursor(CursorMove::End);
    editor.insert_str("\n\n---\n");
}

// ---------- helpers ----------

fn selected_text(editor: &TextArea<'static>) -> String {
    let Some(((srow, scol), (erow, ecol))) = editor.selection_range() else {
        return String::new();
    };
    let lines = editor.lines();
    if srow == erow {
        let line = &lines[srow];
        let s = byte_idx_for_col(line, scol);
        let e = byte_idx_for_col(line, ecol);
        return line[s..e].to_string();
    }
    let mut out = String::new();
    let first = &lines[srow];
    let s = byte_idx_for_col(first, scol);
    out.push_str(&first[s..]);
    out.push('\n');
    for line in lines.iter().take(erow).skip(srow + 1) {
        out.push_str(line);
        out.push('\n');
    }
    let last = &lines[erow];
    let e = byte_idx_for_col(last, ecol);
    out.push_str(&last[..e]);
    out
}

fn byte_idx_for_col(line: &str, col: usize) -> usize {
    // tui-textarea cursor columns are character indices; convert to byte index
    line.char_indices()
        .nth(col)
        .map(|(b, _)| b)
        .unwrap_or(line.len())
}

pub fn current_word_range(editor: &TextArea<'static>) -> Option<(usize, usize)> {
    let (row, col) = editor.cursor();
    let line = &editor.lines()[row];
    if line.is_empty() {
        return None;
    }
    // Find word boundaries around col (in char indices, but words are ASCII-ish for our cases)
    let chars: Vec<char> = line.chars().collect();
    if col >= chars.len() && !chars.last().map(|c| c.is_alphanumeric()).unwrap_or(false) {
        return None;
    }
    // Position pointer: if cursor is past end, look at last char
    let pos = col.min(chars.len().saturating_sub(1));
    if !chars[pos].is_alphanumeric() && !"_-".contains(chars[pos]) {
        return None;
    }
    let mut start_ci = pos;
    while start_ci > 0 {
        let c = chars[start_ci - 1];
        if c.is_alphanumeric() || c == '_' || c == '-' {
            start_ci -= 1;
        } else {
            break;
        }
    }
    let mut end_ci = pos;
    while end_ci < chars.len() {
        let c = chars[end_ci];
        if c.is_alphanumeric() || c == '_' || c == '-' {
            end_ci += 1;
        } else {
            break;
        }
    }
    Some((start_ci, end_ci))
}

fn selection_or_current_line_range(editor: &TextArea<'static>) -> (usize, usize) {
    if let Some(((srow, _), (erow, ecol))) = editor.selection_range() {
        // If the selection ends at column 0 of erow, treat as exclusive of erow
        let e = if ecol == 0 && erow > srow {
            erow - 1
        } else {
            erow
        };
        (srow, e)
    } else {
        let row = editor.cursor().0;
        (row, row)
    }
}

fn line_has_prefix(line: &str, prefix: &str) -> bool {
    line.starts_with(prefix)
}

fn strip_heading_prefix(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i] == b'#' {
        i += 1;
    }
    if i == 0 || i > 6 {
        return line;
    }
    if i < bytes.len() && bytes[i] == b' ' {
        return &line[i + 1..];
    }
    if i == bytes.len() {
        return "";
    }
    line
}

/// Replace the entire textarea contents with `new_lines`, then place the
/// cursor at the start of `cursor_row`.
fn replace_all_lines(editor: &mut TextArea<'static>, new_lines: Vec<String>, cursor_row: usize) {
    // tui-textarea has no bulk-replace API; rebuild the textarea preserving
    // settings by selecting all and pasting.
    editor.select_all();
    editor.cut();
    let joined = new_lines.join("\n");
    editor.insert_str(&joined);
    let target = cursor_row.min(new_lines.len().saturating_sub(1));
    editor.move_cursor(CursorMove::Jump(target as u16, 0));
}

#[cfg(test)]
mod tests {
    use super::*;
    use tui_textarea::TextArea;

    fn ed(text: &str) -> TextArea<'static> {
        let lines: Vec<String> = text.split('\n').map(|s| s.to_string()).collect();
        TextArea::new(lines)
    }

    fn content(e: &TextArea<'static>) -> String {
        e.lines().join("\n")
    }

    #[test]
    fn bold_wraps_word() {
        let mut e = ed("hello world");
        e.move_cursor(CursorMove::Jump(0, 2)); // inside "hello"
        wrap_selection_or_word(&mut e, "**", "**");
        assert_eq!(content(&e), "**hello** world");
    }

    #[test]
    fn italic_wraps_word_at_end() {
        let mut e = ed("foo bar");
        e.move_cursor(CursorMove::Jump(0, 6)); // inside "bar"
        wrap_selection_or_word(&mut e, "*", "*");
        assert_eq!(content(&e), "foo *bar*");
    }

    #[test]
    fn bold_wraps_selection() {
        let mut e = ed("the quick brown");
        e.move_cursor(CursorMove::Jump(0, 4));
        e.start_selection();
        e.move_cursor(CursorMove::Jump(0, 9)); // select "quick"
        wrap_selection_or_word(&mut e, "**", "**");
        assert_eq!(content(&e), "the **quick** brown");
    }

    #[test]
    fn heading_added_to_plain_line() {
        let mut e = ed("title");
        set_heading(&mut e, 2);
        assert_eq!(content(&e), "## title");
    }

    #[test]
    fn heading_replaces_existing() {
        let mut e = ed("# title");
        set_heading(&mut e, 3);
        assert_eq!(content(&e), "### title");
    }

    #[test]
    fn heading_zero_clears() {
        let mut e = ed("### title");
        set_heading(&mut e, 0);
        assert_eq!(content(&e), "title");
    }

    #[test]
    fn bullet_list_toggle_on() {
        let mut e = ed("a\nb\nc");
        e.move_cursor(CursorMove::Jump(0, 0));
        toggle_list_prefix(&mut e, "- ");
        assert_eq!(content(&e), "- a\nb\nc");
    }

    #[test]
    fn bullet_list_toggle_off() {
        let mut e = ed("- a");
        toggle_list_prefix(&mut e, "- ");
        assert_eq!(content(&e), "a");
    }

    #[test]
    fn blockquote_toggle() {
        let mut e = ed("hello");
        toggle_blockquote(&mut e);
        assert_eq!(content(&e), "> hello");
        toggle_blockquote(&mut e);
        assert_eq!(content(&e), "hello");
    }

    #[test]
    fn link_inserts_with_selection() {
        let mut e = ed("click here");
        e.move_cursor(CursorMove::Jump(0, 6));
        e.start_selection();
        e.move_cursor(CursorMove::Jump(0, 10));
        insert_link(&mut e);
        assert_eq!(content(&e), "click [here](url)");
    }

    #[test]
    fn link_inserts_placeholder_without_selection() {
        let mut e = ed("");
        insert_link(&mut e);
        assert_eq!(content(&e), "[text](url)");
    }

    #[test]
    fn code_block_inserts_fence_on_empty() {
        let mut e = ed("");
        insert_code_block(&mut e);
        let c = content(&e);
        assert!(c.contains("```\n\n```"), "got: {c:?}");
    }

    #[test]
    fn hr_inserts_rule() {
        let mut e = ed("para");
        insert_hr(&mut e);
        let c = content(&e);
        assert!(c.contains("---"), "got: {c:?}");
    }

    #[test]
    fn inline_code_wraps_word() {
        let mut e = ed("foo");
        e.move_cursor(CursorMove::Jump(0, 1));
        wrap_selection_or_word(&mut e, "`", "`");
        assert_eq!(content(&e), "`foo`");
    }
}
