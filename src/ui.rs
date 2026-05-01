use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};

use crate::app::{App, Mode, PromptKind};
use crate::config::{DisplayMode, parse_color};
use crate::{inline, preview};

pub fn draw(f: &mut Frame, app: &mut App) {
    let area = f.area();

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // title
            Constraint::Min(1),    // body
            Constraint::Length(1), // status
            Constraint::Length(1), // hints
        ])
        .split(area);

    draw_title(f, chunks[0], app);
    draw_body(f, chunks[1], app);
    draw_status(f, chunks[2], app);
    draw_hints(f, chunks[3], app);

    // Reset hit regions before drawing overlays.
    app.dialog_rect = None;
    app.btn_yes = None;
    app.btn_no = None;
    app.btn_ok = None;
    app.btn_cancel = None;

    let mode = app.mode.clone();
    match mode {
        Mode::Help => draw_help(f, area, app),
        Mode::Prompt(kind) => draw_prompt(f, area, app, kind),
        Mode::Confirm(_) => draw_confirm(f, area, app),
        Mode::DocPicker => draw_doc_picker(f, area, app),
        Mode::Editing => {}
    }
}

fn draw_doc_picker(f: &mut Frame, area: Rect, app: &mut App) {
    let entries = app.doc_picker_entries();
    let lines_height = entries.len() as u16 + 4; // borders + title + footer
    let width = area.width.saturating_sub(8).min(80);
    let height = lines_height.min(area.height.saturating_sub(2));
    let x = area.x + (area.width.saturating_sub(width)) / 2;
    let y = area.y + (area.height.saturating_sub(height)) / 2;
    let r = Rect {
        x,
        y,
        width,
        height,
    };

    f.render_widget(Clear, r);
    let theme = &app.config.theme;
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" switch document ")
        .border_style(Style::default().fg(parse_color(&theme.help_border)));
    let inner = block.inner(r);
    f.render_widget(block, r);

    let sel_style = Style::default()
        .bg(parse_color(&theme.selection_bg))
        .add_modifier(Modifier::BOLD);
    let key_style = Style::default().fg(parse_color(&theme.help_key));

    let mut row_rects: Vec<Rect> = Vec::with_capacity(entries.len());
    for (i, (label, dirty, active)) in entries.iter().enumerate() {
        let row_y = inner.y + i as u16;
        if row_y >= inner.y + inner.height.saturating_sub(1) {
            break;
        }
        let row_rect = Rect {
            x: inner.x,
            y: row_y,
            width: inner.width,
            height: 1,
        };
        let prefix = if i == app.doc_picker_sel {
            "▸ "
        } else {
            "  "
        };
        let dirty_marker = if *dirty { "● " } else { "  " };
        let active_marker = if *active { " (current)" } else { "" };
        let style = if i == app.doc_picker_sel {
            sel_style
        } else {
            Style::default()
        };
        let line = Line::from(vec![
            Span::styled(prefix, key_style),
            Span::styled(format!("{} ", i + 1), key_style),
            Span::raw(dirty_marker),
            Span::raw(label.clone()),
            Span::styled(
                active_marker,
                Style::default().fg(parse_color(&theme.hints_fg)),
            ),
        ]);
        f.render_widget(Paragraph::new(line).style(style), row_rect);
        row_rects.push(row_rect);
    }

    // Footer hint
    let footer_y = inner.y + inner.height.saturating_sub(1);
    if footer_y >= inner.y {
        let hint = "↑/↓ select   Enter switch   Esc cancel";
        let footer = Paragraph::new(Line::from(Span::styled(
            hint,
            Style::default().fg(parse_color(&theme.hints_fg)),
        )));
        f.render_widget(
            footer,
            Rect {
                x: inner.x,
                y: footer_y,
                width: inner.width,
                height: 1,
            },
        );
    }

    app.dialog_rect = Some(r);
    app.doc_picker_rows = row_rects;
}

fn border_style(app: &App) -> Style {
    Style::default().fg(parse_color(&app.config.theme.border))
}

fn draw_title(f: &mut Frame, area: Rect, app: &App) {
    let title = app.title();
    let style = Style::default()
        .fg(parse_color(&app.config.theme.title_fg))
        .bg(parse_color(&app.config.theme.title_bg))
        .add_modifier(Modifier::BOLD);
    let para = Paragraph::new(Line::from(vec![Span::styled(title, style)]))
        .alignment(Alignment::Left)
        .style(style);
    f.render_widget(para, area);
}

fn draw_body(f: &mut Frame, area: Rect, app: &mut App) {
    match app.display_mode {
        DisplayMode::Source => draw_editor_textarea(f, area, app),
        DisplayMode::Split => {
            if area.width >= 30 {
                let cols = Layout::default()
                    .direction(Direction::Horizontal)
                    .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
                    .split(area);
                draw_editor_textarea(f, cols[0], app);
                draw_preview(f, cols[1], app);
            } else {
                draw_editor_textarea(f, area, app);
            }
        }
        DisplayMode::Inline => draw_editor_inline(f, area, app),
    }
}

fn draw_editor_textarea(f: &mut Frame, area: Rect, app: &mut App) {
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" editor ")
        .border_style(border_style(app));
    app.editor.set_block(block);
    f.render_widget(&app.editor, area);
    app.editor_area = Some(area);
    let inner_h = area.height.saturating_sub(2) as usize;
    app.fix_textarea_viewport(inner_h);
}

fn draw_editor_inline(f: &mut Frame, area: Rect, app: &mut App) {
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" inline ")
        .border_style(border_style(app));
    f.render_widget(block, area);

    let lines = app.editor.lines().to_vec();
    let (cursor_row, cursor_col) = app.editor.cursor();
    let selection = app.editor.selection_range();

    let buf = f.buffer_mut();
    let cursor = inline::render(
        buf,
        area,
        &lines,
        cursor_row,
        cursor_col,
        selection,
        &mut app.inline_scroll,
        app.config.editor.focus_mode,
        &app.config.theme,
    );
    if let Some((y, x)) = cursor {
        f.set_cursor_position((x, y));
    }
    app.editor_area = Some(area);
}

fn draw_preview(f: &mut Frame, area: Rect, app: &App) {
    let source = app.editor.lines().join("\n");
    let lines = preview::render(&source, &app.config.theme);
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" preview ")
        .border_style(border_style(app));
    let mut para = Paragraph::new(lines).block(block);
    if app.config.editor.soft_wrap {
        para = para.wrap(Wrap { trim: false });
    }
    f.render_widget(para, area);
}

fn draw_status(f: &mut Frame, area: Rect, app: &App) {
    let (row, col) = app.editor.cursor();
    let total = app.editor.lines().len();
    let path = match &app.path {
        Some(p) => p.display().to_string(),
        None => "[no path]".to_string(),
    };
    let mode_label = match app.mode {
        Mode::Editing => "EDIT",
        Mode::Prompt(_) => "PROMPT",
        Mode::Help => "HELP",
        Mode::Confirm(_) => "CONFIRM",
        Mode::DocPicker => "PICKER",
    };
    let dirty = if app.modified { "[+]" } else { "   " };
    let kb = app.keybind_label();
    let dm = app.display_mode.label();
    let eol = app.line_ending.label();
    let indent = app.indent_mode.label();
    let ovr = if app.overtype { "OVR" } else { "INS" };
    let docs = app.doc_count();
    let docs_part = if docs > 1 {
        format!(" docs:{docs}")
    } else {
        String::new()
    };

    let left = format!(
        " {mode} {dirty} {path}   ln {ln}/{total} col {col}   {eol} {indent} {ovr}   [{kb}|{dm}]{docs_part} ",
        mode = mode_label,
        dirty = dirty,
        path = path,
        ln = row + 1,
        total = total,
        col = col + 1,
        eol = eol,
        indent = indent,
        ovr = ovr,
        kb = kb,
        dm = dm,
        docs_part = docs_part,
    );
    let right = format!(" {} ", app.status);

    let style = Style::default()
        .fg(parse_color(&app.config.theme.status_fg))
        .bg(parse_color(&app.config.theme.status_bg));
    let para = Paragraph::new(Line::from(vec![
        Span::styled(left, style.add_modifier(Modifier::BOLD)),
        Span::styled(" │ ", style),
        Span::styled(right, style),
    ]))
    .style(style);
    f.render_widget(para, area);
}

fn draw_hints(f: &mut Frame, area: Rect, app: &App) {
    let hints = match app.config.editor.keybind_mode {
        crate::config::KeybindMode::Vim => {
            "VIM  i:insert  Esc:normal  hjkl:move  :w save  :q quit  /find  Alt+B bold  Alt+1..6 heading  F1 help"
        }
        crate::config::KeybindMode::Nano => {
            "NANO  ^O write  ^X exit  ^W find  ^K cut  ^U paste  ^_ goto  Alt+B bold  Alt+1..6 heading  ^G help"
        }
        crate::config::KeybindMode::Default => {
            "F1 help  Ctrl+S save  Ctrl+O open  Ctrl+P display  Ctrl+F find  Ctrl+B bold  Alt+I italic  Alt+1..6 heading  Ctrl+Q quit"
        }
    };
    let para = Paragraph::new(Line::from(Span::styled(
        hints,
        Style::default().fg(parse_color(&app.config.theme.hints_fg)),
    )));
    f.render_widget(para, area);
}

fn draw_prompt(f: &mut Frame, area: Rect, app: &mut App, kind: PromptKind) {
    let width = area.width.saturating_sub(8).min(80);
    let height = 5; // 1 input + 1 spacer + 1 buttons + borders
    let x = area.x + (area.width.saturating_sub(width)) / 2;
    let y = area.y + area.height.saturating_sub(height + 4);
    let r = Rect {
        x,
        y,
        width,
        height,
    };

    let theme = &app.config.theme;
    let border = parse_color(&theme.prompt_border);
    let accent = parse_color(&theme.prompt_accent);

    f.render_widget(Clear, r);
    let title = if kind == PromptKind::VimEx {
        " :ex ".to_string()
    } else {
        format!(" {} ", kind.label())
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .title(title)
        .border_style(Style::default().fg(border));
    let inner = block.inner(r);
    f.render_widget(block, r);

    // Input row
    let input_rect = Rect {
        x: inner.x,
        y: inner.y,
        width: inner.width,
        height: 1,
    };
    let prefix = if kind == PromptKind::VimEx {
        ":"
    } else {
        "» "
    };
    let line = Line::from(vec![
        Span::styled(prefix, Style::default().fg(accent)),
        Span::raw(app.prompt_input.clone()),
        Span::styled("▏", Style::default().fg(accent)),
    ]);
    f.render_widget(Paragraph::new(line), input_rect);

    // Button row (right-aligned) — "[ OK ]  [ Cancel ]"
    let buttons_y = inner.y + inner.height.saturating_sub(1);
    let ok_label = "[ OK ]";
    let cancel_label = "[ Cancel ]";
    let total_w = ok_label.chars().count() + 2 + cancel_label.chars().count();
    let buttons_x = inner.x + inner.width.saturating_sub(total_w as u16);
    let ok_rect = Rect {
        x: buttons_x,
        y: buttons_y,
        width: ok_label.chars().count() as u16,
        height: 1,
    };
    let cancel_rect = Rect {
        x: ok_rect.x + ok_rect.width + 2,
        y: buttons_y,
        width: cancel_label.chars().count() as u16,
        height: 1,
    };
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(
            ok_label,
            Style::default().fg(accent).add_modifier(Modifier::BOLD),
        ))),
        ok_rect,
    );
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(
            cancel_label,
            Style::default().fg(parse_color(&theme.hints_fg)),
        ))),
        cancel_rect,
    );

    app.dialog_rect = Some(r);
    app.btn_ok = Some(ok_rect);
    app.btn_cancel = Some(cancel_rect);
}

fn draw_confirm(f: &mut Frame, area: Rect, app: &mut App) {
    let width = area.width.saturating_sub(8).min(60);
    let height = 5;
    let x = area.x + (area.width.saturating_sub(width)) / 2;
    let y = area.y + (area.height.saturating_sub(height)) / 2;
    let r = Rect {
        x,
        y,
        width,
        height,
    };

    let theme = &app.config.theme;
    let border = parse_color(&theme.confirm_border);
    let accent = parse_color(&theme.prompt_accent);

    f.render_widget(Clear, r);
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" confirm ")
        .border_style(Style::default().fg(border));
    let inner = block.inner(r);
    f.render_widget(block, r);

    // Message row
    let msg_rect = Rect {
        x: inner.x,
        y: inner.y,
        width: inner.width,
        height: 1,
    };
    f.render_widget(
        Paragraph::new(Line::from(vec![Span::raw(app.status.clone())]))
            .alignment(Alignment::Center),
        msg_rect,
    );

    // Buttons row (centered) — "[ Yes ]  [ No ]"
    let buttons_y = inner.y + inner.height.saturating_sub(1);
    let yes_label = "[ Yes ]";
    let no_label = "[ No ]";
    let total_w = yes_label.chars().count() + 2 + no_label.chars().count();
    let buttons_x = inner.x + (inner.width.saturating_sub(total_w as u16)) / 2;
    let yes_rect = Rect {
        x: buttons_x,
        y: buttons_y,
        width: yes_label.chars().count() as u16,
        height: 1,
    };
    let no_rect = Rect {
        x: yes_rect.x + yes_rect.width + 2,
        y: buttons_y,
        width: no_label.chars().count() as u16,
        height: 1,
    };
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(
            yes_label,
            Style::default().fg(accent).add_modifier(Modifier::BOLD),
        ))),
        yes_rect,
    );
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(
            no_label,
            Style::default().fg(parse_color(&theme.hints_fg)),
        ))),
        no_rect,
    );

    app.dialog_rect = Some(r);
    app.btn_yes = Some(yes_rect);
    app.btn_no = Some(no_rect);
}

fn draw_help(f: &mut Frame, area: Rect, app: &App) {
    let width = area.width.saturating_sub(6).min(80);
    let height = area.height.saturating_sub(2).min(40);
    let x = area.x + (area.width.saturating_sub(width)) / 2;
    let y = area.y + (area.height.saturating_sub(height)) / 2;
    let r = Rect {
        x,
        y,
        width,
        height,
    };

    f.render_widget(Clear, r);

    let theme = &app.config.theme;
    let title_style = Style::default()
        .fg(parse_color(&theme.help_title))
        .add_modifier(Modifier::BOLD);
    let key_style = Style::default()
        .fg(parse_color(&theme.help_key))
        .add_modifier(Modifier::BOLD);
    let active_style = Style::default()
        .fg(parse_color(&theme.help_active))
        .add_modifier(Modifier::BOLD);
    let border_color = parse_color(&theme.help_border);

    let row = |key: &str, desc: &str| {
        Line::from(vec![
            Span::styled(format!("  {:<22}", key), key_style),
            Span::raw(desc.to_string()),
        ])
    };

    let mut lines = Vec::new();
    lines.push(Line::from(Span::styled(
        format!(
            "Active: keybinds={} display={}",
            app.keybind_label(),
            app.display_mode.label()
        ),
        active_style,
    )));
    lines.push(Line::raw(""));

    match app.config.editor.keybind_mode {
        crate::config::KeybindMode::Vim => {
            lines.push(Line::from(Span::styled("Vim — Normal mode", title_style)));
            lines.push(row("h/j/k/l", "left / down / up / right"));
            lines.push(row("w / b", "next / previous word"));
            lines.push(row("0 / $ / ^", "line start / end / first non-blank"));
            lines.push(row("gg / G", "buffer start / end"));
            lines.push(row(
                "i / I / a / A",
                "insert at / line-start / after / line-end",
            ));
            lines.push(row("o / O", "open line below / above"));
            lines.push(row("v / V", "visual / visual-line"));
            lines.push(row("x", "delete char"));
            lines.push(row("dd / yy / p", "delete line / yank line / paste"));
            lines.push(row(
                "dw / cw / cc",
                "delete word / change word / change line",
            ));
            lines.push(row("u / Ctrl+R", "undo / redo"));
            lines.push(row("r<x>", "replace char"));
            lines.push(row("/pat n N", "search / next / prev"));
            lines.push(row(":w :q :wq :q!", "save / quit / save+quit / force-quit"));
            lines.push(row(":NN  :e <path>", "goto line / open file"));
        }
        crate::config::KeybindMode::Nano => {
            lines.push(Line::from(Span::styled("Nano keybindings", title_style)));
            lines.push(row("^G", "help"));
            lines.push(row("^X", "exit"));
            lines.push(row("^O", "write out (save as)"));
            lines.push(row("^R", "read file (open)"));
            lines.push(row("^W", "where is (find)"));
            lines.push(row("^K / ^U", "cut line / paste"));
            lines.push(row("^_", "goto line"));
            lines.push(row("^A / ^E", "line start / end"));
            lines.push(row("^Y / ^V", "page up / page down"));
            lines.push(row("^T", "cycle display mode"));
        }
        crate::config::KeybindMode::Default => {
            lines.push(Line::from(Span::styled("File", title_style)));
            lines.push(row("Ctrl+N", "new buffer"));
            lines.push(row("Ctrl+O", "open file"));
            lines.push(row("Ctrl+S", "save"));
            lines.push(row("Ctrl+Shift+S / F2", "save as"));
            lines.push(row("Ctrl+Alt+S", "save all"));
            lines.push(row("Ctrl+W", "close active doc"));
            lines.push(row("Ctrl+P", "switch document"));
            lines.push(row("Ctrl+Q", "quit"));
            lines.push(Line::raw(""));
            lines.push(Line::from(Span::styled("View", title_style)));
            lines.push(row("Ctrl+Shift+P / F5", "cycle display mode"));
            lines.push(row("Alt+Z", "toggle word wrap"));
            lines.push(Line::raw(""));
            lines.push(Line::from(Span::styled("Search & navigation", title_style)));
            lines.push(row("Ctrl+F / F3", "find"));
            lines.push(row("Ctrl+R", "find & replace"));
            lines.push(row("Shift+F3", "find previous"));
            lines.push(row("Ctrl+G", "goto line"));
            lines.push(row("arrows / Home / End", "move cursor"));
            lines.push(row("PgUp / PgDn", "page"));
            lines.push(Line::raw(""));
            lines.push(Line::from(Span::styled("Edit", title_style)));
            lines.push(row("Tab / Shift+Tab", "indent / outdent"));
            lines.push(row("Alt+Up / Alt+Down", "move line up / down"));
            lines.push(row("Ctrl+D", "duplicate line"));
            lines.push(row("Insert", "toggle insert/overtype"));
        }
    }

    lines.push(Line::raw(""));
    lines.push(Line::from(Span::styled(
        "Markdown formatting (all modes via Alt-)",
        title_style,
    )));
    lines.push(row("Ctrl+B / Alt+B", "bold"));
    lines.push(row("Alt+I", "italic"));
    lines.push(row("Alt+S", "strikethrough"));
    lines.push(row("Alt+C", "inline code"));
    lines.push(row("Alt+K", "fenced code block"));
    lines.push(row("Ctrl+K", "link"));
    lines.push(row("Alt+1..6", "heading level"));
    lines.push(row("Alt+0", "remove heading"));
    lines.push(row("Alt+L / Alt+O", "bullet list / ordered list"));
    lines.push(row("Alt+Q", "blockquote"));
    lines.push(row("Alt+H", "horizontal rule"));

    lines.push(Line::raw(""));
    lines.push(Line::from(Span::styled("Display modes", title_style)));
    lines.push(row("SOURCE", "raw markdown only"));
    lines.push(row("SPLIT", "editor + rendered preview side-by-side"));
    lines.push(row(
        "INLINE",
        "Typora-like — current line raw, others rendered",
    ));

    let block = Block::default()
        .borders(Borders::ALL)
        .title(" help — press any key to close ")
        .border_style(Style::default().fg(border_color));
    let para = Paragraph::new(lines)
        .block(block)
        .wrap(Wrap { trim: false });
    f.render_widget(para, r);
}
