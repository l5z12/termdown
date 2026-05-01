//! Top-level key dispatcher. Routes events through the active keymap to
//! atomic actions in `crate::action`. Vim-mode multi-key sequences (like
//! `gg`, `dd`, `yy`) are buffered here.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use tui_textarea::{CursorMove, Scrolling};

use crate::action::{self, Action};
use crate::app::{App, ConfirmAction, Mode, PromptKind, VimMode};
use crate::config::{DisplayMode, KeybindMode};
use crate::keymap::{self, Keymap};

pub fn handle_key(app: &mut App, key: KeyEvent) {
    match app.mode.clone() {
        Mode::Help => {
            app.mode = Mode::Editing;
        }
        Mode::Confirm(action) => handle_confirm_key(app, key, action),
        Mode::Prompt(kind) => handle_prompt_key(app, key, kind),
        Mode::DocPicker => handle_doc_picker_key(app, key),
        Mode::Editing => handle_editing_key(app, key),
    }
}

fn handle_doc_picker_key(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Esc => {
            app.mode = Mode::Editing;
            app.set_status("Cancelled");
        }
        KeyCode::Up => {
            app.doc_picker_sel = app.doc_picker_sel.saturating_sub(1);
        }
        KeyCode::Down => {
            let max = app.doc_count().saturating_sub(1);
            app.doc_picker_sel = (app.doc_picker_sel + 1).min(max);
        }
        KeyCode::Home => {
            app.doc_picker_sel = 0;
        }
        KeyCode::End => {
            app.doc_picker_sel = app.doc_count().saturating_sub(1);
        }
        KeyCode::Enter => {
            let target = app.doc_picker_sel;
            app.mode = Mode::Editing;
            app.switch_doc(target);
        }
        _ => {}
    }
}

fn handle_editing_key(app: &mut App, key: KeyEvent) {
    // Pending vim "r<x>" replace
    if app.vim_pending_replace {
        if let KeyCode::Char(c) = key.code {
            app.editor.delete_next_char();
            app.editor.insert_char(c);
            app.editor.move_cursor(tui_textarea::CursorMove::Back);
            app.mark_modified();
            app.set_status(&format!("Replaced with '{c}'"));
        }
        app.vim_pending_replace = false;
        return;
    }

    // Vim normal/visual multi-key sequences
    if app.keybind_mode == KeybindMode::Vim
        && (app.vim_mode == VimMode::Normal || app.vim_mode == VimMode::Visual)
        && handle_vim_sequences(app, key)
    {
        return;
    }

    // Build active keymap and look up
    let map = keymap::active_for(app.keybind_mode, app.vim_mode, &app.config);
    if let Some(act) = map.lookup(key) {
        let prev_mode = app.vim_mode;
        let _changed = action::execute(app, act);
        // In vim visual mode, a movement extends selection — we keep visual
        // until Esc. After certain actions (yank/cut), we automatically go
        // back to normal mode.
        if app.keybind_mode == KeybindMode::Vim
            && prev_mode == VimMode::Visual
            && matches!(
                act,
                Action::Copy
                    | Action::Cut
                    | Action::Bold
                    | Action::Italic
                    | Action::Strikethrough
                    | Action::InlineCode
            )
        {
            app.vim_set_mode(VimMode::Normal);
        }
        return;
    }

    // No mapping. In vim normal/visual, swallow unknown keys (don't insert).
    if app.keybind_mode == KeybindMode::Vim
        && (app.vim_mode == VimMode::Normal || app.vim_mode == VimMode::Visual)
    {
        return;
    }

    // Default/Nano/Insert: pass through to text area for typing/editing.
    if app.editor_input(key) {
        app.mark_modified();
    }
}

/// Handle vim multi-key sequences (gg, dd, yy, dw, etc.). Returns true if
/// the key was consumed by the sequence machinery.
fn handle_vim_sequences(app: &mut App, key: KeyEvent) -> bool {
    let KeyCode::Char(c) = key.code else {
        // non-char in pending state? clear pending
        if !app.vim_pending.is_empty() {
            app.vim_pending.clear();
        }
        return false;
    };
    if key.modifiers.contains(KeyModifiers::CONTROL) || key.modifiers.contains(KeyModifiers::ALT) {
        return false;
    }

    // Currently buffered prefix
    if app.vim_pending.is_empty() {
        // Check if this char *starts* a sequence we care about
        if matches!(c, 'g' | 'd' | 'y' | 'c') {
            app.vim_pending.push(c);
            return true;
        }
        return false;
    }

    // We have a pending char — try to complete a 2-key sequence
    let combo = format!("{}{}", app.vim_pending, c);
    app.vim_pending.clear();
    match combo.as_str() {
        "gg" => {
            action::execute(app, Action::MoveDocStart);
        }
        "dd" => {
            action::execute(app, Action::VimDeleteLine);
        }
        "yy" => {
            action::execute(app, Action::VimYankLine);
        }
        "dw" => {
            action::execute(app, Action::DeleteWord);
        }
        "cc" => {
            action::execute(app, Action::VimDeleteLine);
            app.vim_set_mode(VimMode::Insert);
        }
        "cw" => {
            action::execute(app, Action::DeleteWord);
            app.vim_set_mode(VimMode::Insert);
        }
        _ => {
            // Unknown 2-key combo: ignore
            app.set_status(&format!("vim: unknown sequence '{combo}'"));
        }
    }
    true
}

fn handle_prompt_key(app: &mut App, key: KeyEvent, kind: PromptKind) {
    match key.code {
        KeyCode::Esc => app.cancel_prompt(),
        KeyCode::Enter => app.submit_prompt(kind),
        KeyCode::Backspace => {
            app.prompt_input.pop();
        }
        KeyCode::Char(c)
            if !key.modifiers.contains(KeyModifiers::CONTROL)
                && !key.modifiers.contains(KeyModifiers::ALT) =>
        {
            app.prompt_input.push(c);
        }
        _ => {}
    }
}

fn handle_confirm_key(app: &mut App, key: KeyEvent, action: ConfirmAction) {
    match key.code {
        KeyCode::Char('y') | KeyCode::Char('Y') => app.confirm_yes(action),
        KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => app.confirm_no(action),
        _ => {}
    }
}

/// For tests: peek at the active keymap without consuming a key.
pub fn current_keymap(app: &App) -> Keymap {
    keymap::active_for(app.keybind_mode, app.vim_mode, &app.config)
}

/// Maximum gap between successive clicks that still counts as a multi-click,
/// matching the "slow click" timeout in microsoft/edit (~340-400ms).
const MULTI_CLICK_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(400);
/// Maximum cell drift between successive clicks (otherwise the count resets).
const MULTI_CLICK_POS_TOLERANCE: u16 = 2;

/// Top-level mouse event dispatcher. Handles click → cursor, drag → select,
/// scroll wheel, multi-click word/line/all selection, shift-click extend, and
/// drag-past-edge auto-scroll setup.
pub fn handle_mouse(app: &mut App, event: MouseEvent) {
    // Modal-like overlays: handle dialog button clicks and click-outside dismissal.
    match app.mode.clone() {
        Mode::Help => {
            if matches!(event.kind, MouseEventKind::Down(_)) {
                app.mode = Mode::Editing;
            }
            return;
        }
        Mode::Confirm(action) => {
            if matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) {
                handle_confirm_click(app, event, action);
            }
            return;
        }
        Mode::Prompt(kind) => {
            if matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) {
                handle_prompt_click(app, event, kind);
            }
            return;
        }
        Mode::DocPicker => {
            handle_doc_picker_mouse(app, event);
            return;
        }
        Mode::Editing => {}
    }

    match event.kind {
        MouseEventKind::Down(MouseButton::Left) => mouse_left_down(app, event),
        MouseEventKind::Drag(MouseButton::Left) => mouse_left_drag(app, event),
        MouseEventKind::Up(MouseButton::Left) => {
            app.mouse_dragging = false;
            app.drag_auto_scroll = 0;
        }
        MouseEventKind::ScrollUp => mouse_scroll(app, -3),
        MouseEventKind::ScrollDown => mouse_scroll(app, 3),
        MouseEventKind::ScrollLeft => mouse_scroll_h(app, -3),
        MouseEventKind::ScrollRight => mouse_scroll_h(app, 3),
        _ => {}
    }
}

fn handle_doc_picker_mouse(app: &mut App, event: MouseEvent) {
    match event.kind {
        MouseEventKind::ScrollUp => {
            app.doc_picker_sel = app.doc_picker_sel.saturating_sub(1);
        }
        MouseEventKind::ScrollDown => {
            let max = app.doc_count().saturating_sub(1);
            app.doc_picker_sel = (app.doc_picker_sel + 1).min(max);
        }
        MouseEventKind::Down(MouseButton::Left) => {
            // Click a row: switch directly. Click outside dialog: cancel.
            for (i, r) in app.doc_picker_rows.clone().iter().enumerate() {
                if rect_contains(r, event.column, event.row) {
                    app.mode = Mode::Editing;
                    app.switch_doc(i);
                    return;
                }
            }
            if let Some(d) = app.dialog_rect
                && !rect_contains(&d, event.column, event.row)
            {
                app.mode = Mode::Editing;
                app.set_status("Cancelled");
            }
        }
        _ => {}
    }
}

fn handle_confirm_click(app: &mut App, event: MouseEvent, action: ConfirmAction) {
    let pt = (event.column, event.row);
    if let Some(r) = app.btn_yes
        && rect_contains(&r, pt.0, pt.1)
    {
        app.confirm_yes(action);
        return;
    }
    if let Some(r) = app.btn_no
        && rect_contains(&r, pt.0, pt.1)
    {
        app.confirm_no(action);
        return;
    }
    // Click outside the dialog → cancel (treat as No).
    if let Some(d) = app.dialog_rect
        && !rect_contains(&d, pt.0, pt.1)
    {
        app.confirm_no(action);
    }
}

fn handle_prompt_click(app: &mut App, event: MouseEvent, kind: PromptKind) {
    let pt = (event.column, event.row);
    if let Some(r) = app.btn_ok
        && rect_contains(&r, pt.0, pt.1)
    {
        app.submit_prompt(kind);
        return;
    }
    if let Some(r) = app.btn_cancel
        && rect_contains(&r, pt.0, pt.1)
    {
        app.cancel_prompt();
        return;
    }
    if let Some(d) = app.dialog_rect
        && !rect_contains(&d, pt.0, pt.1)
    {
        app.cancel_prompt();
    }
}

fn mouse_left_down(app: &mut App, event: MouseEvent) {
    let Some(area) = app.editor_area else { return };
    if !rect_contains(&area, event.column, event.row) {
        return;
    }

    // Multi-click detection: increment if recent + close, else reset.
    let now = std::time::Instant::now();
    let close_in_time = app
        .last_click_time
        .map(|t| now.duration_since(t) < MULTI_CLICK_TIMEOUT)
        .unwrap_or(false);
    let dx = event.column.abs_diff(app.last_click_pos.0);
    let dy = event.row.abs_diff(app.last_click_pos.1);
    let close_in_pos = dx <= MULTI_CLICK_POS_TOLERANCE && dy <= MULTI_CLICK_POS_TOLERANCE;
    if close_in_time && close_in_pos {
        app.click_count = app.click_count.saturating_add(1);
    } else {
        app.click_count = 1;
    }
    app.last_click_time = Some(now);
    app.last_click_pos = (event.column, event.row);

    let shift = event.modifiers.contains(KeyModifiers::SHIFT);

    if shift {
        // Extend selection from current cursor to click point.
        if app.editor.selection_range().is_none() {
            app.editor.start_selection();
        }
        move_cursor_to_screen_pos(app, area, event.column, event.row);
        // Don't engage drag-tracking on shift-click; it's a one-shot extension.
        app.mouse_dragging = false;
        return;
    }

    // First place the cursor at the click point.
    app.editor.cancel_selection();
    move_cursor_to_screen_pos(app, area, event.column, event.row);

    match app.click_count {
        1 => {
            // Single click: position cursor and arm dragging.
            app.mouse_dragging = true;
        }
        2 => {
            // Double-click: select word at cursor.
            select_word_at_cursor(app);
            // Allow extending the selection by continuing to drag.
            app.mouse_dragging = true;
        }
        3 => {
            // Triple-click: select line at cursor.
            select_line_at_cursor(app);
            app.mouse_dragging = true;
        }
        _ => {
            // 4+: select all.
            app.editor.select_all();
            app.mouse_dragging = false;
        }
    }

    if app.keybind_mode == KeybindMode::Vim && app.click_count >= 2 {
        app.vim_set_mode(VimMode::Visual);
    }
}

fn select_word_at_cursor(app: &mut App) {
    let (row, col) = app.editor.cursor();
    let line = app.editor.lines()[row].clone();
    if let Some((start, end)) = word_boundaries(&line, col) {
        app.editor
            .move_cursor(CursorMove::Jump(row as u16, start as u16));
        app.editor.start_selection();
        app.editor
            .move_cursor(CursorMove::Jump(row as u16, end as u16));
    }
}

fn select_line_at_cursor(app: &mut App) {
    app.editor.move_cursor(CursorMove::Head);
    app.editor.start_selection();
    app.editor.move_cursor(CursorMove::End);
}

/// Word boundaries at character index `col` on a line. Words are alphanumeric
/// plus `_` and `-` runs.
/// Whitespace expands to whitespace runs (so double-clicking in whitespace
/// selects the whitespace block, matching most editors).
fn word_boundaries(line: &str, col: usize) -> Option<(usize, usize)> {
    let chars: Vec<char> = line.chars().collect();
    if chars.is_empty() {
        return None;
    }
    let pos = col.min(chars.len().saturating_sub(1));
    let c = chars[pos];

    let class = |x: char| -> u8 {
        if x.is_alphanumeric() || x == '_' || x == '-' {
            1
        } else if x.is_whitespace() {
            2
        } else {
            3
        }
    };
    let target = class(c);

    let mut start = pos;
    while start > 0 && class(chars[start - 1]) == target {
        start -= 1;
    }
    let mut end = pos;
    while end < chars.len() && class(chars[end]) == target {
        end += 1;
    }
    Some((start, end))
}

fn mouse_left_drag(app: &mut App, event: MouseEvent) {
    let Some(area) = app.editor_area else { return };
    if !app.mouse_dragging {
        if !rect_contains(&area, event.column, event.row) {
            return;
        }
        app.editor.cancel_selection();
        move_cursor_to_screen_pos(app, area, event.column, event.row);
        app.editor.start_selection();
        app.mouse_dragging = true;
    } else if app.editor.selection_range().is_none() {
        app.editor.start_selection();
    }

    app.drag_last_pos = (event.column, event.row);

    // If drag is past the editor's vertical viewport, set up auto-scroll
    // with variable speed (mirroring microsoft/edit's [-9, -3, -1, 1, 3, 9]).
    let inner_y = area.y + 1;
    let inner_h = area.height.saturating_sub(2);
    let dy = if event.row < inner_y {
        let dist = inner_y.saturating_sub(event.row);
        if dist >= 6 {
            -9
        } else if dist >= 3 {
            -3
        } else {
            -1
        }
    } else if event.row >= inner_y.saturating_add(inner_h) {
        let dist = event.row + 1 - (inner_y + inner_h);
        if dist >= 6 {
            9
        } else if dist >= 3 {
            3
        } else {
            1
        }
    } else {
        0
    };
    app.drag_auto_scroll = dy;

    if dy == 0 {
        // In bounds: just move cursor to where the drag is.
        move_cursor_to_screen_pos(app, area, event.column, event.row);
    } else {
        // Past edge: clamp to nearest in-bounds row but keep column from drag.
        let clamped_y = event.row.clamp(inner_y, inner_y + inner_h - 1);
        move_cursor_to_screen_pos(app, area, event.column, clamped_y);
    }

    if app.keybind_mode == KeybindMode::Vim && app.vim_mode != VimMode::Visual {
        app.vim_set_mode(VimMode::Visual);
    }
}

/// Apply one tick of drag-past-edge auto-scroll. Called from the main loop
/// while no event has arrived but `app.drag_auto_scroll != 0`.
pub fn tick_auto_scroll(app: &mut App) {
    let delta = app.drag_auto_scroll;
    if delta == 0 || !app.mouse_dragging {
        return;
    }
    // Ensure selection is started so cursor moves extend it.
    if app.editor.selection_range().is_none() {
        app.editor.start_selection();
    }
    // Move cursor by delta rows (this also auto-scrolls textarea modes).
    let abs = delta.unsigned_abs();
    for _ in 0..abs {
        if delta > 0 {
            app.editor.move_cursor(CursorMove::Down);
        } else {
            app.editor.move_cursor(CursorMove::Up);
        }
    }
    // Update inline-mode scroll explicitly.
    if app.display_mode == DisplayMode::Inline {
        let max = app.editor.lines().len().saturating_sub(1);
        if delta > 0 {
            app.inline_scroll = (app.inline_scroll + abs as usize).min(max);
        } else {
            app.inline_scroll = app.inline_scroll.saturating_sub(abs as usize);
        }
    } else if let Some(area) = app.editor_area {
        let inner_h = area.height.saturating_sub(2) as usize;
        app.fix_textarea_viewport(inner_h);
    }
}

fn mouse_scroll(app: &mut App, delta: i16) {
    match app.display_mode {
        DisplayMode::Inline => {
            let max = app.editor.lines().len().saturating_sub(1);
            if delta > 0 {
                app.inline_scroll = (app.inline_scroll + delta as usize).min(max);
            } else {
                app.inline_scroll = app.inline_scroll.saturating_sub((-delta) as usize);
            }
        }
        _ => {
            app.editor.scroll(Scrolling::Delta {
                rows: delta,
                cols: 0,
            });
            // Keep our shadow viewport in sync.
            if delta > 0 {
                app.editor_viewport_top = app.editor_viewport_top.saturating_add(delta as usize);
            } else {
                app.editor_viewport_top = app.editor_viewport_top.saturating_sub((-delta) as usize);
            }
            // Clamp to a sensible max
            let max = app.editor.lines().len().saturating_sub(1);
            if app.editor_viewport_top > max {
                app.editor_viewport_top = max;
            }
        }
    }
}

fn mouse_scroll_h(app: &mut App, delta: i16) {
    if app.display_mode != DisplayMode::Inline {
        app.editor.scroll(Scrolling::Delta {
            rows: 0,
            cols: delta,
        });
    }
}

fn rect_contains(r: &Rect, x: u16, y: u16) -> bool {
    x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height
}

/// Translate (screen_x, screen_y) into a buffer (row, col) and jump the
/// cursor there. Knows about borders, line-number gutter, and the active
/// scroll position for the current display mode.
fn move_cursor_to_screen_pos(app: &mut App, area: Rect, sx: u16, sy: u16) {
    // Inner area excludes the border.
    let inner_x = area.x + 1;
    let inner_y = area.y + 1;
    let inner_w = area.width.saturating_sub(2);
    let inner_h = area.height.saturating_sub(2);
    if inner_w == 0 || inner_h == 0 {
        return;
    }

    // Clamp inside inner.
    let rel_x = sx.saturating_sub(inner_x).min(inner_w.saturating_sub(1));
    let rel_y = sy.saturating_sub(inner_y).min(inner_h.saturating_sub(1));

    let (target_row, target_col) = match app.display_mode {
        DisplayMode::Inline => {
            // Inline mode renders one source line per terminal row; no gutter.
            let row = app.inline_scroll + rel_y as usize;
            let col = rel_x as usize;
            (row, col)
        }
        DisplayMode::Source | DisplayMode::Split => {
            // Subtract line-number gutter from x.
            let gutter = app.line_number_gutter();
            let col_pixel = if rel_x < gutter {
                0
            } else {
                (rel_x - gutter) as usize
            };
            let row = app.editor_viewport_top + rel_y as usize;
            (row, col_pixel)
        }
    };

    let lines = app.editor.lines();
    if lines.is_empty() {
        return;
    }
    let max_row = lines.len() - 1;
    let row = target_row.min(max_row);
    let line_len = lines[row].chars().count();
    let col = target_col.min(line_len);
    app.editor
        .move_cursor(CursorMove::Jump(row as u16, col as u16));
    // Update shadow viewport for textarea modes.
    if app.display_mode != DisplayMode::Inline {
        app.fix_textarea_viewport(inner_h as usize);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::DisplayMode;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn k(code: KeyCode, mods: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, mods)
    }

    fn vim_app() -> App {
        let mut a = App::new();
        a.set_keybind_mode(KeybindMode::Vim);
        a
    }

    fn nano_app() -> App {
        let mut a = App::new();
        a.set_keybind_mode(KeybindMode::Nano);
        a
    }

    // ---- Default mode ----

    #[test]
    fn default_ctrl_b_bolds_word() {
        let mut app = App::new();
        app.editor.insert_str("foo");
        app.editor.move_cursor(tui_textarea::CursorMove::Jump(0, 1));
        handle_key(&mut app, k(KeyCode::Char('b'), KeyModifiers::CONTROL));
        assert_eq!(app.editor.lines().join("\n"), "**foo**");
    }

    #[test]
    fn default_ctrl_p_opens_doc_picker() {
        let mut app = App::new();
        // With only one doc, picker shows a status message and stays in editing.
        handle_key(&mut app, k(KeyCode::Char('p'), KeyModifiers::CONTROL));
        // Add a second doc and try again.
        app.editor.insert_str("active");
        let _ = app.open_in_new_doc(std::path::Path::new("nonexistent-test"));
        handle_key(&mut app, k(KeyCode::Char('p'), KeyModifiers::CONTROL));
        assert!(matches!(app.mode, Mode::DocPicker));
    }

    #[test]
    fn default_ctrl_shift_p_cycles_display() {
        let mut app = App::new();
        let start = app.display_mode;
        handle_key(
            &mut app,
            k(
                KeyCode::Char('p'),
                KeyModifiers::CONTROL | KeyModifiers::SHIFT,
            ),
        );
        assert_ne!(app.display_mode, start);
    }

    // ---- Vim mode ----

    #[test]
    fn vim_starts_in_normal() {
        let app = vim_app();
        assert_eq!(app.vim_mode, VimMode::Normal);
    }

    #[test]
    fn vim_h_j_k_l_motion() {
        let mut app = vim_app();
        app.editor.insert_str("abc\ndef\nghi");
        app.editor.move_cursor(tui_textarea::CursorMove::Jump(0, 0));
        handle_key(&mut app, k(KeyCode::Char('l'), KeyModifiers::NONE));
        assert_eq!(app.editor.cursor(), (0, 1));
        handle_key(&mut app, k(KeyCode::Char('j'), KeyModifiers::NONE));
        assert_eq!(app.editor.cursor(), (1, 1));
        handle_key(&mut app, k(KeyCode::Char('h'), KeyModifiers::NONE));
        assert_eq!(app.editor.cursor(), (1, 0));
        handle_key(&mut app, k(KeyCode::Char('k'), KeyModifiers::NONE));
        assert_eq!(app.editor.cursor(), (0, 0));
    }

    #[test]
    fn vim_i_enters_insert() {
        let mut app = vim_app();
        handle_key(&mut app, k(KeyCode::Char('i'), KeyModifiers::NONE));
        assert_eq!(app.vim_mode, VimMode::Insert);
        // Now typing inserts text
        handle_key(&mut app, k(KeyCode::Char('h'), KeyModifiers::NONE));
        handle_key(&mut app, k(KeyCode::Char('i'), KeyModifiers::NONE));
        assert_eq!(app.editor.lines().join("\n"), "hi");
    }

    #[test]
    fn vim_esc_returns_to_normal() {
        let mut app = vim_app();
        handle_key(&mut app, k(KeyCode::Char('i'), KeyModifiers::NONE));
        handle_key(&mut app, k(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(app.vim_mode, VimMode::Normal);
    }

    #[test]
    fn vim_o_opens_line_below() {
        let mut app = vim_app();
        app.editor.insert_str("line");
        handle_key(&mut app, k(KeyCode::Char('o'), KeyModifiers::NONE));
        assert_eq!(app.vim_mode, VimMode::Insert);
        assert_eq!(app.editor.lines().len(), 2);
        assert_eq!(app.editor.cursor().0, 1);
    }

    #[test]
    fn vim_dd_deletes_line() {
        let mut app = vim_app();
        app.editor.insert_str("alpha\nbeta\ngamma");
        app.editor.move_cursor(tui_textarea::CursorMove::Jump(1, 0));
        handle_key(&mut app, k(KeyCode::Char('d'), KeyModifiers::NONE));
        handle_key(&mut app, k(KeyCode::Char('d'), KeyModifiers::NONE));
        let s = app.editor.lines().join("\n");
        assert!(!s.contains("beta"), "got: {s}");
    }

    #[test]
    fn vim_yy_then_p_pastes() {
        let mut app = vim_app();
        app.editor.insert_str("hello");
        app.editor.move_cursor(tui_textarea::CursorMove::Jump(0, 0));
        handle_key(&mut app, k(KeyCode::Char('y'), KeyModifiers::NONE));
        handle_key(&mut app, k(KeyCode::Char('y'), KeyModifiers::NONE));
        handle_key(&mut app, k(KeyCode::Char('p'), KeyModifiers::NONE));
        let s = app.editor.lines().join("\n");
        assert!(s.matches("hello").count() >= 2, "got: {s}");
    }

    #[test]
    fn vim_gg_goes_to_top() {
        let mut app = vim_app();
        app.editor.insert_str("a\nb\nc\nd");
        app.editor.move_cursor(tui_textarea::CursorMove::Jump(3, 0));
        handle_key(&mut app, k(KeyCode::Char('g'), KeyModifiers::NONE));
        handle_key(&mut app, k(KeyCode::Char('g'), KeyModifiers::NONE));
        assert_eq!(app.editor.cursor().0, 0);
    }

    #[test]
    fn vim_x_deletes_char() {
        let mut app = vim_app();
        app.editor.insert_str("abc");
        app.editor.move_cursor(tui_textarea::CursorMove::Jump(0, 0));
        handle_key(&mut app, k(KeyCode::Char('x'), KeyModifiers::NONE));
        assert_eq!(app.editor.lines().join("\n"), "bc");
    }

    #[test]
    fn vim_ex_w_saves() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v.md");
        let mut app = vim_app();
        app.editor.insert_str("hi vim");
        app.mark_modified();
        app.set_path(path.clone());
        handle_key(&mut app, k(KeyCode::Char(':'), KeyModifiers::NONE));
        for c in "w".chars() {
            handle_key(&mut app, k(KeyCode::Char(c), KeyModifiers::NONE));
        }
        handle_key(&mut app, k(KeyCode::Enter, KeyModifiers::NONE));
        let on_disk = std::fs::read_to_string(&path).unwrap();
        assert!(
            on_disk.starts_with("hi vim"),
            "missing content on disk: {on_disk:?}"
        );
    }

    #[test]
    fn vim_ex_q_clean_quits() {
        let mut app = vim_app();
        handle_key(&mut app, k(KeyCode::Char(':'), KeyModifiers::NONE));
        handle_key(&mut app, k(KeyCode::Char('q'), KeyModifiers::NONE));
        handle_key(&mut app, k(KeyCode::Enter, KeyModifiers::NONE));
        assert!(app.should_quit);
    }

    #[test]
    fn vim_ex_q_dirty_blocks() {
        let mut app = vim_app();
        app.editor.insert_str("x");
        app.mark_modified();
        handle_key(&mut app, k(KeyCode::Char(':'), KeyModifiers::NONE));
        handle_key(&mut app, k(KeyCode::Char('q'), KeyModifiers::NONE));
        handle_key(&mut app, k(KeyCode::Enter, KeyModifiers::NONE));
        assert!(!app.should_quit);
    }

    #[test]
    fn vim_ex_q_force_quits() {
        let mut app = vim_app();
        app.editor.insert_str("x");
        app.mark_modified();
        handle_key(&mut app, k(KeyCode::Char(':'), KeyModifiers::NONE));
        for c in "q!".chars() {
            handle_key(&mut app, k(KeyCode::Char(c), KeyModifiers::NONE));
        }
        handle_key(&mut app, k(KeyCode::Enter, KeyModifiers::NONE));
        assert!(app.should_quit);
    }

    #[test]
    fn vim_visual_mode_extends_selection() {
        let mut app = vim_app();
        app.editor.insert_str("hello");
        app.editor.move_cursor(tui_textarea::CursorMove::Jump(0, 0));
        handle_key(&mut app, k(KeyCode::Char('v'), KeyModifiers::NONE));
        assert_eq!(app.vim_mode, VimMode::Visual);
        handle_key(&mut app, k(KeyCode::Char('l'), KeyModifiers::NONE));
        handle_key(&mut app, k(KeyCode::Char('l'), KeyModifiers::NONE));
        assert!(app.editor.selection_range().is_some());
    }

    // ---- Nano mode ----

    #[test]
    fn nano_ctrl_x_quits() {
        let mut app = nano_app();
        handle_key(&mut app, k(KeyCode::Char('x'), KeyModifiers::CONTROL));
        assert!(app.should_quit);
    }

    #[test]
    fn nano_ctrl_o_starts_save_as() {
        let mut app = nano_app();
        handle_key(&mut app, k(KeyCode::Char('o'), KeyModifiers::CONTROL));
        assert!(matches!(app.mode, Mode::Prompt(PromptKind::SaveAs)));
    }

    #[test]
    fn nano_ctrl_w_starts_search() {
        let mut app = nano_app();
        handle_key(&mut app, k(KeyCode::Char('w'), KeyModifiers::CONTROL));
        assert!(matches!(app.mode, Mode::Prompt(PromptKind::Search)));
    }

    #[test]
    fn nano_ctrl_k_cuts_line() {
        let mut app = nano_app();
        app.editor.insert_str("first\nsecond\nthird");
        app.editor.move_cursor(tui_textarea::CursorMove::Jump(1, 0));
        handle_key(&mut app, k(KeyCode::Char('k'), KeyModifiers::CONTROL));
        let s = app.editor.lines().join("\n");
        assert!(!s.contains("second"), "got: {s}");
    }

    #[test]
    fn nano_typing_inserts_text() {
        let mut app = nano_app();
        for c in "hi".chars() {
            handle_key(&mut app, k(KeyCode::Char(c), KeyModifiers::NONE));
        }
        assert_eq!(app.editor.lines().join("\n"), "hi");
    }

    // ---- Display mode ----

    #[test]
    fn display_mode_cycles() {
        let mut app = App::new();
        app.display_mode = DisplayMode::Source;
        app.cycle_display_mode();
        assert_eq!(app.display_mode, DisplayMode::Split);
        app.cycle_display_mode();
        assert_eq!(app.display_mode, DisplayMode::Inline);
        app.cycle_display_mode();
        assert_eq!(app.display_mode, DisplayMode::Source);
    }

    // ---- Mouse ----

    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    use ratatui::layout::Rect;

    fn me(kind: MouseEventKind, col: u16, row: u16) -> MouseEvent {
        MouseEvent {
            kind,
            column: col,
            row,
            modifiers: KeyModifiers::NONE,
        }
    }

    #[test]
    fn mouse_click_in_inline_jumps_cursor() {
        let mut app = App::new();
        app.display_mode = DisplayMode::Inline;
        app.editor.insert_str("alpha\nbeta\ngamma");
        app.editor.move_cursor(tui_textarea::CursorMove::Top);
        // Pretend the editor is drawn at (0,0,40,10). Inner = (1,1,38,8).
        app.editor_area = Some(Rect::new(0, 0, 40, 10));
        // Click row=3 (visible), col=2 — inner (1,1) so target row=2, col=1
        handle_mouse(&mut app, me(MouseEventKind::Down(MouseButton::Left), 2, 3));
        assert_eq!(app.editor.cursor(), (2, 1));
    }

    #[test]
    fn mouse_drag_in_inline_extends_selection() {
        let mut app = App::new();
        app.display_mode = DisplayMode::Inline;
        app.editor.insert_str("hello world");
        app.editor.move_cursor(tui_textarea::CursorMove::Top);
        app.editor_area = Some(Rect::new(0, 0, 40, 6));
        // Click at col 2 (rel 1), then drag to col 6 (rel 5)
        handle_mouse(&mut app, me(MouseEventKind::Down(MouseButton::Left), 2, 1));
        handle_mouse(&mut app, me(MouseEventKind::Drag(MouseButton::Left), 6, 1));
        assert!(app.editor.selection_range().is_some());
    }

    #[test]
    fn mouse_scroll_inline_changes_inline_scroll() {
        let mut app = App::new();
        app.display_mode = DisplayMode::Inline;
        for _ in 0..30 {
            app.editor.insert_str("line\n");
        }
        app.editor.move_cursor(tui_textarea::CursorMove::Top);
        app.editor_area = Some(Rect::new(0, 0, 40, 10));
        let before = app.inline_scroll;
        handle_mouse(&mut app, me(MouseEventKind::ScrollDown, 5, 5));
        assert!(app.inline_scroll > before);
        handle_mouse(&mut app, me(MouseEventKind::ScrollUp, 5, 5));
        handle_mouse(&mut app, me(MouseEventKind::ScrollUp, 5, 5));
        assert_eq!(app.inline_scroll, 0); // can't go below 0
    }

    #[test]
    fn mouse_click_outside_editor_is_ignored() {
        let mut app = App::new();
        app.display_mode = DisplayMode::Inline;
        app.editor.insert_str("hi");
        app.editor.move_cursor(tui_textarea::CursorMove::Jump(0, 0));
        app.editor_area = Some(Rect::new(10, 10, 20, 20));
        let before = app.editor.cursor();
        // Click well outside that rect
        handle_mouse(&mut app, me(MouseEventKind::Down(MouseButton::Left), 0, 0));
        // Cursor should not have moved
        assert_eq!(app.editor.cursor(), before);
    }

    #[test]
    fn mouse_click_in_source_accounts_for_line_number_gutter() {
        let mut app = App::new();
        app.display_mode = DisplayMode::Source;
        app.editor.insert_str("hello world\nhello world");
        app.editor.move_cursor(tui_textarea::CursorMove::Top);
        app.editor_area = Some(Rect::new(0, 0, 50, 8));
        // gutter for 2 lines: digits=1, +2 margins => 3 cols
        // Click at screen col 5 -> rel_x = 4, col_pixel = 4 - 3 = 1
        handle_mouse(&mut app, me(MouseEventKind::Down(MouseButton::Left), 5, 1));
        // row=0, col=1 (e of "hello")
        assert_eq!(app.editor.cursor(), (0, 1));
    }

    #[test]
    fn mouse_click_dismisses_help() {
        let mut app = App::new();
        app.mode = Mode::Help;
        handle_mouse(&mut app, me(MouseEventKind::Down(MouseButton::Left), 1, 1));
        assert!(matches!(app.mode, Mode::Editing));
    }

    #[test]
    fn vim_mouse_drag_enters_visual_mode() {
        let mut app = vim_app();
        app.display_mode = DisplayMode::Inline;
        app.editor.insert_str("hello world");
        app.editor.move_cursor(tui_textarea::CursorMove::Top);
        app.editor_area = Some(Rect::new(0, 0, 40, 6));
        handle_mouse(&mut app, me(MouseEventKind::Down(MouseButton::Left), 2, 1));
        handle_mouse(&mut app, me(MouseEventKind::Drag(MouseButton::Left), 6, 1));
        assert_eq!(app.vim_mode, VimMode::Visual);
    }

    // ---- Multi-click ----

    fn double_click(app: &mut App, col: u16, row: u16) {
        handle_mouse(app, me(MouseEventKind::Down(MouseButton::Left), col, row));
        handle_mouse(app, me(MouseEventKind::Up(MouseButton::Left), col, row));
        handle_mouse(app, me(MouseEventKind::Down(MouseButton::Left), col, row));
    }

    fn triple_click(app: &mut App, col: u16, row: u16) {
        for _ in 0..3 {
            handle_mouse(app, me(MouseEventKind::Down(MouseButton::Left), col, row));
            handle_mouse(app, me(MouseEventKind::Up(MouseButton::Left), col, row));
        }
    }

    #[test]
    fn double_click_selects_word() {
        let mut app = App::new();
        app.display_mode = DisplayMode::Inline;
        app.editor.insert_str("alpha beta gamma");
        app.editor.move_cursor(tui_textarea::CursorMove::Top);
        app.editor_area = Some(Rect::new(0, 0, 40, 6));
        // Click inside "beta" (chars 6..10), col 8 maps via inner offset 1 → 7
        // So we want screen col = 6 + 1 = 7 (inner.x=1). Click at col=8.
        double_click(&mut app, 8, 1);
        let sel = app.editor.selection_range().expect("selection");
        let ((sr, sc), (er, ec)) = sel;
        assert_eq!(sr, 0);
        assert_eq!(er, 0);
        // The word "beta" starts at col 6 and ends at col 10
        assert_eq!(sc, 6);
        assert_eq!(ec, 10);
    }

    #[test]
    fn triple_click_selects_line() {
        let mut app = App::new();
        app.display_mode = DisplayMode::Inline;
        app.editor.insert_str("first line here\nsecond line\n");
        app.editor.move_cursor(tui_textarea::CursorMove::Top);
        app.editor_area = Some(Rect::new(0, 0, 40, 6));
        // Click on line 0 — multiple times at the same spot
        for _ in 0..3 {
            handle_mouse(&mut app, me(MouseEventKind::Down(MouseButton::Left), 5, 1));
            handle_mouse(&mut app, me(MouseEventKind::Up(MouseButton::Left), 5, 1));
        }
        handle_mouse(&mut app, me(MouseEventKind::Down(MouseButton::Left), 5, 1));
        // After 4 clicks → click_count >= 4 → select_all
        assert!(app.editor.selection_range().is_some());
    }

    #[test]
    fn three_clicks_select_line() {
        let mut app = App::new();
        app.display_mode = DisplayMode::Inline;
        app.editor.insert_str("first line\nsecond line\n");
        app.editor.move_cursor(tui_textarea::CursorMove::Top);
        app.editor_area = Some(Rect::new(0, 0, 40, 6));
        triple_click(&mut app, 5, 1);
        let sel = app.editor.selection_range().expect("selection");
        let ((sr, sc), (er, ec)) = sel;
        assert_eq!(sr, 0);
        assert_eq!(er, 0);
        assert_eq!(sc, 0);
        assert_eq!(ec, "first line".len());
    }

    #[test]
    fn quad_click_selects_all() {
        let mut app = App::new();
        app.display_mode = DisplayMode::Inline;
        app.editor.insert_str("line 1\nline 2\nline 3");
        app.editor.move_cursor(tui_textarea::CursorMove::Top);
        app.editor_area = Some(Rect::new(0, 0, 40, 6));
        for _ in 0..4 {
            handle_mouse(&mut app, me(MouseEventKind::Down(MouseButton::Left), 2, 1));
            handle_mouse(&mut app, me(MouseEventKind::Up(MouseButton::Left), 2, 1));
        }
        // 4th click should select all
        handle_mouse(&mut app, me(MouseEventKind::Down(MouseButton::Left), 2, 1));
        let sel = app.editor.selection_range().expect("selection");
        let ((sr, sc), (er, _ec)) = sel;
        assert_eq!((sr, sc), (0, 0));
        assert_eq!(er, 2);
    }

    #[test]
    fn shift_click_extends_selection_from_cursor() {
        let mut app = App::new();
        app.display_mode = DisplayMode::Inline;
        app.editor.insert_str("hello world");
        app.editor.move_cursor(tui_textarea::CursorMove::Jump(0, 0));
        app.editor_area = Some(Rect::new(0, 0, 40, 6));
        // Shift+click at col 6 (inner offset 5 → "world")
        let mut ev = me(MouseEventKind::Down(MouseButton::Left), 6, 1);
        ev.modifiers = KeyModifiers::SHIFT;
        handle_mouse(&mut app, ev);
        let sel = app.editor.selection_range().expect("selection");
        assert_eq!(sel.0, (0, 0));
        assert_eq!(sel.1, (0, 5));
    }

    // ---- Auto-scroll on drag past edge ----

    #[test]
    fn drag_below_viewport_arms_auto_scroll_down() {
        let mut app = App::new();
        app.display_mode = DisplayMode::Inline;
        for _ in 0..30 {
            app.editor.insert_str("line\n");
        }
        app.editor.move_cursor(tui_textarea::CursorMove::Top);
        app.editor_area = Some(Rect::new(0, 1, 40, 5));
        // Down on inner row 0 (screen row 2)
        handle_mouse(&mut app, me(MouseEventKind::Down(MouseButton::Left), 2, 2));
        // Drag well below (screen row 20 — way past inner.y+inner.h = 6)
        handle_mouse(&mut app, me(MouseEventKind::Drag(MouseButton::Left), 5, 20));
        assert!(app.drag_auto_scroll > 0);
    }

    #[test]
    fn drag_above_viewport_arms_auto_scroll_up() {
        let mut app = App::new();
        app.display_mode = DisplayMode::Inline;
        for _ in 0..30 {
            app.editor.insert_str("line\n");
        }
        app.editor
            .move_cursor(tui_textarea::CursorMove::Jump(15, 0));
        app.editor_area = Some(Rect::new(0, 5, 40, 8));
        handle_mouse(&mut app, me(MouseEventKind::Down(MouseButton::Left), 2, 8));
        // Drag above the editor (screen row 1 — far above inner.y=6)
        handle_mouse(&mut app, me(MouseEventKind::Drag(MouseButton::Left), 5, 1));
        assert!(app.drag_auto_scroll < 0);
    }

    #[test]
    fn auto_scroll_speed_increases_with_distance() {
        let mut app = App::new();
        app.display_mode = DisplayMode::Inline;
        for _ in 0..100 {
            app.editor.insert_str("line\n");
        }
        app.editor.move_cursor(tui_textarea::CursorMove::Top);
        app.editor_area = Some(Rect::new(0, 1, 40, 5));
        handle_mouse(&mut app, me(MouseEventKind::Down(MouseButton::Left), 2, 2));

        // 1 row past edge → speed 1
        handle_mouse(&mut app, me(MouseEventKind::Drag(MouseButton::Left), 5, 7));
        let speed_near = app.drag_auto_scroll.abs();

        // 6 rows past edge → speed 9
        handle_mouse(&mut app, me(MouseEventKind::Drag(MouseButton::Left), 5, 12));
        let speed_far = app.drag_auto_scroll.abs();

        assert!(speed_far > speed_near, "near={speed_near}, far={speed_far}");
    }

    #[test]
    fn tick_auto_scroll_moves_cursor_down() {
        let mut app = App::new();
        app.display_mode = DisplayMode::Inline;
        for _ in 0..30 {
            app.editor.insert_str("line\n");
        }
        app.editor.move_cursor(tui_textarea::CursorMove::Top);
        app.editor_area = Some(Rect::new(0, 1, 40, 5));
        handle_mouse(&mut app, me(MouseEventKind::Down(MouseButton::Left), 2, 2));
        handle_mouse(&mut app, me(MouseEventKind::Drag(MouseButton::Left), 5, 20));
        let before = app.editor.cursor().0;
        tick_auto_scroll(&mut app);
        let after = app.editor.cursor().0;
        assert!(after > before, "cursor should advance: {before} -> {after}");
        assert!(app.editor.selection_range().is_some());
    }

    #[test]
    fn mouse_up_clears_auto_scroll() {
        let mut app = App::new();
        app.display_mode = DisplayMode::Inline;
        for _ in 0..30 {
            app.editor.insert_str("line\n");
        }
        app.editor_area = Some(Rect::new(0, 1, 40, 5));
        handle_mouse(&mut app, me(MouseEventKind::Down(MouseButton::Left), 2, 2));
        handle_mouse(&mut app, me(MouseEventKind::Drag(MouseButton::Left), 5, 20));
        assert_ne!(app.drag_auto_scroll, 0);
        handle_mouse(&mut app, me(MouseEventKind::Up(MouseButton::Left), 5, 20));
        assert_eq!(app.drag_auto_scroll, 0);
        assert!(!app.mouse_dragging);
    }

    // ---- Dialog clicks ----

    #[test]
    fn confirm_yes_button_click_confirms() {
        let mut app = App::new();
        app.editor.insert_str("x");
        app.mark_modified();
        app.request_quit();
        assert!(matches!(app.mode, Mode::Confirm(_)));
        // Pretend Yes button is rendered at (10..15, 5)
        app.dialog_rect = Some(Rect::new(0, 0, 30, 8));
        app.btn_yes = Some(Rect::new(10, 5, 5, 1));
        app.btn_no = Some(Rect::new(20, 5, 5, 1));
        handle_mouse(&mut app, me(MouseEventKind::Down(MouseButton::Left), 12, 5));
        assert!(app.should_quit);
    }

    #[test]
    fn confirm_no_button_click_cancels() {
        let mut app = App::new();
        app.editor.insert_str("x");
        app.mark_modified();
        app.request_quit();
        app.dialog_rect = Some(Rect::new(0, 0, 30, 8));
        app.btn_yes = Some(Rect::new(10, 5, 5, 1));
        app.btn_no = Some(Rect::new(20, 5, 5, 1));
        handle_mouse(&mut app, me(MouseEventKind::Down(MouseButton::Left), 22, 5));
        assert!(!app.should_quit);
        assert!(matches!(app.mode, Mode::Editing));
    }

    #[test]
    fn confirm_outside_click_cancels() {
        let mut app = App::new();
        app.editor.insert_str("x");
        app.mark_modified();
        app.request_quit();
        app.dialog_rect = Some(Rect::new(10, 5, 20, 5));
        app.btn_yes = Some(Rect::new(15, 8, 5, 1));
        app.btn_no = Some(Rect::new(22, 8, 5, 1));
        // Click outside the dialog at (1, 1)
        handle_mouse(&mut app, me(MouseEventKind::Down(MouseButton::Left), 1, 1));
        assert!(!app.should_quit);
        assert!(matches!(app.mode, Mode::Editing));
    }

    #[test]
    fn prompt_cancel_click_dismisses() {
        let mut app = App::new();
        app.start_save_as();
        app.dialog_rect = Some(Rect::new(0, 0, 40, 5));
        app.btn_ok = Some(Rect::new(10, 3, 6, 1));
        app.btn_cancel = Some(Rect::new(18, 3, 10, 1));
        handle_mouse(&mut app, me(MouseEventKind::Down(MouseButton::Left), 20, 3));
        assert!(matches!(app.mode, Mode::Editing));
    }

    #[test]
    fn prompt_outside_click_cancels() {
        let mut app = App::new();
        app.start_save_as();
        app.dialog_rect = Some(Rect::new(10, 5, 30, 5));
        app.btn_ok = Some(Rect::new(15, 8, 6, 1));
        app.btn_cancel = Some(Rect::new(22, 8, 10, 1));
        handle_mouse(&mut app, me(MouseEventKind::Down(MouseButton::Left), 1, 1));
        assert!(matches!(app.mode, Mode::Editing));
    }

    #[test]
    fn word_boundaries_alphanumeric() {
        let r = word_boundaries("alpha beta gamma", 7).unwrap();
        assert_eq!(r, (6, 10)); // "beta"
    }

    #[test]
    fn word_boundaries_punctuation_run() {
        let r = word_boundaries("a + b", 2).unwrap();
        assert_eq!(r, (2, 3)); // single "+"
    }

    #[test]
    fn word_boundaries_whitespace() {
        let r = word_boundaries("a   b", 2).unwrap();
        assert_eq!(r, (1, 4)); // 3-space run
    }
}
