use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use crossterm::event::KeyEvent;
use tui_textarea::{CursorMove, Input, TextArea};

use crate::config::{Config, DisplayMode, KeybindMode, ThemeSettings, parse_color};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    Crlf,
}

impl LineEnding {
    pub fn label(&self) -> &'static str {
        match self {
            LineEnding::Lf => "LF",
            LineEnding::Crlf => "CRLF",
        }
    }

    pub fn detect(content: &str) -> Self {
        if content.contains("\r\n") {
            LineEnding::Crlf
        } else {
            LineEnding::Lf
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            LineEnding::Lf => "\n",
            LineEnding::Crlf => "\r\n",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndentMode {
    Tabs,
    Spaces(u8),
}

impl IndentMode {
    pub fn label(&self) -> String {
        match self {
            IndentMode::Tabs => "Tabs".into(),
            IndentMode::Spaces(n) => format!("Spaces:{n}"),
        }
    }
}

fn make_editor(theme: &ThemeSettings) -> TextArea<'static> {
    let mut editor = TextArea::default();
    editor.set_line_number_style(
        ratatui::style::Style::default().fg(parse_color(&theme.line_numbers)),
    );
    editor
}

#[derive(Debug, Clone)]
pub enum Mode {
    Editing,
    Prompt(PromptKind),
    Help,
    Confirm(ConfirmAction),
    /// Document switcher modal — show list of open docs with selection.
    DocPicker,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptKind {
    Open,
    SaveAs,
    Search,
    Replace,
    ReplaceWith,
    Goto,
    /// Vim-style ex command (`:w`, `:q`, `:wq`, `:NN` for goto, `:e path`).
    VimEx,
}

impl PromptKind {
    pub fn label(&self) -> &'static str {
        match self {
            PromptKind::Open => "Open file",
            PromptKind::SaveAs => "Save as",
            PromptKind::Search => "Find",
            PromptKind::Replace => "Find (Replace)",
            PromptKind::ReplaceWith => "Replace with",
            PromptKind::Goto => "Goto line",
            PromptKind::VimEx => "Ex command",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmAction {
    QuitDirty,
    NewDirty,
    OpenDirty,
    CloseDirty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VimMode {
    Normal,
    Insert,
    Visual,
}

impl VimMode {
    pub fn label(&self) -> &'static str {
        match self {
            VimMode::Normal => "N",
            VimMode::Insert => "I",
            VimMode::Visual => "V",
        }
    }
}

pub struct App {
    pub editor: TextArea<'static>,
    pub path: Option<PathBuf>,
    pub modified: bool,
    pub line_ending: LineEnding,
    pub indent_mode: IndentMode,
    pub overtype: bool,
    pub display_mode: DisplayMode,
    pub keybind_mode: KeybindMode,
    pub vim_mode: VimMode,
    /// Buffered keys for vim-style multi-key sequences (gg, dd, yy, etc.).
    pub vim_pending: String,
    pub vim_pending_replace: bool,
    pub mode: Mode,
    pub status: String,
    pub prompt_input: String,
    pub last_search: String,
    pub should_quit: bool,
    pub config: Config,
    /// Vertical scroll for our custom inline-preview widget.
    pub inline_scroll: usize,
    /// Last drawn editor area (used for mouse → cursor mapping).
    pub editor_area: Option<ratatui::layout::Rect>,
    /// Tracked top row of the textarea viewport. Mirrors tui-textarea's
    /// internal scroll so mouse clicks can map screen y → buffer row.
    pub editor_viewport_top: usize,
    /// True while user is dragging the mouse with left button held.
    pub mouse_dragging: bool,

    // ---- Multi-click state (double/triple/quad click) ----
    pub last_click_time: Option<std::time::Instant>,
    pub last_click_pos: (u16, u16),
    pub click_count: u8,

    // ---- Drag-past-edge auto-scroll ----
    /// Non-zero rows-per-tick when drag has gone outside the editor's vertical
    /// viewport. Polled in the main loop to drive smooth auto-scrolling.
    pub drag_auto_scroll: i16,
    /// Last drag position (kept up to date so auto-scroll can also extend
    /// the selection horizontally toward the cursor target).
    pub drag_last_pos: (u16, u16),

    // ---- Hit regions for dialog buttons (set during draw, consumed during
    // mouse click handling). ----
    pub dialog_rect: Option<ratatui::layout::Rect>,
    pub btn_yes: Option<ratatui::layout::Rect>,
    pub btn_no: Option<ratatui::layout::Rect>,
    pub btn_ok: Option<ratatui::layout::Rect>,
    pub btn_cancel: Option<ratatui::layout::Rect>,
    /// Hit-rects for each row in the doc picker modal (one entry per row,
    /// in display order — last entry is the currently active doc).
    pub doc_picker_rows: Vec<ratatui::layout::Rect>,
    /// Currently highlighted entry in the doc picker (index into the same
    /// flat order as `doc_picker_rows`).
    pub doc_picker_sel: usize,

    // ---- Multi-document support ----
    /// Inactive (background) documents. The active document state is on
    /// `App` directly; switching docs swaps state between this Vec and the
    /// active fields.
    pub other_docs: Vec<DocSnapshot>,

    // ---- Replace state ----
    /// The pattern that was used in the most recent replace operation
    /// (kept so Replace All / single-replace can re-find).
    pub replace_pattern: String,
    /// Replacement string for current replace operation.
    pub replace_with: String,
    /// Search options
    pub search_match_case: bool,
    pub search_whole_word: bool,
    pub search_regex: bool,
}

/// Snapshot of a document's per-buffer state that gets swapped in/out of
/// `App` when the user switches documents.
pub struct DocSnapshot {
    pub editor: TextArea<'static>,
    pub path: Option<PathBuf>,
    pub modified: bool,
    pub line_ending: LineEnding,
    pub indent_mode: IndentMode,
    pub overtype: bool,
    pub inline_scroll: usize,
    pub editor_viewport_top: usize,
    pub last_search: String,
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl App {
    pub fn new() -> Self {
        Self::with_config(Config::default())
    }

    pub fn with_config(config: Config) -> Self {
        let editor = make_editor(&config.theme);
        let display_mode = config.editor.display_mode;
        let keybind_mode = config.editor.keybind_mode;
        let vim_mode = if matches!(keybind_mode, KeybindMode::Vim) {
            VimMode::Normal
        } else {
            VimMode::Insert
        };
        let default_le = if cfg!(windows) {
            LineEnding::Crlf
        } else {
            LineEnding::Lf
        };
        let indent_mode = IndentMode::Spaces(config.editor.tab_width);
        Self {
            editor,
            path: None,
            modified: false,
            line_ending: default_le,
            indent_mode,
            overtype: false,
            display_mode,
            keybind_mode,
            vim_mode,
            vim_pending: String::new(),
            vim_pending_replace: false,
            mode: Mode::Editing,
            status: String::from("Press F1 for help"),
            prompt_input: String::new(),
            last_search: String::new(),
            should_quit: false,
            config,
            inline_scroll: 0,
            editor_area: None,
            editor_viewport_top: 0,
            mouse_dragging: false,
            last_click_time: None,
            last_click_pos: (0, 0),
            click_count: 0,
            drag_auto_scroll: 0,
            drag_last_pos: (0, 0),
            dialog_rect: None,
            btn_yes: None,
            btn_no: None,
            btn_ok: None,
            btn_cancel: None,
            doc_picker_rows: Vec::new(),
            doc_picker_sel: 0,
            other_docs: Vec::new(),
            replace_pattern: String::new(),
            replace_with: String::new(),
            search_match_case: false,
            search_whole_word: false,
            search_regex: false,
        }
    }

    // ---- Multi-document API ----

    /// Total number of open documents (including the active one).
    pub fn doc_count(&self) -> usize {
        self.other_docs.len() + 1
    }

    /// Returns the index of the active doc in display order. We keep the
    /// active doc as "last" in the conceptual list, matching microsoft/edit.
    pub fn active_doc_index(&self) -> usize {
        self.other_docs.len()
    }

    /// Capture the current active doc state into a snapshot. Leaves `app`
    /// with an empty editor/path placeholder.
    fn take_active_snapshot(&mut self) -> DocSnapshot {
        let mut placeholder = TextArea::default();
        placeholder.set_line_number_style(
            ratatui::style::Style::default().fg(parse_color(&self.config.theme.line_numbers)),
        );
        DocSnapshot {
            editor: std::mem::replace(&mut self.editor, placeholder),
            path: self.path.take(),
            modified: std::mem::replace(&mut self.modified, false),
            line_ending: self.line_ending,
            indent_mode: self.indent_mode,
            overtype: std::mem::replace(&mut self.overtype, false),
            inline_scroll: std::mem::replace(&mut self.inline_scroll, 0),
            editor_viewport_top: std::mem::replace(&mut self.editor_viewport_top, 0),
            last_search: std::mem::take(&mut self.last_search),
        }
    }

    /// Replace the active doc state with the contents of `doc`.
    fn install_snapshot(&mut self, doc: DocSnapshot) {
        self.editor = doc.editor;
        self.path = doc.path;
        self.modified = doc.modified;
        self.line_ending = doc.line_ending;
        self.indent_mode = doc.indent_mode;
        self.overtype = doc.overtype;
        self.inline_scroll = doc.inline_scroll;
        self.editor_viewport_top = doc.editor_viewport_top;
        self.last_search = doc.last_search;
    }

    /// Open `path` as a new document, pushing the current active doc onto
    /// the inactive list. If the active doc is a pristine, untitled, empty
    /// buffer we replace it instead (matches microsoft/edit).
    pub fn open_in_new_doc(&mut self, path: &Path) -> Result<()> {
        if self.is_pristine_untitled() {
            return self.load_file(path);
        }
        let snap = self.take_active_snapshot();
        self.other_docs.push(snap);
        let res = if path.exists() {
            self.load_file(path)
        } else {
            self.set_path(path.to_path_buf());
            self.set_status("New file (will be created on save)");
            Ok(())
        };
        if res.is_err() {
            // Roll back: pop the snapshot we pushed and reinstate it.
            if let Some(snap) = self.other_docs.pop() {
                self.install_snapshot(snap);
            }
        }
        res
    }

    /// True iff the active doc has no path, no modifications, and is empty.
    pub fn is_pristine_untitled(&self) -> bool {
        if self.path.is_some() || self.modified {
            return false;
        }
        let lines = self.editor.lines();
        lines.is_empty() || (lines.len() == 1 && lines[0].is_empty())
    }

    /// Switch to the inactive doc at `idx` (in display order, where the
    /// active doc itself sits at `active_doc_index()` and inactive docs are
    /// `0..active_doc_index()`). The current active is moved into the
    /// inactive slot vacated by the chosen doc.
    pub fn switch_doc(&mut self, idx: usize) {
        if idx == self.active_doc_index() || idx >= self.doc_count() {
            return;
        }
        let snap_to_install = self.other_docs.remove(idx);
        let prev = self.take_active_snapshot();
        self.other_docs.push(prev);
        self.install_snapshot(snap_to_install);
        let path = self
            .path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "[No Name]".into());
        self.set_status(&format!("Switched to {path}"));
    }

    /// Close the active document. If there are inactive docs, the most
    /// recently used one becomes active; otherwise we open a fresh empty
    /// buffer.
    pub fn close_active_doc(&mut self) {
        if self.modified {
            self.mode = Mode::Confirm(ConfirmAction::CloseDirty);
            self.set_status("Discard unsaved changes? (y/n)");
            return;
        }
        if let Some(snap) = self.other_docs.pop() {
            self.install_snapshot(snap);
            self.set_status("Closed document");
        } else {
            // Last doc: replace with empty.
            self.new_buffer();
            self.set_status("Closed last document");
        }
    }

    /// Attempt to save every dirty document. Reports a count summary.
    pub fn save_all(&mut self) {
        let mut saved = 0usize;
        let mut failed = 0usize;
        let mut needs_path = 0usize;

        if self.modified {
            if self.path.is_some() {
                if self.save().is_ok() {
                    saved += 1;
                } else {
                    failed += 1;
                }
            } else {
                needs_path += 1;
            }
        }

        // Snapshot+restore for inactives so we can use `save()`.
        let count = self.other_docs.len();
        for i in 0..count {
            // Skip clean docs.
            if !self.other_docs[i].modified {
                continue;
            }
            let snap = self.other_docs.remove(i);
            let prev = self.take_active_snapshot();
            self.install_snapshot(snap);
            if self.path.is_some() {
                if self.save().is_ok() {
                    saved += 1;
                } else {
                    failed += 1;
                }
            } else {
                needs_path += 1;
            }
            let just_saved = self.take_active_snapshot();
            self.install_snapshot(prev);
            self.other_docs.insert(i, just_saved);
        }

        let mut msg = format!("Saved {saved}");
        if failed > 0 {
            msg.push_str(&format!(", {failed} failed"));
        }
        if needs_path > 0 {
            msg.push_str(&format!(", {needs_path} need a path"));
        }
        self.set_status(&msg);
    }

    /// Open the doc picker modal (Ctrl+P).
    pub fn open_doc_picker(&mut self) {
        if self.doc_count() <= 1 {
            self.set_status("Only one document open");
            return;
        }
        // Default selection: the *previously active* doc, if any.
        self.doc_picker_sel = self.other_docs.len().saturating_sub(1);
        self.mode = Mode::DocPicker;
        self.set_status("Switch document: ↑/↓ navigate, Enter switch, Esc cancel");
    }

    /// Render-order list of (label, dirty, is_active).
    pub fn doc_picker_entries(&self) -> Vec<(String, bool, bool)> {
        let mut out = Vec::with_capacity(self.doc_count());
        for snap in &self.other_docs {
            let label = snap
                .path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "[No Name]".into());
            out.push((label, snap.modified, false));
        }
        let label = self
            .path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "[No Name]".into());
        out.push((label, self.modified, true));
        out
    }

    /// Replicates tui-textarea's internal `next_scroll_top` so we can keep a
    /// shadow viewport-top for mouse → cursor mapping.
    pub fn fix_textarea_viewport(&mut self, height: usize) {
        let cursor_row = self.editor.cursor().0;
        if cursor_row < self.editor_viewport_top {
            self.editor_viewport_top = cursor_row;
        } else if height > 0 && self.editor_viewport_top + height <= cursor_row {
            self.editor_viewport_top = cursor_row + 1 - height;
        }
    }

    /// Number of columns the line-number gutter occupies in the textarea
    /// rendering. Mirrors `widget.rs::scroll_top_col` in tui-textarea.
    pub fn line_number_gutter(&self) -> u16 {
        let len = self.editor.lines().len().max(1);
        let digits = (len as f64).log10() as u16 + 1;
        digits + 2
    }

    pub fn set_path(&mut self, path: PathBuf) {
        self.path = Some(path);
    }

    pub fn set_status(&mut self, msg: &str) {
        self.status = msg.to_string();
    }

    pub fn mark_modified(&mut self) {
        self.modified = true;
    }

    pub fn title(&self) -> String {
        let name = match &self.path {
            Some(p) => p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("<unnamed>")
                .to_string(),
            None => "[No Name]".to_string(),
        };
        let dirty = if self.modified { " ●" } else { "" };
        format!("termdown — {}{}", name, dirty)
    }

    pub fn keybind_label(&self) -> String {
        match self.keybind_mode {
            KeybindMode::Vim => format!("VIM:{}", self.vim_mode.label()),
            other => other.label().to_string(),
        }
    }

    pub fn vim_set_mode(&mut self, m: VimMode) {
        self.vim_mode = m;
        self.vim_pending.clear();
    }

    pub fn cycle_display_mode(&mut self) {
        self.display_mode = self.display_mode.cycle();
        self.set_status(&format!("Display: {}", self.display_mode.label()));
    }

    pub fn set_display_mode(&mut self, m: DisplayMode) {
        self.display_mode = m;
        self.set_status(&format!("Display: {}", self.display_mode.label()));
    }

    pub fn set_keybind_mode(&mut self, m: KeybindMode) {
        self.keybind_mode = m;
        self.vim_mode = if matches!(m, KeybindMode::Vim) {
            VimMode::Normal
        } else {
            VimMode::Insert
        };
        self.vim_pending.clear();
        self.set_status(&format!("Keybinds: {}", m.label()));
    }

    /// Pass a key event to the text area; returns true if the buffer changed.
    pub fn editor_input(&mut self, key: KeyEvent) -> bool {
        let before_len: usize = self.editor.lines().iter().map(|l| l.len() + 1).sum();
        let before_first = self.editor.lines().first().cloned().unwrap_or_default();
        if self.editor.input(Input::from(key)) {
            return true;
        }
        let after_len: usize = self.editor.lines().iter().map(|l| l.len() + 1).sum();
        let after_first = self.editor.lines().first().cloned().unwrap_or_default();
        before_len != after_len || before_first != after_first
    }

    pub fn load_file(&mut self, path: &Path) -> Result<()> {
        let mut content =
            fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        // Strip UTF-8 BOM if present.
        if content.starts_with('\u{feff}') {
            content = content[3..].to_string();
        }
        // Detect line ending and normalize to \n internally.
        self.line_ending = LineEnding::detect(&content);
        let normalized = content.replace("\r\n", "\n");
        // Detect indent mode: peek at first indented line.
        self.indent_mode = detect_indent(&normalized, self.config.editor.tab_width);
        let lines: Vec<String> = if normalized.is_empty() {
            vec![String::new()]
        } else {
            normalized.split('\n').map(|s| s.to_string()).collect()
        };
        let mut editor = TextArea::new(lines);
        editor.set_line_number_style(
            ratatui::style::Style::default().fg(parse_color(&self.config.theme.line_numbers)),
        );
        editor.move_cursor(CursorMove::Top);
        self.editor = editor;
        self.path = Some(path.to_path_buf());
        self.modified = false;
        self.set_status(&format!("Opened {}", path.display()));
        Ok(())
    }

    /// Set the buffer contents from a string (used by stdin loading).
    pub fn load_content(&mut self, content: &str) {
        self.line_ending = LineEnding::detect(content);
        let normalized = content.replace("\r\n", "\n");
        self.indent_mode = detect_indent(&normalized, self.config.editor.tab_width);
        let lines: Vec<String> = if normalized.is_empty() {
            vec![String::new()]
        } else {
            normalized.split('\n').map(|s| s.to_string()).collect()
        };
        let mut editor = TextArea::new(lines);
        editor.set_line_number_style(
            ratatui::style::Style::default().fg(parse_color(&self.config.theme.line_numbers)),
        );
        editor.move_cursor(CursorMove::Top);
        self.editor = editor;
        self.modified = false;
    }

    pub fn save(&mut self) -> Result<()> {
        let path = self
            .path
            .clone()
            .ok_or_else(|| anyhow::anyhow!("no path set"))?;
        // Auto-create parent directories if missing.
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
            && !parent.exists()
        {
            fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
        }
        let mut content = self.editor.lines().join(self.line_ending.as_str());
        if self.config.editor.insert_final_newline {
            let eol = self.line_ending.as_str();
            if !content.ends_with(eol) {
                content.push_str(eol);
            }
        }
        fs::write(&path, content).with_context(|| format!("writing {}", path.display()))?;
        self.modified = false;
        self.set_status(&format!("Saved {}", path.display()));
        Ok(())
    }

    pub fn save_or_prompt(&mut self) {
        if self.path.is_some() {
            if let Err(e) = self.save() {
                self.set_status(&format!("Save failed: {e}"));
            }
        } else {
            self.start_save_as();
        }
    }

    pub fn start_save_as(&mut self) {
        self.prompt_input = self
            .path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        self.mode = Mode::Prompt(PromptKind::SaveAs);
        self.set_status("Save as: type path, Enter to confirm, Esc to cancel");
    }

    pub fn start_open(&mut self) {
        if self.modified {
            self.mode = Mode::Confirm(ConfirmAction::OpenDirty);
            self.set_status("Discard unsaved changes? (y/n)");
            return;
        }
        self.prompt_input.clear();
        self.mode = Mode::Prompt(PromptKind::Open);
        self.set_status("Open: type path, Enter to confirm, Esc to cancel");
    }

    pub fn start_search(&mut self) {
        self.prompt_input = self.last_search.clone();
        self.mode = Mode::Prompt(PromptKind::Search);
        self.set_status("Find: Enter to search, Esc to cancel, F3 next, Shift+F3 prev");
    }

    pub fn start_replace(&mut self) {
        self.prompt_input = self.replace_pattern.clone();
        self.mode = Mode::Prompt(PromptKind::Replace);
        self.set_status("Replace: enter pattern, then replacement");
    }

    /// Compile a regex from the current pattern + flags. Honors match_case,
    /// whole_word (`\b...\b`), and regex (literal-escaped if false).
    pub fn compile_search_regex(&self, pattern: &str) -> Result<regex::Regex, regex::Error> {
        let mut pat = if self.search_regex {
            pattern.to_string()
        } else {
            regex::escape(pattern)
        };
        if self.search_whole_word {
            pat = format!(r"\b{pat}\b");
        }
        let mut builder = regex::RegexBuilder::new(&pat);
        builder.case_insensitive(!self.search_match_case);
        builder.build()
    }

    /// Replace all matches of `replace_pattern` in the buffer with
    /// `replace_with`. Returns the count.
    pub fn replace_all_now(&mut self) -> usize {
        let pat = self.replace_pattern.clone();
        let with = self.replace_with.clone();
        if pat.is_empty() {
            return 0;
        }
        let re = match self.compile_search_regex(&pat) {
            Ok(r) => r,
            Err(_) => return 0,
        };
        let lines = self.editor.lines().to_vec();
        let mut new_lines = Vec::with_capacity(lines.len());
        let mut count = 0usize;
        for line in &lines {
            let after = re.replace_all(line, with.as_str());
            count += re.find_iter(line).count();
            new_lines.push(after.to_string());
        }
        if count > 0 {
            let row = self.editor.cursor().0;
            self.editor.select_all();
            self.editor.cut();
            let max = new_lines.len().saturating_sub(1);
            self.editor.insert_str(new_lines.join("\n"));
            let r = row.min(max);
            self.editor.move_cursor(CursorMove::Jump(r as u16, 0));
            self.modified = true;
        }
        count
    }

    pub fn start_goto(&mut self) {
        self.prompt_input.clear();
        self.mode = Mode::Prompt(PromptKind::Goto);
        self.set_status("Goto line:");
    }

    pub fn start_vim_ex(&mut self) {
        self.prompt_input.clear();
        self.mode = Mode::Prompt(PromptKind::VimEx);
        self.set_status("Ex: :w  :q  :wq  :q!  :e <path>  :NN  /pattern");
    }

    pub fn cancel_prompt(&mut self) {
        self.mode = Mode::Editing;
        self.prompt_input.clear();
        self.set_status("Cancelled");
    }

    pub fn submit_prompt(&mut self, kind: PromptKind) {
        let input = std::mem::take(&mut self.prompt_input);
        self.mode = Mode::Editing;
        match kind {
            PromptKind::Open => {
                let path = PathBuf::from(input.trim());
                if path.as_os_str().is_empty() {
                    self.set_status("Open cancelled (empty path)");
                    return;
                }
                if !path.exists() {
                    self.set_status(&format!("File not found: {}", path.display()));
                    return;
                }
                if let Err(e) = self.load_file(&path) {
                    self.set_status(&format!("Open failed: {e}"));
                }
            }
            PromptKind::SaveAs => {
                let path = PathBuf::from(input.trim());
                if path.as_os_str().is_empty() {
                    self.set_status("Save cancelled (empty path)");
                    return;
                }
                self.path = Some(path);
                if let Err(e) = self.save() {
                    self.set_status(&format!("Save failed: {e}"));
                }
            }
            PromptKind::Search => {
                let pat = input;
                if pat.is_empty() {
                    self.set_status("Search cancelled");
                    return;
                }
                let regex_pat = if self.search_regex {
                    pat.clone()
                } else {
                    regex::escape(&pat)
                };
                let regex_pat = if self.search_whole_word {
                    format!(r"\b{regex_pat}\b")
                } else {
                    regex_pat
                };
                let final_pat = if !self.search_match_case {
                    format!("(?i){regex_pat}")
                } else {
                    regex_pat
                };
                if let Err(e) = self.editor.set_search_pattern(&final_pat) {
                    self.set_status(&format!("Bad regex: {e}"));
                    return;
                }
                self.last_search = pat;
                if self.editor.search_forward(false) {
                    self.set_status(&format!("Found '{}'", self.last_search));
                } else {
                    self.set_status(&format!("Not found: '{}'", self.last_search));
                }
            }
            PromptKind::Replace => {
                if input.is_empty() {
                    self.set_status("Replace cancelled");
                    return;
                }
                self.replace_pattern = input;
                self.prompt_input = self.replace_with.clone();
                self.mode = Mode::Prompt(PromptKind::ReplaceWith);
                self.set_status("Replace with (Enter = replace all):");
            }
            PromptKind::ReplaceWith => {
                self.replace_with = input;
                let n = self.replace_all_now();
                self.set_status(&format!(
                    "Replaced {n} occurrence{}",
                    if n == 1 { "" } else { "s" }
                ));
            }
            PromptKind::Goto => {
                let n: usize = match input.trim().parse() {
                    Ok(n) if n >= 1 => n,
                    _ => {
                        self.set_status("Goto cancelled (invalid number)");
                        return;
                    }
                };
                let max = self.editor.lines().len();
                let target = (n - 1).min(max.saturating_sub(1));
                self.editor.move_cursor(CursorMove::Jump(target as u16, 0));
                self.set_status(&format!("Jumped to line {}", target + 1));
            }
            PromptKind::VimEx => {
                self.handle_ex_command(&input);
            }
        }
    }

    fn handle_ex_command(&mut self, raw: &str) {
        let cmd = raw.trim();
        if cmd.is_empty() {
            return;
        }
        // Numeric line jump  ":42"
        if let Ok(n) = cmd.parse::<usize>()
            && n >= 1
        {
            let max = self.editor.lines().len();
            let target = (n - 1).min(max.saturating_sub(1));
            self.editor.move_cursor(CursorMove::Jump(target as u16, 0));
            self.set_status(&format!("Line {n}"));
            return;
        }

        let force = cmd.ends_with('!');
        let bare = cmd.trim_end_matches('!').trim();

        match bare {
            "w" => self.save_or_prompt(),
            "q" => {
                if self.modified && !force {
                    self.set_status("Unsaved changes. Use :q! to force.");
                } else {
                    self.should_quit = true;
                }
            }
            "wq" | "x" => {
                self.save_or_prompt();
                if !self.modified || force {
                    self.should_quit = true;
                }
            }
            other if other.starts_with("w ") => {
                let path = PathBuf::from(other[2..].trim());
                self.path = Some(path);
                if let Err(e) = self.save() {
                    self.set_status(&format!("Save failed: {e}"));
                }
            }
            other if other.starts_with("e ") => {
                let path = PathBuf::from(other[2..].trim());
                if path.exists() {
                    if let Err(e) = self.load_file(&path) {
                        self.set_status(&format!("Open failed: {e}"));
                    }
                } else {
                    self.set_status(&format!("Not found: {}", path.display()));
                }
            }
            other if other.starts_with('/') => {
                let pat = &other[1..];
                if pat.is_empty() {
                    self.set_status("Empty pattern");
                    return;
                }
                if let Err(e) = self.editor.set_search_pattern(pat) {
                    self.set_status(&format!("Bad regex: {e}"));
                    return;
                }
                self.last_search = pat.to_string();
                if self.editor.search_forward(false) {
                    self.set_status(&format!("Found '{}'", self.last_search));
                } else {
                    self.set_status(&format!("Not found: '{}'", self.last_search));
                }
            }
            "help" | "h" => {
                self.mode = Mode::Help;
            }
            _ => {
                self.set_status(&format!("Unknown command: {cmd}"));
            }
        }
    }

    pub fn search_next(&mut self) {
        if self.last_search.is_empty() {
            self.start_search();
            return;
        }
        if self.editor.search_forward(false) {
            self.set_status(&format!("Found '{}'", self.last_search));
        } else {
            self.set_status(&format!("Not found: '{}'", self.last_search));
        }
    }

    pub fn search_prev(&mut self) {
        if self.last_search.is_empty() {
            self.start_search();
            return;
        }
        if self.editor.search_back(false) {
            self.set_status(&format!("Found '{}' (prev)", self.last_search));
        } else {
            self.set_status(&format!("Not found: '{}'", self.last_search));
        }
    }

    pub fn request_quit(&mut self) {
        let any_dirty = self.modified || self.other_docs.iter().any(|d| d.modified);
        if any_dirty {
            self.mode = Mode::Confirm(ConfirmAction::QuitDirty);
            self.set_status("Unsaved changes — quit anyway? (y/n)");
        } else {
            self.should_quit = true;
        }
    }

    pub fn request_new(&mut self) {
        if self.modified {
            self.mode = Mode::Confirm(ConfirmAction::NewDirty);
            self.set_status("Discard unsaved changes for new file? (y/n)");
        } else {
            self.new_buffer();
        }
    }

    pub fn new_buffer(&mut self) {
        self.editor = make_editor(&self.config.theme);
        self.path = None;
        self.modified = false;
        self.set_status("New buffer");
    }

    pub fn confirm_yes(&mut self, action: ConfirmAction) {
        match action {
            ConfirmAction::QuitDirty => {
                self.should_quit = true;
            }
            ConfirmAction::NewDirty => {
                self.new_buffer();
                self.mode = Mode::Editing;
            }
            ConfirmAction::OpenDirty => {
                self.modified = false;
                self.mode = Mode::Editing;
                self.start_open();
            }
            ConfirmAction::CloseDirty => {
                self.modified = false;
                self.mode = Mode::Editing;
                self.close_active_doc();
            }
        }
    }

    pub fn confirm_no(&mut self, _action: ConfirmAction) {
        self.mode = Mode::Editing;
        self.set_status("Cancelled");
    }
}

/// Heuristic: scan up to the first 200 indented lines and decide whether the
/// file uses tabs or spaces (and how many). Falls back to the configured
/// `tab_width` for spaces.
fn detect_indent(content: &str, fallback_width: u8) -> IndentMode {
    let mut tab_count = 0usize;
    let mut space_widths: [u32; 9] = [0; 9]; // index = width 0..=8
    let mut scanned = 0usize;
    for line in content.lines() {
        if scanned >= 200 {
            break;
        }
        let bytes = line.as_bytes();
        if bytes.is_empty() {
            continue;
        }
        if bytes[0] == b'\t' {
            tab_count += 1;
            scanned += 1;
        } else if bytes[0] == b' ' {
            let mut n = 0;
            while n < bytes.len() && bytes[n] == b' ' {
                n += 1;
            }
            if n <= 8 {
                space_widths[n] += 1;
            }
            scanned += 1;
        }
    }
    let space_total: u32 = space_widths.iter().sum();
    if tab_count > space_total as usize {
        return IndentMode::Tabs;
    }
    // Pick the most common space width (preferring 4 then 2 then others).
    let preferred = [4usize, 2, 8, 3, 6];
    for &w in &preferred {
        if space_widths[w] > 0 {
            return IndentMode::Spaces(w as u8);
        }
    }
    IndentMode::Spaces(fallback_width)
}
