//! Atomic editor actions. All keymaps (default, vim, nano, user overrides)
//! map keys onto these actions and then dispatch through `execute`.

use std::str::FromStr;

use crate::app::{App, Mode};
use crate::markdown;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    // --- File ---
    Save,
    SaveAs,
    SaveAll,
    Open,
    New,
    Close,
    Quit,
    /// Open the document switcher modal.
    DocPicker,
    Replace,
    // --- View ---
    ToggleDisplayMode,
    SetDisplaySource,
    SetDisplaySplit,
    SetDisplayInline,
    Help,
    // --- Search / nav ---
    Find,
    FindNext,
    FindPrev,
    Goto,
    // --- Editing ---
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    DeleteLine,
    DeleteToLineEnd,
    DeleteWord,
    DeleteCharForward,
    DeleteCharBack,
    InsertNewline,
    /// Indent current line / each selected line by one level (using tab_width).
    Indent,
    /// Outdent current line / each selected line by one level.
    Outdent,
    /// Move the current line (or selected line block) up.
    MoveLineUp,
    /// Move the current line (or selected line block) down.
    MoveLineDown,
    /// Toggle word-wrap (soft wrap) in preview / display.
    ToggleWordWrap,
    /// Duplicate the current line below.
    DuplicateLine,
    /// Toggle overtype (insert vs replace).
    ToggleOvertype,
    // --- Cursor motion ---
    MoveLeft,
    MoveRight,
    MoveUp,
    MoveDown,
    MoveLineStart,
    MoveLineEnd,
    MoveDocStart,
    MoveDocEnd,
    MoveWordForward,
    MoveWordBack,
    PageUp,
    PageDown,
    // --- Selection ---
    SelectLeft,
    SelectRight,
    SelectUp,
    SelectDown,
    SelectLineStart,
    SelectLineEnd,
    StartSelection,
    CancelSelection,
    SelectLine,
    // --- Markdown formatting ---
    Bold,
    Italic,
    Strikethrough,
    InlineCode,
    CodeBlock,
    Link,
    HorizontalRule,
    Heading1,
    Heading2,
    Heading3,
    Heading4,
    Heading5,
    Heading6,
    ClearHeading,
    BulletList,
    OrderedList,
    Blockquote,
    // --- Vim-specific (no-op in other modes) ---
    VimEnterInsert,
    VimEnterInsertAfter,
    VimEnterInsertLineStart,
    VimEnterInsertLineEnd,
    VimEnterNormal,
    VimEnterVisual,
    VimEnterVisualLine,
    VimOpenLineBelow,
    VimOpenLineAbove,
    VimYankLine,
    VimDeleteLine,
    VimPasteAfter,
    VimReplaceChar,
    VimExCommand,
    // --- Nano-specific composite shortcuts ---
    NanoCutLine,
    NanoUncut,
    NanoWhereIs,
    NanoExit,
    NanoWriteOut,
    NanoReadFile,
    // Internal
    NoOp,
}

impl FromStr for Action {
    type Err = ();
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let s = s.trim().to_ascii_lowercase().replace('-', "_");
        Ok(match s.as_str() {
            "save" => Action::Save,
            "save_as" | "saveas" => Action::SaveAs,
            "save_all" | "saveall" => Action::SaveAll,
            "open" => Action::Open,
            "new" => Action::New,
            "close" | "close_doc" => Action::Close,
            "quit" => Action::Quit,
            "doc_picker" | "switch_doc" => Action::DocPicker,
            "replace" => Action::Replace,
            "toggle_display_mode" | "toggle_preview" | "cycle_display" => Action::ToggleDisplayMode,
            "display_source" => Action::SetDisplaySource,
            "display_split" => Action::SetDisplaySplit,
            "display_inline" => Action::SetDisplayInline,
            "help" => Action::Help,
            "find" | "search" => Action::Find,
            "find_next" => Action::FindNext,
            "find_prev" | "find_previous" => Action::FindPrev,
            "goto" | "goto_line" => Action::Goto,
            "undo" => Action::Undo,
            "redo" => Action::Redo,
            "cut" => Action::Cut,
            "copy" => Action::Copy,
            "paste" => Action::Paste,
            "select_all" => Action::SelectAll,
            "delete_line" => Action::DeleteLine,
            "delete_to_line_end" => Action::DeleteToLineEnd,
            "delete_word" => Action::DeleteWord,
            "delete_char_forward" => Action::DeleteCharForward,
            "delete_char_back" | "backspace" => Action::DeleteCharBack,
            "newline" | "insert_newline" => Action::InsertNewline,
            "indent" => Action::Indent,
            "outdent" | "dedent" => Action::Outdent,
            "move_line_up" => Action::MoveLineUp,
            "move_line_down" => Action::MoveLineDown,
            "toggle_word_wrap" | "toggle_wrap" => Action::ToggleWordWrap,
            "duplicate_line" => Action::DuplicateLine,
            "toggle_overtype" | "overtype" => Action::ToggleOvertype,
            "left" | "move_left" => Action::MoveLeft,
            "right" | "move_right" => Action::MoveRight,
            "up" | "move_up" => Action::MoveUp,
            "down" | "move_down" => Action::MoveDown,
            "line_start" | "home" => Action::MoveLineStart,
            "line_end" | "end" => Action::MoveLineEnd,
            "doc_start" | "top" => Action::MoveDocStart,
            "doc_end" | "bottom" => Action::MoveDocEnd,
            "word_forward" => Action::MoveWordForward,
            "word_back" => Action::MoveWordBack,
            "page_up" | "pageup" => Action::PageUp,
            "page_down" | "pagedown" => Action::PageDown,
            "select_left" => Action::SelectLeft,
            "select_right" => Action::SelectRight,
            "select_up" => Action::SelectUp,
            "select_down" => Action::SelectDown,
            "select_line_start" => Action::SelectLineStart,
            "select_line_end" => Action::SelectLineEnd,
            "select_line" => Action::SelectLine,
            "start_selection" => Action::StartSelection,
            "cancel_selection" => Action::CancelSelection,
            "bold" => Action::Bold,
            "italic" => Action::Italic,
            "strikethrough" | "strike" => Action::Strikethrough,
            "inline_code" => Action::InlineCode,
            "code_block" => Action::CodeBlock,
            "link" => Action::Link,
            "hr" | "horizontal_rule" => Action::HorizontalRule,
            "heading1" | "h1" => Action::Heading1,
            "heading2" | "h2" => Action::Heading2,
            "heading3" | "h3" => Action::Heading3,
            "heading4" | "h4" => Action::Heading4,
            "heading5" | "h5" => Action::Heading5,
            "heading6" | "h6" => Action::Heading6,
            "clear_heading" | "h0" => Action::ClearHeading,
            "bullet_list" | "ul" => Action::BulletList,
            "ordered_list" | "ol" => Action::OrderedList,
            "blockquote" | "quote" => Action::Blockquote,
            "vim_insert" => Action::VimEnterInsert,
            "vim_insert_after" => Action::VimEnterInsertAfter,
            "vim_insert_line_start" => Action::VimEnterInsertLineStart,
            "vim_insert_line_end" => Action::VimEnterInsertLineEnd,
            "vim_normal" => Action::VimEnterNormal,
            "vim_visual" => Action::VimEnterVisual,
            "vim_visual_line" => Action::VimEnterVisualLine,
            "vim_open_below" => Action::VimOpenLineBelow,
            "vim_open_above" => Action::VimOpenLineAbove,
            "vim_yank_line" => Action::VimYankLine,
            "vim_delete_line" => Action::VimDeleteLine,
            "vim_paste_after" => Action::VimPasteAfter,
            "vim_replace_char" => Action::VimReplaceChar,
            "vim_ex" => Action::VimExCommand,
            "nano_cut_line" => Action::NanoCutLine,
            "nano_uncut" => Action::NanoUncut,
            "nano_whereis" => Action::NanoWhereIs,
            "nano_exit" => Action::NanoExit,
            "nano_writeout" => Action::NanoWriteOut,
            "nano_readfile" => Action::NanoReadFile,
            "noop" => Action::NoOp,
            _ => return Err(()),
        })
    }
}

/// Run an atomic action against the app. Returns true if the buffer was
/// (potentially) modified.
pub fn execute(app: &mut App, action: Action) -> bool {
    use tui_textarea::CursorMove;
    let mut modified = false;
    match action {
        Action::Save => app.save_or_prompt(),
        Action::SaveAs => app.start_save_as(),
        Action::SaveAll => app.save_all(),
        Action::Open => app.start_open(),
        Action::New => app.request_new(),
        Action::Close => app.close_active_doc(),
        Action::Quit => app.request_quit(),
        Action::DocPicker => app.open_doc_picker(),
        Action::Replace => app.start_replace(),
        Action::ToggleDisplayMode => app.cycle_display_mode(),
        Action::SetDisplaySource => app.set_display_mode(crate::config::DisplayMode::Source),
        Action::SetDisplaySplit => app.set_display_mode(crate::config::DisplayMode::Split),
        Action::SetDisplayInline => app.set_display_mode(crate::config::DisplayMode::Inline),
        Action::Help => app.mode = Mode::Help,
        Action::Find => app.start_search(),
        Action::FindNext => app.search_next(),
        Action::FindPrev => app.search_prev(),
        Action::Goto => app.start_goto(),
        Action::Undo => {
            app.editor.undo();
        }
        Action::Redo => {
            app.editor.redo();
        }
        Action::Cut => {
            app.editor.cut();
            modified = true;
        }
        Action::Copy => {
            app.editor.copy();
        }
        Action::Paste => {
            app.editor.paste();
            modified = true;
        }
        Action::SelectAll => {
            app.editor.select_all();
        }
        Action::DeleteLine => {
            app.editor.move_cursor(CursorMove::Head);
            app.editor.delete_line_by_end();
            app.editor.delete_newline();
            modified = true;
        }
        Action::DeleteToLineEnd => {
            app.editor.delete_line_by_end();
            modified = true;
        }
        Action::DeleteWord => {
            app.editor.delete_next_word();
            modified = true;
        }
        Action::DeleteCharForward => {
            app.editor.delete_next_char();
            modified = true;
        }
        Action::DeleteCharBack => {
            app.editor.delete_char();
            modified = true;
        }
        Action::InsertNewline => {
            app.editor.insert_newline();
            modified = true;
        }
        Action::Indent => {
            indent_selection(app, true);
            modified = true;
        }
        Action::Outdent => {
            indent_selection(app, false);
            modified = true;
        }
        Action::MoveLineUp => {
            move_lines(app, -1);
            modified = true;
        }
        Action::MoveLineDown => {
            move_lines(app, 1);
            modified = true;
        }
        Action::ToggleWordWrap => {
            app.config.editor.soft_wrap = !app.config.editor.soft_wrap;
            app.set_status(if app.config.editor.soft_wrap {
                "Word wrap: on"
            } else {
                "Word wrap: off"
            });
        }
        Action::DuplicateLine => {
            duplicate_line(app);
            modified = true;
        }
        Action::ToggleOvertype => {
            app.overtype = !app.overtype;
            app.set_status(if app.overtype { "OVR" } else { "INS" });
        }
        Action::MoveLeft => app.editor.move_cursor(CursorMove::Back),
        Action::MoveRight => app.editor.move_cursor(CursorMove::Forward),
        Action::MoveUp => app.editor.move_cursor(CursorMove::Up),
        Action::MoveDown => app.editor.move_cursor(CursorMove::Down),
        Action::MoveLineStart => app.editor.move_cursor(CursorMove::Head),
        Action::MoveLineEnd => app.editor.move_cursor(CursorMove::End),
        Action::MoveDocStart => app.editor.move_cursor(CursorMove::Top),
        Action::MoveDocEnd => app.editor.move_cursor(CursorMove::Bottom),
        Action::MoveWordForward => app.editor.move_cursor(CursorMove::WordForward),
        Action::MoveWordBack => app.editor.move_cursor(CursorMove::WordBack),
        Action::PageUp => app.editor.scroll(tui_textarea::Scrolling::HalfPageUp),
        Action::PageDown => app.editor.scroll(tui_textarea::Scrolling::HalfPageDown),
        Action::SelectLeft => {
            ensure_selection_started(&mut app.editor);
            app.editor.move_cursor(CursorMove::Back);
        }
        Action::SelectRight => {
            ensure_selection_started(&mut app.editor);
            app.editor.move_cursor(CursorMove::Forward);
        }
        Action::SelectUp => {
            ensure_selection_started(&mut app.editor);
            app.editor.move_cursor(CursorMove::Up);
        }
        Action::SelectDown => {
            ensure_selection_started(&mut app.editor);
            app.editor.move_cursor(CursorMove::Down);
        }
        Action::SelectLineStart => {
            ensure_selection_started(&mut app.editor);
            app.editor.move_cursor(CursorMove::Head);
        }
        Action::SelectLineEnd => {
            ensure_selection_started(&mut app.editor);
            app.editor.move_cursor(CursorMove::End);
        }
        Action::StartSelection => {
            app.editor.start_selection();
        }
        Action::CancelSelection => {
            app.editor.cancel_selection();
        }
        Action::SelectLine => {
            app.editor.move_cursor(CursorMove::Head);
            app.editor.start_selection();
            app.editor.move_cursor(CursorMove::End);
        }
        Action::Bold => {
            markdown::wrap_selection_or_word(&mut app.editor, "**", "**");
            app.set_status("Bold");
            modified = true;
        }
        Action::Italic => {
            markdown::wrap_selection_or_word(&mut app.editor, "*", "*");
            app.set_status("Italic");
            modified = true;
        }
        Action::Strikethrough => {
            markdown::wrap_selection_or_word(&mut app.editor, "~~", "~~");
            app.set_status("Strikethrough");
            modified = true;
        }
        Action::InlineCode => {
            markdown::wrap_selection_or_word(&mut app.editor, "`", "`");
            app.set_status("Inline code");
            modified = true;
        }
        Action::CodeBlock => {
            markdown::insert_code_block(&mut app.editor);
            app.set_status("Code block");
            modified = true;
        }
        Action::Link => {
            markdown::insert_link(&mut app.editor);
            app.set_status("Link");
            modified = true;
        }
        Action::HorizontalRule => {
            markdown::insert_hr(&mut app.editor);
            app.set_status("Horizontal rule");
            modified = true;
        }
        Action::Heading1 => {
            markdown::set_heading(&mut app.editor, 1);
            modified = true;
        }
        Action::Heading2 => {
            markdown::set_heading(&mut app.editor, 2);
            modified = true;
        }
        Action::Heading3 => {
            markdown::set_heading(&mut app.editor, 3);
            modified = true;
        }
        Action::Heading4 => {
            markdown::set_heading(&mut app.editor, 4);
            modified = true;
        }
        Action::Heading5 => {
            markdown::set_heading(&mut app.editor, 5);
            modified = true;
        }
        Action::Heading6 => {
            markdown::set_heading(&mut app.editor, 6);
            modified = true;
        }
        Action::ClearHeading => {
            markdown::set_heading(&mut app.editor, 0);
            modified = true;
        }
        Action::BulletList => {
            markdown::toggle_list_prefix(&mut app.editor, "- ");
            modified = true;
        }
        Action::OrderedList => {
            markdown::toggle_list_prefix(&mut app.editor, "1. ");
            modified = true;
        }
        Action::Blockquote => {
            markdown::toggle_blockquote(&mut app.editor);
            modified = true;
        }
        Action::VimEnterInsert => app.vim_set_mode(crate::app::VimMode::Insert),
        Action::VimEnterInsertAfter => {
            app.editor.move_cursor(CursorMove::Forward);
            app.vim_set_mode(crate::app::VimMode::Insert);
        }
        Action::VimEnterInsertLineStart => {
            app.editor.move_cursor(CursorMove::Head);
            app.vim_set_mode(crate::app::VimMode::Insert);
        }
        Action::VimEnterInsertLineEnd => {
            app.editor.move_cursor(CursorMove::End);
            app.vim_set_mode(crate::app::VimMode::Insert);
        }
        Action::VimEnterNormal => {
            app.vim_set_mode(crate::app::VimMode::Normal);
            app.editor.cancel_selection();
        }
        Action::VimEnterVisual => {
            app.editor.start_selection();
            app.vim_set_mode(crate::app::VimMode::Visual);
        }
        Action::VimEnterVisualLine => {
            app.editor.move_cursor(CursorMove::Head);
            app.editor.start_selection();
            app.editor.move_cursor(CursorMove::End);
            app.vim_set_mode(crate::app::VimMode::Visual);
        }
        Action::VimOpenLineBelow => {
            app.editor.move_cursor(CursorMove::End);
            app.editor.insert_newline();
            app.vim_set_mode(crate::app::VimMode::Insert);
            modified = true;
        }
        Action::VimOpenLineAbove => {
            app.editor.move_cursor(CursorMove::Head);
            app.editor.insert_newline();
            app.editor.move_cursor(CursorMove::Up);
            app.vim_set_mode(crate::app::VimMode::Insert);
            modified = true;
        }
        Action::VimYankLine => {
            let row = app.editor.cursor().0;
            let line = app.editor.lines()[row].clone();
            app.editor.set_yank_text(format!("{line}\n"));
            app.set_status("Yanked line");
        }
        Action::VimDeleteLine => {
            let row = app.editor.cursor().0;
            let line = app.editor.lines()[row].clone();
            app.editor.set_yank_text(format!("{line}\n"));
            app.editor.move_cursor(CursorMove::Head);
            app.editor.delete_line_by_end();
            app.editor.delete_newline();
            modified = true;
        }
        Action::VimPasteAfter => {
            app.editor.paste();
            modified = true;
        }
        Action::VimReplaceChar => {
            app.vim_pending_replace = true;
            app.set_status("Replace: type a character");
        }
        Action::VimExCommand => {
            app.start_vim_ex();
        }
        Action::NanoCutLine => {
            let row = app.editor.cursor().0;
            let line = app.editor.lines()[row].clone();
            app.editor.set_yank_text(format!("{line}\n"));
            app.editor.move_cursor(CursorMove::Head);
            app.editor.delete_line_by_end();
            app.editor.delete_newline();
            app.set_status("Cut line");
            modified = true;
        }
        Action::NanoUncut => {
            app.editor.paste();
            app.set_status("Pasted");
            modified = true;
        }
        Action::NanoWhereIs => app.start_search(),
        Action::NanoExit => app.request_quit(),
        Action::NanoWriteOut => app.start_save_as(),
        Action::NanoReadFile => app.start_open(),
        Action::NoOp => {}
    }
    if modified {
        app.mark_modified();
    }
    modified
}

fn ensure_selection_started(editor: &mut tui_textarea::TextArea<'static>) {
    if editor.selection_range().is_none() {
        editor.start_selection();
    }
}

/// Indent or outdent a line by one level. `indent_unit` is e.g. `"    "` for
/// 4-space indentation or `"\t"` for tabs.
fn indent_one_line(line: &str, indent_unit: &str, indent: bool) -> String {
    if indent {
        format!("{indent_unit}{line}")
    } else {
        // Outdent: remove up to one tab or up to indent_unit.len() leading
        // spaces (whichever applies first).
        if let Some(rest) = line.strip_prefix('\t') {
            return rest.to_string();
        }
        let mut to_strip = 0;
        for (i, c) in line.char_indices().take(indent_unit.len()) {
            if c == ' ' {
                to_strip = i + 1;
            } else {
                break;
            }
        }
        line[to_strip..].to_string()
    }
}

fn indent_unit_for(app: &crate::app::App) -> String {
    use crate::app::IndentMode;
    match app.indent_mode {
        IndentMode::Tabs => "\t".to_string(),
        IndentMode::Spaces(n) => " ".repeat(n as usize),
    }
}

/// Indent or outdent the current line, or each line in the selection.
fn indent_selection(app: &mut crate::app::App, indent: bool) {
    use tui_textarea::CursorMove;
    let unit = indent_unit_for(app);

    // Determine range of lines to affect
    let (start_row, end_row) = if let Some(((srow, _), (erow, ecol))) = app.editor.selection_range()
    {
        let e = if ecol == 0 && erow > srow {
            erow - 1
        } else {
            erow
        };
        (srow, e)
    } else {
        let r = app.editor.cursor().0;
        (r, r)
    };

    // Apply to each line
    let mut lines = app.editor.lines().to_vec();
    for r in start_row..=end_row {
        if let Some(line) = lines.get(r).cloned() {
            lines[r] = indent_one_line(&line, &unit, indent);
        }
    }

    // Replace all content
    let cursor_row = app.editor.cursor().0;
    let cursor_col = app.editor.cursor().1;
    app.editor.select_all();
    app.editor.cut();
    let joined = lines.join("\n");
    app.editor.insert_str(joined);

    // Restore cursor approximately
    let max = lines.len().saturating_sub(1);
    let r = cursor_row.min(max);
    let c = cursor_col;
    app.editor.move_cursor(CursorMove::Jump(r as u16, c as u16));
}

/// Move the current line or selected line block up (delta = -1) or down (+1).
fn move_lines(app: &mut crate::app::App, delta: i32) {
    use tui_textarea::CursorMove;

    let lines_count = app.editor.lines().len();
    if lines_count <= 1 {
        return;
    }

    let (start_row, end_row) = if let Some(((srow, _), (erow, ecol))) = app.editor.selection_range()
    {
        let e = if ecol == 0 && erow > srow {
            erow - 1
        } else {
            erow
        };
        (srow, e)
    } else {
        let r = app.editor.cursor().0;
        (r, r)
    };

    let new_start = start_row as i32 + delta;
    let new_end = end_row as i32 + delta;
    if new_start < 0 || new_end >= lines_count as i32 {
        return;
    }

    let mut lines = app.editor.lines().to_vec();
    if delta < 0 {
        // Move block up: swap with line above
        for _ in 0..(-delta) {
            for r in start_row..=end_row {
                lines.swap(r - 1, r);
            }
        }
    } else {
        for _ in 0..delta {
            for r in (start_row..=end_row).rev() {
                lines.swap(r, r + 1);
            }
        }
    }

    let cursor_row = (app.editor.cursor().0 as i32 + delta) as usize;
    let cursor_col = app.editor.cursor().1;
    app.editor.select_all();
    app.editor.cut();
    let len_after = lines.len();
    app.editor.insert_str(lines.join("\n"));
    let r = cursor_row.min(len_after.saturating_sub(1));
    app.editor
        .move_cursor(CursorMove::Jump(r as u16, cursor_col as u16));
}

fn duplicate_line(app: &mut crate::app::App) {
    use tui_textarea::CursorMove;
    let row = app.editor.cursor().0;
    let line = app.editor.lines()[row].clone();
    app.editor.move_cursor(CursorMove::End);
    app.editor.insert_newline();
    app.editor.insert_str(&line);
}
