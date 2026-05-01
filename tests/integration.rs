use std::io::Write;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use ratatui::backend::TestBackend;

use termdown::app::{App, Mode, VimMode};
use termdown::config::{Config, DisplayMode, KeybindMode};
use termdown::{keys, ui};

fn k(code: KeyCode, mods: KeyModifiers) -> KeyEvent {
    KeyEvent::new(code, mods)
}

fn flat(buf: &ratatui::buffer::Buffer) -> String {
    let area = buf.area;
    let mut out = String::new();
    for y in 0..area.height {
        for x in 0..area.width {
            out.push_str(buf[(area.x + x, area.y + y)].symbol());
        }
        out.push('\n');
    }
    out
}

#[test]
fn ui_renders_with_title_and_status() {
    let mut term = Terminal::new(TestBackend::new(80, 20)).unwrap();
    let mut app = App::new();
    term.draw(|f| ui::draw(f, &mut app)).unwrap();
    let s = flat(term.backend().buffer());
    assert!(s.contains("termdown"), "missing title:\n{s}");
    assert!(s.contains("EDIT"), "missing mode label:\n{s}");
    assert!(s.contains("F1 help"), "missing hints bar:\n{s}");
}

#[test]
fn ui_renders_preview_pane_when_enabled() {
    let mut term = Terminal::new(TestBackend::new(120, 24)).unwrap();
    let mut app = App::new();
    // Insert content directly into editor
    app.editor.insert_str("# Hello\n\nWorld **bold**\n");
    term.draw(|f| ui::draw(f, &mut app)).unwrap();
    let s = flat(term.backend().buffer());
    assert!(s.contains("editor"), "missing editor pane:\n{s}");
    assert!(s.contains("preview"), "missing preview pane:\n{s}");
    assert!(s.contains("Hello"), "preview missing content:\n{s}");
}

#[test]
fn ui_help_overlay_appears() {
    let mut term = Terminal::new(TestBackend::new(140, 50)).unwrap();
    let mut app = App::new();
    app.mode = Mode::Help;
    term.draw(|f| ui::draw(f, &mut app)).unwrap();
    let s = flat(term.backend().buffer());
    assert!(s.contains("help"), "help overlay missing:\n{s}");
    assert!(
        s.contains("Markdown formatting"),
        "help section missing:\n{s}"
    );
    assert!(s.contains("Ctrl+B"), "help binding missing:\n{s}");
}

#[test]
fn save_and_load_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.md");

    {
        let mut f = std::fs::File::create(&path).unwrap();
        writeln!(f, "# Title").unwrap();
        writeln!(f).unwrap();
        writeln!(f, "Some **bold** text.").unwrap();
    }

    let mut app = App::new();
    app.load_file(&path).unwrap();
    assert_eq!(app.editor.lines()[0], "# Title");
    assert!(app.editor.lines().iter().any(|l| l.contains("**bold**")));
    assert!(!app.modified);

    // Append a line, save, reload
    app.editor.insert_str("\nmore content");
    app.mark_modified();
    app.save().unwrap();
    assert!(!app.modified);

    let mut app2 = App::new();
    app2.load_file(&path).unwrap();
    let joined = app2.editor.lines().join("\n");
    assert!(joined.contains("more content"), "got:\n{joined}");
}

#[test]
fn save_as_via_prompt_writes_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out.md");

    let mut app = App::new();
    app.editor.insert_str("hello world");
    app.mark_modified();
    app.start_save_as();
    app.prompt_input = path.display().to_string();
    app.submit_prompt(termdown::app::PromptKind::SaveAs);

    let on_disk = std::fs::read_to_string(&path).unwrap();
    assert!(on_disk.starts_with("hello world"), "got: {on_disk:?}");
    assert!(!app.modified);
}

#[test]
fn open_via_prompt_loads_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("doc.md");
    std::fs::write(&path, "loaded content").unwrap();

    let mut app = App::new();
    app.start_open();
    app.prompt_input = path.display().to_string();
    app.submit_prompt(termdown::app::PromptKind::Open);

    assert_eq!(app.editor.lines().join("\n"), "loaded content");
}

#[test]
fn search_finds_and_navigates() {
    let mut app = App::new();
    app.editor.insert_str("alpha\nbeta\ngamma\nbeta again\n");
    app.editor.move_cursor(tui_textarea::CursorMove::Top);

    app.start_search();
    app.prompt_input = "beta".into();
    app.submit_prompt(termdown::app::PromptKind::Search);
    let (row, _) = app.editor.cursor();
    assert_eq!(row, 1);

    app.search_next();
    let (row, _) = app.editor.cursor();
    assert_eq!(row, 3);
}

#[test]
fn goto_line_jumps() {
    let mut app = App::new();
    app.editor.insert_str("a\nb\nc\nd\ne");
    app.start_goto();
    app.prompt_input = "4".into();
    app.submit_prompt(termdown::app::PromptKind::Goto);
    let (row, _) = app.editor.cursor();
    assert_eq!(row, 3);
}

#[test]
fn quit_dirty_requires_confirm() {
    let mut app = App::new();
    app.editor.insert_str("hi");
    app.mark_modified();
    app.request_quit();
    matches!(app.mode, Mode::Confirm(_));
    assert!(!app.should_quit);
    app.confirm_yes(termdown::app::ConfirmAction::QuitDirty);
    assert!(app.should_quit);
}

#[test]
fn quit_clean_skips_confirm() {
    let mut app = App::new();
    app.request_quit();
    assert!(app.should_quit);
}

#[test]
fn new_dirty_requires_confirm_and_clears() {
    let mut app = App::new();
    app.editor.insert_str("hi");
    app.mark_modified();
    app.request_new();
    matches!(app.mode, Mode::Confirm(_));
    app.confirm_yes(termdown::app::ConfirmAction::NewDirty);
    assert_eq!(app.editor.lines().join("\n"), "");
    assert!(!app.modified);
}

#[test]
fn end_to_end_session_via_key_dispatcher() {
    // Drives the full key dispatcher to simulate a user session:
    // type a heading, italicize a word, save to disk, render preview,
    // search, then quit clean.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("note.md");

    let mut app = App::new();

    // Type "Title" then make it H1 with Alt+1
    for c in "Title".chars() {
        keys::handle_key(&mut app, k(KeyCode::Char(c), KeyModifiers::NONE));
    }
    keys::handle_key(&mut app, k(KeyCode::Char('1'), KeyModifiers::ALT));
    assert_eq!(app.editor.lines()[0], "# Title");

    // New line, type content
    keys::handle_key(&mut app, k(KeyCode::Enter, KeyModifiers::NONE));
    keys::handle_key(&mut app, k(KeyCode::Enter, KeyModifiers::NONE));
    for c in "hello world".chars() {
        keys::handle_key(&mut app, k(KeyCode::Char(c), KeyModifiers::NONE));
    }

    // Move into "world" and bold it
    keys::handle_key(&mut app, k(KeyCode::Left, KeyModifiers::NONE));
    keys::handle_key(&mut app, k(KeyCode::Left, KeyModifiers::NONE));
    keys::handle_key(&mut app, k(KeyCode::Char('b'), KeyModifiers::CONTROL));
    let body = app.editor.lines().join("\n");
    assert!(body.contains("**world**"), "expected bold, got: {body}");

    // Save As via Ctrl+Shift+S
    keys::handle_key(
        &mut app,
        k(
            KeyCode::Char('s'),
            KeyModifiers::CONTROL | KeyModifiers::SHIFT,
        ),
    );
    assert!(matches!(app.mode, Mode::Prompt(_)));
    for c in path.display().to_string().chars() {
        keys::handle_key(&mut app, k(KeyCode::Char(c), KeyModifiers::NONE));
    }
    keys::handle_key(&mut app, k(KeyCode::Enter, KeyModifiers::NONE));

    let on_disk = std::fs::read_to_string(&path).unwrap();
    assert!(
        on_disk.contains("# Title"),
        "missing heading on disk: {on_disk}"
    );
    assert!(
        on_disk.contains("**world**"),
        "missing bold on disk: {on_disk}"
    );
    assert!(!app.modified);

    // Render UI and verify the preview shows the heading
    let mut term = Terminal::new(TestBackend::new(140, 40)).unwrap();
    term.draw(|f| ui::draw(f, &mut app)).unwrap();
    let s = flat(term.backend().buffer());
    assert!(s.contains("# Title"), "title missing from render:\n{s}");
    assert!(s.contains("preview"), "preview pane missing:\n{s}");

    // Search for "world" via Ctrl+F
    keys::handle_key(&mut app, k(KeyCode::Char('f'), KeyModifiers::CONTROL));
    for c in "world".chars() {
        keys::handle_key(&mut app, k(KeyCode::Char(c), KeyModifiers::NONE));
    }
    keys::handle_key(&mut app, k(KeyCode::Enter, KeyModifiers::NONE));
    assert_eq!(app.last_search, "world");

    // Toggle display mode (Ctrl+Shift+P now cycles through Source/Split/Inline;
    // Ctrl+P opens the doc switcher).
    let before = app.display_mode;
    keys::handle_key(
        &mut app,
        k(
            KeyCode::Char('p'),
            KeyModifiers::CONTROL | KeyModifiers::SHIFT,
        ),
    );
    assert_ne!(app.display_mode, before);

    // Quit (clean buffer because we just saved)
    keys::handle_key(&mut app, k(KeyCode::Char('q'), KeyModifiers::CONTROL));
    assert!(app.should_quit);
}

// ---------- New: inline preview / vim / nano / config ----------

#[test]
fn inline_display_renders_typora_style() {
    let mut config = Config::default();
    config.editor.display_mode = DisplayMode::Inline;
    let mut app = App::with_config(config);
    app.editor
        .insert_str("# Title\n\n**bold** here\n\nplain line");
    app.editor.move_cursor(tui_textarea::CursorMove::Top);

    let mut term = Terminal::new(TestBackend::new(80, 18)).unwrap();
    term.draw(|f| ui::draw(f, &mut app)).unwrap();
    let s = flat(term.backend().buffer());

    assert!(s.contains("inline"), "should show inline pane title:\n{s}");
    assert!(s.contains("Title"), "title text should appear:\n{s}");
    assert!(s.contains("bold"), "bold text should appear:\n{s}");
    assert!(s.contains("plain"), "plain text should appear:\n{s}");
}

#[test]
fn inline_keeps_cursor_line_raw() {
    let mut config = Config::default();
    config.editor.display_mode = DisplayMode::Inline;
    let mut app = App::with_config(config);
    app.editor.insert_str("**bold cursor line**");
    // cursor is on line 0 → should be raw
    let mut term = Terminal::new(TestBackend::new(80, 6)).unwrap();
    term.draw(|f| ui::draw(f, &mut app)).unwrap();
    let s = flat(term.backend().buffer());
    assert!(
        s.contains("**bold cursor line**"),
        "cursor line should be raw: \n{s}"
    );
}

#[test]
fn vim_full_workflow_via_dispatcher() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vimnote.md");

    let mut config = Config::default();
    config.editor.keybind_mode = KeybindMode::Vim;
    let mut app = App::with_config(config);
    app.set_path(path.clone());

    // Start in normal — `i` to enter insert
    assert_eq!(app.vim_mode, VimMode::Normal);
    keys::handle_key(&mut app, k(KeyCode::Char('i'), KeyModifiers::NONE));
    assert_eq!(app.vim_mode, VimMode::Insert);

    // Type two lines
    for c in "hello".chars() {
        keys::handle_key(&mut app, k(KeyCode::Char(c), KeyModifiers::NONE));
    }
    keys::handle_key(&mut app, k(KeyCode::Enter, KeyModifiers::NONE));
    for c in "world".chars() {
        keys::handle_key(&mut app, k(KeyCode::Char(c), KeyModifiers::NONE));
    }

    // Esc back to normal, gg to top, then yy + p to duplicate
    keys::handle_key(&mut app, k(KeyCode::Esc, KeyModifiers::NONE));
    assert_eq!(app.vim_mode, VimMode::Normal);
    keys::handle_key(&mut app, k(KeyCode::Char('g'), KeyModifiers::NONE));
    keys::handle_key(&mut app, k(KeyCode::Char('g'), KeyModifiers::NONE));
    keys::handle_key(&mut app, k(KeyCode::Char('y'), KeyModifiers::NONE));
    keys::handle_key(&mut app, k(KeyCode::Char('y'), KeyModifiers::NONE));
    keys::handle_key(&mut app, k(KeyCode::Char('p'), KeyModifiers::NONE));

    // :wq to save and quit
    keys::handle_key(&mut app, k(KeyCode::Char(':'), KeyModifiers::NONE));
    for c in "wq".chars() {
        keys::handle_key(&mut app, k(KeyCode::Char(c), KeyModifiers::NONE));
    }
    keys::handle_key(&mut app, k(KeyCode::Enter, KeyModifiers::NONE));

    assert!(app.should_quit);
    let on_disk = std::fs::read_to_string(&path).unwrap();
    assert!(on_disk.contains("hello"), "missing hello: {on_disk}");
    // After yy+p we should have at least 2 occurrences of hello
    assert!(
        on_disk.matches("hello").count() >= 2,
        "yy+p didn't duplicate: {on_disk}"
    );
}

#[test]
fn vim_visual_mode_then_bold_wraps_selection_and_returns_to_normal() {
    let mut config = Config::default();
    config.editor.keybind_mode = KeybindMode::Vim;
    let mut app = App::with_config(config);

    keys::handle_key(&mut app, k(KeyCode::Char('i'), KeyModifiers::NONE));
    for c in "hello".chars() {
        keys::handle_key(&mut app, k(KeyCode::Char(c), KeyModifiers::NONE));
    }
    keys::handle_key(&mut app, k(KeyCode::Esc, KeyModifiers::NONE));
    assert_eq!(app.vim_mode, VimMode::Normal);

    // Goto line start with 0, then v + lll to select "hell"
    keys::handle_key(&mut app, k(KeyCode::Char('0'), KeyModifiers::NONE));
    keys::handle_key(&mut app, k(KeyCode::Char('v'), KeyModifiers::NONE));
    assert_eq!(app.vim_mode, VimMode::Visual);
    for _ in 0..4 {
        keys::handle_key(&mut app, k(KeyCode::Char('l'), KeyModifiers::NONE));
    }
    // Alt+B bolds the selection
    keys::handle_key(&mut app, k(KeyCode::Char('b'), KeyModifiers::ALT));
    let s = app.editor.lines().join("\n");
    assert!(s.starts_with("**"), "expected bold prefix: {s}");
    // After bold action, we should return to normal mode
    assert_eq!(app.vim_mode, VimMode::Normal);
}

#[test]
fn nano_full_workflow_via_dispatcher() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nanonote.md");

    let mut config = Config::default();
    config.editor.keybind_mode = KeybindMode::Nano;
    let mut app = App::with_config(config);

    // Type some markdown
    for c in "# Title".chars() {
        keys::handle_key(&mut app, k(KeyCode::Char(c), KeyModifiers::NONE));
    }
    keys::handle_key(&mut app, k(KeyCode::Enter, KeyModifiers::NONE));
    for c in "body line".chars() {
        keys::handle_key(&mut app, k(KeyCode::Char(c), KeyModifiers::NONE));
    }

    // ^O write out
    keys::handle_key(&mut app, k(KeyCode::Char('o'), KeyModifiers::CONTROL));
    assert!(matches!(app.mode, Mode::Prompt(_)));
    for c in path.display().to_string().chars() {
        keys::handle_key(&mut app, k(KeyCode::Char(c), KeyModifiers::NONE));
    }
    keys::handle_key(&mut app, k(KeyCode::Enter, KeyModifiers::NONE));
    assert!(path.exists());
    assert!(!app.modified);

    // ^X exits cleanly
    keys::handle_key(&mut app, k(KeyCode::Char('x'), KeyModifiers::CONTROL));
    assert!(app.should_quit);
}

#[test]
fn config_file_overrides_app_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let cfg_path = dir.path().join("c.toml");
    let toml = "[editor]\n\
keybind_mode = \"vim\"\n\
display_mode = \"inline\"\n\
focus_mode = false\n\
\n\
[bindings]\n\
\"ctrl+t\" = \"save\"\n";
    std::fs::write(&cfg_path, toml).unwrap();

    let (config, _path) = Config::load_or_default(Some(cfg_path)).unwrap();
    assert_eq!(config.editor.keybind_mode, KeybindMode::Vim);
    assert_eq!(config.editor.display_mode, DisplayMode::Inline);
    assert!(!config.editor.focus_mode);

    let app = App::with_config(config);
    assert_eq!(app.keybind_mode, KeybindMode::Vim);
    assert_eq!(app.display_mode, DisplayMode::Inline);
}

#[test]
fn user_keybind_override_dispatches_action() {
    let toml = "[bindings]\n\
\"ctrl+t\" = \"toggle_display_mode\"\n";
    let config = Config::parse_str(toml).unwrap();
    let mut app = App::with_config(config);
    let before = app.display_mode;
    keys::handle_key(&mut app, k(KeyCode::Char('t'), KeyModifiers::CONTROL));
    assert_ne!(app.display_mode, before);
}

#[test]
fn ui_renders_status_bar_with_active_keybind_and_display() {
    let mut config = Config::default();
    config.editor.keybind_mode = KeybindMode::Vim;
    config.editor.display_mode = DisplayMode::Inline;
    let mut app = App::with_config(config);

    let mut term = Terminal::new(TestBackend::new(120, 12)).unwrap();
    term.draw(|f| ui::draw(f, &mut app)).unwrap();
    let s = flat(term.backend().buffer());
    assert!(s.contains("VIM:N"), "vim mode missing in status:\n{s}");
    assert!(s.contains("INLINE"), "display mode missing in status:\n{s}");
}

#[test]
fn theme_overrides_propagate_to_status_bar_colors() {
    use ratatui::style::Color;

    let toml = r##"
[theme]
status_fg = "#11ff22"
status_bg = "#33aa44"
"##;
    let mut config = Config::parse_str(toml).unwrap();
    config.editor.display_mode = DisplayMode::Source;
    let mut app = App::with_config(config);

    let mut term = Terminal::new(TestBackend::new(80, 8)).unwrap();
    term.draw(|f| ui::draw(f, &mut app)).unwrap();
    let buf = term.backend().buffer();
    // Status bar is on the second-to-last row.
    let status_row = buf.area.height - 2;
    let cell = &buf[(2, status_row)];
    assert_eq!(cell.fg, Color::Rgb(0x11, 0xff, 0x22));
    assert_eq!(cell.bg, Color::Rgb(0x33, 0xaa, 0x44));
}

#[test]
fn theme_preset_propagates_to_preview_heading_color() {
    use ratatui::style::Color;
    let toml = "[theme]\npreset = \"nord\"\n";
    let mut config = Config::parse_str(toml).unwrap();
    config.editor.display_mode = DisplayMode::Split;
    let mut app = App::with_config(config);
    app.editor.insert_str("# Title");

    let mut term = Terminal::new(TestBackend::new(120, 12)).unwrap();
    term.draw(|f| ui::draw(f, &mut app)).unwrap();
    let buf = term.backend().buffer();
    // Look for the '#' cell in the preview pane (right half) and verify color.
    let mut found = false;
    for y in 0..buf.area.height {
        for x in (buf.area.width / 2)..buf.area.width {
            let cell = &buf[(x, y)];
            if cell.symbol() == "#" {
                // Nord heading1 = #bf616a
                assert_eq!(cell.fg, Color::Rgb(0xbf, 0x61, 0x6a));
                found = true;
                break;
            }
        }
        if found {
            break;
        }
    }
    assert!(found, "preview '#' cell not found");
}

#[test]
fn theme_border_color_applied_to_pane_border() {
    use ratatui::style::Color;
    let toml = "[theme]\nborder = \"#ff00ff\"\n";
    let mut config = Config::parse_str(toml).unwrap();
    config.editor.display_mode = DisplayMode::Source;
    let mut app = App::with_config(config);

    let mut term = Terminal::new(TestBackend::new(40, 6)).unwrap();
    term.draw(|f| ui::draw(f, &mut app)).unwrap();
    let buf = term.backend().buffer();
    // The top-left corner of the editor block (after the title row)
    // should have the border color set.
    // Title row=0, editor border top row=1.
    let cell = &buf[(0, 1)];
    assert_eq!(cell.fg, Color::Rgb(0xff, 0x00, 0xff));
}

#[test]
fn theme_help_colors_applied() {
    use ratatui::style::Color;
    let toml = "[theme]\nhelp_border = \"#abcdef\"\n";
    let config = Config::parse_str(toml).unwrap();
    let mut app = App::with_config(config);
    app.mode = Mode::Help;

    let mut term = Terminal::new(TestBackend::new(120, 40)).unwrap();
    term.draw(|f| ui::draw(f, &mut app)).unwrap();
    let buf = term.backend().buffer();
    // Find any cell with the border color
    let want = Color::Rgb(0xab, 0xcd, 0xef);
    let mut found = false;
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            if buf[(x, y)].fg == want {
                found = true;
                break;
            }
        }
        if found {
            break;
        }
    }
    assert!(
        found,
        "help_border color not found in rendered help overlay"
    );
}

#[test]
fn theme_inline_selection_bg_applied() {
    use ratatui::style::Color;
    let toml = "[theme]\nselection_bg = \"#3355aa\"\n";
    let mut config = Config::parse_str(toml).unwrap();
    config.editor.display_mode = DisplayMode::Inline;
    let mut app = App::with_config(config);
    app.editor.insert_str("hello");
    app.editor.move_cursor(tui_textarea::CursorMove::Jump(0, 0));
    app.editor.start_selection();
    app.editor.move_cursor(tui_textarea::CursorMove::Jump(0, 3));

    let mut term = Terminal::new(TestBackend::new(40, 6)).unwrap();
    term.draw(|f| ui::draw(f, &mut app)).unwrap();
    let buf = term.backend().buffer();
    let want_bg = Color::Rgb(0x33, 0x55, 0xaa);
    let mut found = false;
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            if buf[(x, y)].bg == want_bg {
                found = true;
                break;
            }
        }
        if found {
            break;
        }
    }
    assert!(found, "selection_bg color not found in inline render");
}

#[test]
fn mouse_click_after_full_draw_cycle_jumps_cursor() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

    let mut config = Config::default();
    config.editor.display_mode = DisplayMode::Inline;
    let mut app = App::with_config(config);
    app.editor.insert_str("alpha\nbeta\ngamma\ndelta");
    app.editor.move_cursor(tui_textarea::CursorMove::Top);

    // Drive a real draw cycle so editor_area is captured.
    let mut term = Terminal::new(TestBackend::new(40, 12)).unwrap();
    term.draw(|f| ui::draw(f, &mut app)).unwrap();

    // Mouse click on what visually should be "gamma" (line 2 of the doc).
    // Title row=0, editor border top=1, content rows 2..N. So clicking row=4
    // in the inline pane (rel 3) targets line index 3 = "delta".
    keys::handle_mouse(
        &mut app,
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 3,
            row: 5,
            modifiers: crossterm::event::KeyModifiers::NONE,
        },
    );
    let (row, col) = app.editor.cursor();
    assert_eq!(row, 3, "click should land on row 3 (delta)");
    assert_eq!(col, 2);
}

#[test]
fn mouse_drag_then_bold_wraps_selection() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

    let mut config = Config::default();
    config.editor.display_mode = DisplayMode::Inline;
    let mut app = App::with_config(config);
    app.editor.insert_str("hello world");
    app.editor.move_cursor(tui_textarea::CursorMove::Top);

    let mut term = Terminal::new(TestBackend::new(40, 8)).unwrap();
    term.draw(|f| ui::draw(f, &mut app)).unwrap();

    // Down at first char, drag across "hello"
    keys::handle_mouse(
        &mut app,
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 1,
            row: 2,
            modifiers: crossterm::event::KeyModifiers::NONE,
        },
    );
    keys::handle_mouse(
        &mut app,
        MouseEvent {
            kind: MouseEventKind::Drag(MouseButton::Left),
            column: 6,
            row: 2,
            modifiers: crossterm::event::KeyModifiers::NONE,
        },
    );
    keys::handle_mouse(
        &mut app,
        MouseEvent {
            kind: MouseEventKind::Up(MouseButton::Left),
            column: 6,
            row: 2,
            modifiers: crossterm::event::KeyModifiers::NONE,
        },
    );
    assert!(app.editor.selection_range().is_some());

    // Now Alt+B should bold the selection
    keys::handle_key(&mut app, k(KeyCode::Char('b'), KeyModifiers::ALT));
    let s = app.editor.lines().join("\n");
    assert!(
        s.starts_with("**"),
        "expected bold prefix on selection: {s}"
    );
}

#[test]
fn mouse_scroll_in_source_mode_scrolls_textarea() {
    use crossterm::event::{MouseEvent, MouseEventKind};

    let mut config = Config::default();
    config.editor.display_mode = DisplayMode::Source;
    let mut app = App::with_config(config);
    for i in 0..30 {
        app.editor.insert_str(format!("line {i}\n"));
    }
    app.editor.move_cursor(tui_textarea::CursorMove::Top);

    let mut term = Terminal::new(TestBackend::new(40, 8)).unwrap();
    term.draw(|f| ui::draw(f, &mut app)).unwrap();
    let before = app.editor_viewport_top;

    keys::handle_mouse(
        &mut app,
        MouseEvent {
            kind: MouseEventKind::ScrollDown,
            column: 5,
            row: 5,
            modifiers: crossterm::event::KeyModifiers::NONE,
        },
    );
    assert!(app.editor_viewport_top > before);
}

#[test]
fn heading_with_inline_code_renders_as_bold_in_inline_mode() {
    use ratatui::style::Modifier;

    let mut config = Config::default();
    config.editor.display_mode = DisplayMode::Inline;
    let mut app = App::with_config(config);
    app.editor
        .insert_str("placeholder\n# `Text in title in code block`");
    // Cursor on line 0 so line 1 (the heading) renders as styled inline.
    app.editor.move_cursor(tui_textarea::CursorMove::Top);

    let mut term = Terminal::new(TestBackend::new(80, 8)).unwrap();
    term.draw(|f| ui::draw(f, &mut app)).unwrap();
    let buf = term.backend().buffer();
    // Find a cell where 'T' (start of code-text inside heading) appears,
    // and assert it has the BOLD modifier set.
    let mut found_bold_t = false;
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            let cell = &buf[(x, y)];
            if cell.symbol() == "T" && cell.modifier.contains(Modifier::BOLD) {
                found_bold_t = true;
                break;
            }
        }
        if found_bold_t {
            break;
        }
    }
    assert!(
        found_bold_t,
        "heading + inline code should render the inner text as BOLD"
    );
}

#[test]
fn confirm_dialog_renders_yes_no_buttons() {
    let mut app = App::new();
    app.editor.insert_str("hi");
    app.mark_modified();
    app.request_quit();
    let mut term = Terminal::new(TestBackend::new(60, 16)).unwrap();
    term.draw(|f| ui::draw(f, &mut app)).unwrap();
    let buf = term.backend().buffer();
    let mut text = String::new();
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            text.push_str(buf[(x, y)].symbol());
        }
        text.push('\n');
    }
    assert!(text.contains("[ Yes ]"), "Yes button missing:\n{text}");
    assert!(text.contains("[ No ]"), "No button missing:\n{text}");
    assert!(app.btn_yes.is_some(), "btn_yes not captured");
    assert!(app.btn_no.is_some(), "btn_no not captured");
    assert!(app.dialog_rect.is_some(), "dialog_rect not captured");
}

#[test]
fn click_yes_button_in_confirm_dialog_quits() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let mut app = App::new();
    app.editor.insert_str("hi");
    app.mark_modified();
    app.request_quit();
    let mut term = Terminal::new(TestBackend::new(60, 16)).unwrap();
    term.draw(|f| ui::draw(f, &mut app)).unwrap();
    let yes = app.btn_yes.expect("Yes button rect");
    keys::handle_mouse(
        &mut app,
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: yes.x + 1,
            row: yes.y,
            modifiers: crossterm::event::KeyModifiers::NONE,
        },
    );
    assert!(app.should_quit);
}

#[test]
fn click_outside_confirm_dialog_cancels() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let mut app = App::new();
    app.editor.insert_str("hi");
    app.mark_modified();
    app.request_quit();
    let mut term = Terminal::new(TestBackend::new(60, 16)).unwrap();
    term.draw(|f| ui::draw(f, &mut app)).unwrap();
    keys::handle_mouse(
        &mut app,
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 0,
            row: 0,
            modifiers: crossterm::event::KeyModifiers::NONE,
        },
    );
    assert!(!app.should_quit);
    assert!(matches!(app.mode, Mode::Editing));
}

#[test]
fn prompt_dialog_renders_ok_cancel_buttons() {
    let mut app = App::new();
    app.start_save_as();
    let mut term = Terminal::new(TestBackend::new(80, 16)).unwrap();
    term.draw(|f| ui::draw(f, &mut app)).unwrap();
    let buf = term.backend().buffer();
    let mut text = String::new();
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            text.push_str(buf[(x, y)].symbol());
        }
        text.push('\n');
    }
    assert!(text.contains("[ OK ]"), "OK button missing:\n{text}");
    assert!(
        text.contains("[ Cancel ]"),
        "Cancel button missing:\n{text}"
    );
}

#[test]
fn double_click_word_then_alt_b_wraps_word() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

    let mut config = Config::default();
    config.editor.display_mode = DisplayMode::Inline;
    let mut app = App::with_config(config);
    app.editor.insert_str("alpha beta gamma");
    app.editor.move_cursor(tui_textarea::CursorMove::Top);

    let mut term = Terminal::new(TestBackend::new(40, 8)).unwrap();
    term.draw(|f| ui::draw(f, &mut app)).unwrap();

    // Two clicks at column 8 (inside "beta")
    for _ in 0..2 {
        keys::handle_mouse(
            &mut app,
            MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: 8,
                row: 2,
                modifiers: crossterm::event::KeyModifiers::NONE,
            },
        );
        keys::handle_mouse(
            &mut app,
            MouseEvent {
                kind: MouseEventKind::Up(MouseButton::Left),
                column: 8,
                row: 2,
                modifiers: crossterm::event::KeyModifiers::NONE,
            },
        );
    }
    // Now selection should be "beta"
    let sel = app
        .editor
        .selection_range()
        .expect("selection from dbl-click");
    let line = &app.editor.lines()[0];
    let selected: String = line.chars().skip(sel.0.1).take(sel.1.1 - sel.0.1).collect();
    assert_eq!(selected, "beta");

    // Alt+B should wrap it
    keys::handle_key(&mut app, k(KeyCode::Char('b'), KeyModifiers::ALT));
    assert_eq!(app.editor.lines()[0], "alpha **beta** gamma");
}

#[test]
fn tab_indents_selected_lines() {
    let mut app = App::new();
    app.editor.insert_str("alpha\nbeta\ngamma");
    app.editor.move_cursor(tui_textarea::CursorMove::Top);
    app.editor.start_selection();
    app.editor.move_cursor(tui_textarea::CursorMove::Down);
    app.editor.move_cursor(tui_textarea::CursorMove::Down);
    keys::handle_key(&mut app, k(KeyCode::Tab, KeyModifiers::NONE));
    let s = app.editor.lines().join("\n");
    assert!(s.starts_with("    alpha"), "got: {s}");
    assert!(s.contains("\n    beta"), "got: {s}");
    assert!(s.contains("\n    gamma"), "got: {s}");
}

#[test]
fn shift_tab_outdents_selected_lines() {
    let mut app = App::new();
    app.editor.insert_str("    alpha\n    beta");
    app.editor.move_cursor(tui_textarea::CursorMove::Top);
    app.editor.start_selection();
    app.editor.move_cursor(tui_textarea::CursorMove::Down);
    keys::handle_key(&mut app, k(KeyCode::BackTab, KeyModifiers::SHIFT));
    let s = app.editor.lines().join("\n");
    assert!(s.starts_with("alpha"), "got: {s}");
    assert!(s.contains("\nbeta"), "got: {s}");
}

#[test]
fn alt_down_moves_line_down() {
    let mut app = App::new();
    app.editor.insert_str("alpha\nbeta\ngamma");
    app.editor.move_cursor(tui_textarea::CursorMove::Top);
    keys::handle_key(&mut app, k(KeyCode::Down, KeyModifiers::ALT));
    let s = app.editor.lines().join("\n");
    assert_eq!(s, "beta\nalpha\ngamma");
}

#[test]
fn alt_up_moves_line_up() {
    let mut app = App::new();
    app.editor.insert_str("alpha\nbeta\ngamma");
    app.editor.move_cursor(tui_textarea::CursorMove::Jump(2, 0));
    keys::handle_key(&mut app, k(KeyCode::Up, KeyModifiers::ALT));
    let s = app.editor.lines().join("\n");
    assert_eq!(s, "alpha\ngamma\nbeta");
}

#[test]
fn alt_z_toggles_word_wrap() {
    let mut app = App::new();
    let before = app.config.editor.soft_wrap;
    keys::handle_key(&mut app, k(KeyCode::Char('z'), KeyModifiers::ALT));
    assert_ne!(app.config.editor.soft_wrap, before);
}

#[test]
fn ctrl_d_duplicates_line() {
    let mut app = App::new();
    app.editor.insert_str("hello");
    app.editor.move_cursor(tui_textarea::CursorMove::Top);
    keys::handle_key(&mut app, k(KeyCode::Char('d'), KeyModifiers::CONTROL));
    let s = app.editor.lines().join("\n");
    assert_eq!(s, "hello\nhello");
}

#[test]
fn insert_toggles_overtype() {
    let mut app = App::new();
    assert!(!app.overtype);
    keys::handle_key(&mut app, k(KeyCode::Insert, KeyModifiers::NONE));
    assert!(app.overtype);
}

#[test]
fn multi_doc_open_and_switch() {
    let dir = tempfile::tempdir().unwrap();
    let p1 = dir.path().join("a.md");
    let p2 = dir.path().join("b.md");
    std::fs::write(&p1, "alpha content").unwrap();
    std::fs::write(&p2, "beta content").unwrap();

    let mut app = App::new();
    app.load_file(&p1).unwrap();
    app.open_in_new_doc(&p2).unwrap();

    assert_eq!(app.doc_count(), 2);
    assert_eq!(app.editor.lines().join("\n"), "beta content");
    assert!(app.path.as_ref().unwrap().ends_with("b.md"));

    // Switch back to a.md (it's at index 0 since b.md is active)
    app.switch_doc(0);
    assert_eq!(app.editor.lines().join("\n"), "alpha content");
    assert!(app.path.as_ref().unwrap().ends_with("a.md"));
}

#[test]
fn ctrl_w_closes_active_doc() {
    let dir = tempfile::tempdir().unwrap();
    let p1 = dir.path().join("a.md");
    let p2 = dir.path().join("b.md");
    std::fs::write(&p1, "alpha").unwrap();
    std::fs::write(&p2, "beta").unwrap();
    let mut app = App::new();
    app.load_file(&p1).unwrap();
    app.open_in_new_doc(&p2).unwrap();
    keys::handle_key(&mut app, k(KeyCode::Char('w'), KeyModifiers::CONTROL));
    assert_eq!(app.doc_count(), 1);
    assert_eq!(app.editor.lines().join("\n"), "alpha");
}

#[test]
fn save_all_writes_dirty_docs() {
    let dir = tempfile::tempdir().unwrap();
    let p1 = dir.path().join("a.md");
    let p2 = dir.path().join("b.md");
    std::fs::write(&p1, "old1").unwrap();
    std::fs::write(&p2, "old2").unwrap();
    let mut app = App::new();
    app.load_file(&p1).unwrap();
    app.editor.insert_str(" + edits");
    app.mark_modified();
    app.open_in_new_doc(&p2).unwrap();
    app.editor.insert_str(" + more");
    app.mark_modified();

    keys::handle_key(
        &mut app,
        k(
            KeyCode::Char('s'),
            KeyModifiers::CONTROL | KeyModifiers::ALT,
        ),
    );

    let on_disk_a = std::fs::read_to_string(&p1).unwrap();
    let on_disk_b = std::fs::read_to_string(&p2).unwrap();
    assert!(on_disk_a.contains("edits"), "{on_disk_a}");
    assert!(on_disk_b.contains("more"), "{on_disk_b}");
}

#[test]
fn replace_via_prompt_replaces_all() {
    let mut app = App::new();
    app.editor.insert_str("foo bar foo baz foo");
    keys::handle_key(&mut app, k(KeyCode::Char('r'), KeyModifiers::CONTROL));
    for c in "foo".chars() {
        keys::handle_key(&mut app, k(KeyCode::Char(c), KeyModifiers::NONE));
    }
    keys::handle_key(&mut app, k(KeyCode::Enter, KeyModifiers::NONE));
    for c in "qux".chars() {
        keys::handle_key(&mut app, k(KeyCode::Char(c), KeyModifiers::NONE));
    }
    keys::handle_key(&mut app, k(KeyCode::Enter, KeyModifiers::NONE));
    assert_eq!(app.editor.lines().join("\n"), "qux bar qux baz qux");
}

#[test]
fn doc_picker_modal_renders_with_open_docs() {
    let dir = tempfile::tempdir().unwrap();
    let p1 = dir.path().join("a.md");
    let p2 = dir.path().join("b.md");
    std::fs::write(&p1, "a").unwrap();
    std::fs::write(&p2, "b").unwrap();
    let mut app = App::new();
    app.load_file(&p1).unwrap();
    app.open_in_new_doc(&p2).unwrap();
    keys::handle_key(&mut app, k(KeyCode::Char('p'), KeyModifiers::CONTROL));
    assert!(matches!(app.mode, Mode::DocPicker));
    let mut term = Terminal::new(TestBackend::new(80, 16)).unwrap();
    term.draw(|f| ui::draw(f, &mut app)).unwrap();
    let buf = term.backend().buffer();
    let mut text = String::new();
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            text.push_str(buf[(x, y)].symbol());
        }
        text.push('\n');
    }
    assert!(text.contains("switch document"), "{text}");
    assert!(text.contains("a.md"), "{text}");
    assert!(text.contains("b.md"), "{text}");
}

#[test]
fn cli_binary_runs_help() {
    // Exec the built binary with --help and assert non-zero exit doesn't happen.
    let exe = env!("CARGO_BIN_EXE_termdown");
    let output = std::process::Command::new(exe)
        .arg("--help")
        .output()
        .expect("run termdown --help");
    assert!(output.status.success(), "termdown --help exited non-zero");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("--vim"),
        "help missing --vim flag:\n{stdout}"
    );
    assert!(
        stdout.contains("--nano"),
        "help missing --nano flag:\n{stdout}"
    );
    assert!(
        stdout.contains("--inline"),
        "help missing --inline flag:\n{stdout}"
    );
}

#[test]
fn cli_binary_print_config() {
    let exe = env!("CARGO_BIN_EXE_termdown");
    let output = std::process::Command::new(exe)
        .args(["--print-config", "--vim", "--inline"])
        .output()
        .expect("run termdown --print-config");
    assert!(output.status.success(), "exit non-zero: {:?}", output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("keybind_mode = \"vim\""),
        "expected vim:\n{stdout}"
    );
    assert!(
        stdout.contains("display_mode = \"inline\""),
        "expected inline:\n{stdout}"
    );
}

#[test]
fn loading_nonexistent_path_via_arg_creates_new_file_state() {
    // Mirrors the binary's startup behavior when given a non-existent path.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("brand_new.md");

    let mut app = App::new();
    assert!(!path.exists());
    app.set_path(path.clone());
    app.set_status("New file (will be created on save)");

    for c in "fresh content".chars() {
        keys::handle_key(&mut app, k(KeyCode::Char(c), KeyModifiers::NONE));
    }
    keys::handle_key(&mut app, k(KeyCode::Char('s'), KeyModifiers::CONTROL));

    assert!(path.exists());
    let written = std::fs::read_to_string(&path).unwrap();
    assert!(written.starts_with("fresh content"), "got: {written:?}");
}
