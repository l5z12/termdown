//! Typora-like inline preview widget. Renders markdown source line-by-line:
//! the cursor's line is shown as raw markdown (so the user can edit), and
//! all other lines are styled — bold/italic/headings/links rendered with
//! markers dimmed.
//!
//! This is a custom widget that draws directly into a ratatui buffer and
//! manages its own scroll viewport.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use crate::config::ThemeSettings;

/// Render the editor in inline-preview mode.
///
/// `area` is the full area (including the border) for the editor pane.
/// `lines`, `cursor_row`, `cursor_col`, `selection` come from the textarea.
/// Returns the (terminal-y, terminal-x) cursor coordinate to be set with
/// `Frame::set_cursor`, or `None` if cursor is off-screen.
#[allow(clippy::too_many_arguments)]
pub fn render(
    buf: &mut Buffer,
    area: Rect,
    lines: &[String],
    cursor_row: usize,
    cursor_col: usize,
    selection: Option<((usize, usize), (usize, usize))>,
    scroll: &mut usize,
    focus_mode: bool,
    theme: &ThemeSettings,
) -> Option<(u16, u16)> {
    if area.width < 4 || area.height < 3 {
        return None;
    }
    let inner = Rect {
        x: area.x + 1,
        y: area.y + 1,
        width: area.width.saturating_sub(2),
        height: area.height.saturating_sub(2),
    };

    let viewport = inner.height as usize;
    if cursor_row < *scroll {
        *scroll = cursor_row;
    } else if viewport > 0 && cursor_row >= *scroll + viewport {
        *scroll = cursor_row + 1 - viewport;
    }

    // Block-aware state across lines (track if we're inside a code block)
    let mut in_code_block = false;
    let visible_first = *scroll;

    // Replay block state up to `visible_first` so code blocks render
    // correctly even when scrolled past the opening fence.
    for line in lines.iter().take(visible_first) {
        if is_fence(line) {
            in_code_block = !in_code_block;
        }
    }

    let theme_marker = crate::config::parse_color(&theme.marker_dim);
    let theme_h = [
        crate::config::parse_color(&theme.heading1),
        crate::config::parse_color(&theme.heading2),
        crate::config::parse_color(&theme.heading3),
        crate::config::parse_color(&theme.heading4),
        crate::config::parse_color(&theme.heading5),
        crate::config::parse_color(&theme.heading6),
    ];
    let theme_code = crate::config::parse_color(&theme.code);
    let theme_link = crate::config::parse_color(&theme.link);
    let theme_quote = crate::config::parse_color(&theme.quote);
    let theme_marker_color = crate::config::parse_color(&theme.list_marker);
    let theme_rule = crate::config::parse_color(&theme.rule);

    let ctx = StyleCtx {
        theme_h,
        theme_code,
        theme_link,
        theme_quote,
        theme_marker,
        theme_marker_color,
        theme_rule,
    };

    // Render visible lines
    let mut cursor_screen: Option<(u16, u16)> = None;
    for vy in 0..viewport {
        let row_idx = visible_first + vy;
        if row_idx >= lines.len() {
            break;
        }
        let raw = &lines[row_idx];
        let is_cursor_line = row_idx == cursor_row;
        let in_selection = line_in_selection(row_idx, selection);

        // Track fence transitions
        let toggled_fence = is_fence(raw);

        let display: Line<'static> = if !focus_mode {
            // No focus mode: render everything raw on screen.
            Line::from(Span::raw(raw.clone()))
        } else if is_cursor_line || in_selection {
            // Cursor line / selected line — show raw so editing works as expected.
            Line::from(Span::raw(raw.clone()))
        } else if in_code_block && !toggled_fence {
            // Inside a code block: render with code style
            Line::from(Span::styled(
                raw.clone(),
                Style::default().fg(ctx.theme_code),
            ))
        } else if toggled_fence {
            // Fence line itself, when not under cursor: render dimmed
            Line::from(Span::styled(
                raw.clone(),
                Style::default()
                    .fg(ctx.theme_marker)
                    .add_modifier(Modifier::DIM),
            ))
        } else {
            render_inline_line(raw, &ctx)
        };

        // Write the line into the buffer
        write_line(buf, inner, vy as u16, &display);

        // After writing this line, toggle the code-block flag
        if toggled_fence {
            in_code_block = !in_code_block;
        }

        if is_cursor_line {
            // Place cursor — but column on a styled line might not match raw
            // length. Because cursor lines render raw, cursor_col maps directly.
            let cx = inner.x + (cursor_col as u16).min(inner.width.saturating_sub(1));
            let cy = inner.y + vy as u16;
            cursor_screen = Some((cy, cx));
        }
    }

    // Selection highlight overlay (only for cursor line in inline mode —
    // multi-line selections render as raw above so they're already correct;
    // we just add a subtle highlight for the selected ranges on cursor line).
    if let Some(((srow, scol), (erow, ecol))) = selection {
        let sel_style = Style::default()
            .bg(crate::config::parse_color(&theme.selection_bg))
            .add_modifier(Modifier::REVERSED);
        for r in srow..=erow {
            if r < *scroll || r >= *scroll + viewport {
                continue;
            }
            let vy = (r - *scroll) as u16;
            let line_len = lines.get(r).map(|l| l.chars().count()).unwrap_or(0);
            let (s, e) = if r == srow && r == erow {
                (scol, ecol)
            } else if r == srow {
                (scol, line_len)
            } else if r == erow {
                (0, ecol)
            } else {
                (0, line_len)
            };
            let s = s.min(line_len);
            let e = e.min(line_len);
            for col in s..e {
                let x = inner.x + col as u16;
                if x >= inner.x + inner.width {
                    break;
                }
                let cell = &mut buf[(x, inner.y + vy)];
                cell.set_style(sel_style);
            }
        }
    }

    cursor_screen
}

struct StyleCtx {
    theme_h: [Color; 6],
    theme_code: Color,
    theme_link: Color,
    theme_quote: Color,
    theme_marker: Color,
    theme_marker_color: Color,
    theme_rule: Color,
}

fn is_fence(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with("```") || t.starts_with("~~~")
}

fn line_in_selection(row: usize, selection: Option<((usize, usize), (usize, usize))>) -> bool {
    match selection {
        None => false,
        Some(((sr, _), (er, _))) => row >= sr && row <= er,
    }
}

fn write_line(buf: &mut Buffer, inner: Rect, vy: u16, line: &Line<'static>) {
    let y = inner.y + vy;
    let mut x = inner.x;
    let max_x = inner.x + inner.width;
    for span in &line.spans {
        for ch in span.content.chars() {
            if x >= max_x {
                return;
            }
            let cell = &mut buf[(x, y)];
            cell.set_symbol(&ch.to_string());
            cell.set_style(span.style);
            x += 1;
        }
    }
    // Clear any leftover cells on this line
    while x < max_x {
        let cell = &mut buf[(x, y)];
        cell.set_symbol(" ");
        cell.set_style(Style::default());
        x += 1;
    }
}

/// Render a single non-cursor, non-codeblock line with inline markdown
/// styling. Markdown markers are rendered dimmed/hidden.
fn render_inline_line(raw: &str, ctx: &StyleCtx) -> Line<'static> {
    // Heading
    if let Some((level, body)) = parse_heading(raw) {
        let mut spans = vec![Span::styled(
            format!("{} ", "#".repeat(level)),
            Style::default()
                .fg(ctx.theme_marker)
                .add_modifier(Modifier::DIM),
        )];
        let style = Style::default()
            .fg(ctx.theme_h[(level - 1).min(5)])
            .add_modifier(Modifier::BOLD);
        spans.extend(render_inline(body, style, ctx));
        return Line::from(spans);
    }

    // Block quote
    if let Some(rest) = raw.strip_prefix("> ") {
        let mut spans = vec![Span::styled(
            "│ ".to_string(),
            Style::default().fg(ctx.theme_marker),
        )];
        let style = Style::default()
            .fg(ctx.theme_quote)
            .add_modifier(Modifier::ITALIC);
        spans.extend(render_inline(rest, style, ctx));
        return Line::from(spans);
    }

    // Horizontal rule
    if is_hr(raw) {
        return Line::from(Span::styled(
            "─".repeat(30),
            Style::default().fg(ctx.theme_rule),
        ));
    }

    // Bullet list
    if let Some((indent, marker, rest)) = parse_list_item(raw) {
        let mut spans = vec![
            Span::raw(" ".repeat(indent)),
            Span::styled(
                marker.to_string(),
                Style::default().fg(ctx.theme_marker_color),
            ),
            Span::raw(" "),
        ];
        spans.extend(render_inline(rest, Style::default(), ctx));
        return Line::from(spans);
    }

    // Plain inline
    Line::from(render_inline(raw, Style::default(), ctx))
}

fn parse_heading(line: &str) -> Option<(usize, &str)> {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i] == b'#' {
        i += 1;
    }
    if i == 0 || i > 6 {
        return None;
    }
    if i == bytes.len() {
        return Some((i, ""));
    }
    if bytes[i] != b' ' {
        return None;
    }
    Some((i, &line[i + 1..]))
}

fn is_hr(line: &str) -> bool {
    let t = line.trim();
    if t.len() < 3 {
        return false;
    }
    let c = t.chars().next().unwrap();
    if !matches!(c, '-' | '*' | '_') {
        return false;
    }
    t.chars().all(|x| x == c)
}

fn parse_list_item(line: &str) -> Option<(usize, String, &str)> {
    let trimmed = line.trim_start_matches(' ');
    let indent = line.len() - trimmed.len();

    // Bullet
    for (sym, replacement) in [("- ", "•"), ("* ", "•"), ("+ ", "•")] {
        if let Some(rest) = trimmed.strip_prefix(sym) {
            return Some((indent, replacement.to_string(), rest));
        }
    }

    // Numbered: \d+\.\s
    let bytes = trimmed.as_bytes();
    let mut j = 0;
    while j < bytes.len() && bytes[j].is_ascii_digit() {
        j += 1;
    }
    if j > 0 && j + 1 < bytes.len() && bytes[j] == b'.' && bytes[j + 1] == b' ' {
        let num = &trimmed[..j];
        return Some((indent, format!("{num}."), &trimmed[j + 2..]));
    }

    None
}

/// Render inline markdown markers within `text` using `base_style`. Markers
/// (`**`, `*`, `~~`, `` ` ``, `[text](url)`) are rendered dimmed and the
/// content gets the corresponding emphasis modifier.
fn render_inline(text: &str, base_style: Style, ctx: &StyleCtx) -> Vec<Span<'static>> {
    let mut out: Vec<Span<'static>> = Vec::new();
    let mut buf = String::new();
    let mut chars: std::iter::Peekable<std::str::Chars> = text.chars().peekable();

    let dim = Style::default()
        .fg(ctx.theme_marker)
        .add_modifier(Modifier::DIM);

    let flush = |out: &mut Vec<Span<'static>>, buf: &mut String, style: Style| {
        if !buf.is_empty() {
            out.push(Span::styled(std::mem::take(buf), style));
        }
    };

    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(&next) = chars.peek() {
                    chars.next();
                    buf.push(next);
                }
            }
            '*' => {
                if chars.peek() == Some(&'*') {
                    // Bold **...**
                    chars.next(); // consume second *
                    flush(&mut out, &mut buf, base_style);
                    let inner = take_until(&mut chars, "**");
                    out.push(Span::styled("**".to_string(), dim));
                    out.push(Span::styled(inner, base_style.add_modifier(Modifier::BOLD)));
                    out.push(Span::styled("**".to_string(), dim));
                } else {
                    // Italic *...*
                    flush(&mut out, &mut buf, base_style);
                    let inner = take_until_char(&mut chars, '*');
                    out.push(Span::styled("*".to_string(), dim));
                    out.push(Span::styled(
                        inner,
                        base_style.add_modifier(Modifier::ITALIC),
                    ));
                    out.push(Span::styled("*".to_string(), dim));
                }
            }
            '_' => {
                // Italic _..._
                flush(&mut out, &mut buf, base_style);
                let inner = take_until_char(&mut chars, '_');
                out.push(Span::styled("_".to_string(), dim));
                out.push(Span::styled(
                    inner,
                    base_style.add_modifier(Modifier::ITALIC),
                ));
                out.push(Span::styled("_".to_string(), dim));
            }
            '~' if chars.peek() == Some(&'~') => {
                chars.next();
                flush(&mut out, &mut buf, base_style);
                let inner = take_until(&mut chars, "~~");
                out.push(Span::styled("~~".to_string(), dim));
                out.push(Span::styled(
                    inner,
                    base_style.add_modifier(Modifier::CROSSED_OUT),
                ));
                out.push(Span::styled("~~".to_string(), dim));
            }
            '`' => {
                flush(&mut out, &mut buf, base_style);
                let inner = take_until_char(&mut chars, '`');
                out.push(Span::styled("`".to_string(), dim));
                // Inherit base_style so heading bold survives inside `code`.
                out.push(Span::styled(inner, base_style.fg(ctx.theme_code)));
                out.push(Span::styled("`".to_string(), dim));
            }
            '[' => {
                // [text](url)
                let label = take_until_char(&mut chars, ']');
                if chars.peek() == Some(&'(') {
                    chars.next();
                    let url = take_until_char(&mut chars, ')');
                    flush(&mut out, &mut buf, base_style);
                    out.push(Span::styled("[".to_string(), dim));
                    out.push(Span::styled(
                        label,
                        base_style
                            .fg(ctx.theme_link)
                            .add_modifier(Modifier::UNDERLINED),
                    ));
                    out.push(Span::styled("]".to_string(), dim));
                    out.push(Span::styled(format!("({url})"), dim));
                } else {
                    // Not a link: emit raw "[label"
                    buf.push('[');
                    buf.push_str(&label);
                }
            }
            _ => buf.push(c),
        }
    }
    flush(&mut out, &mut buf, base_style);
    out
}

fn take_until(chars: &mut std::iter::Peekable<std::str::Chars>, end: &str) -> String {
    let mut out = String::new();
    let end_chars: Vec<char> = end.chars().collect();
    while let Some(&c) = chars.peek() {
        if c == end_chars[0] {
            // try to match full `end`
            let mut clone = chars.clone();
            let mut matched = true;
            for &ec in &end_chars {
                match clone.next() {
                    Some(cc) if cc == ec => {}
                    _ => {
                        matched = false;
                        break;
                    }
                }
            }
            if matched {
                // consume end
                for _ in 0..end_chars.len() {
                    chars.next();
                }
                return out;
            }
        }
        out.push(c);
        chars.next();
    }
    out
}

fn take_until_char(chars: &mut std::iter::Peekable<std::str::Chars>, end: char) -> String {
    let mut out = String::new();
    for c in chars.by_ref() {
        if c == end {
            return out;
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme() -> ThemeSettings {
        ThemeSettings::default()
    }

    fn ctx_default() -> StyleCtx {
        let t = theme();
        StyleCtx {
            theme_h: [
                crate::config::parse_color(&t.heading1),
                crate::config::parse_color(&t.heading2),
                crate::config::parse_color(&t.heading3),
                crate::config::parse_color(&t.heading4),
                crate::config::parse_color(&t.heading5),
                crate::config::parse_color(&t.heading6),
            ],
            theme_code: crate::config::parse_color(&t.code),
            theme_link: crate::config::parse_color(&t.link),
            theme_quote: crate::config::parse_color(&t.quote),
            theme_marker: crate::config::parse_color(&t.marker_dim),
            theme_marker_color: crate::config::parse_color(&t.list_marker),
            theme_rule: crate::config::parse_color(&t.rule),
        }
    }

    fn flat(line: &Line<'_>) -> String {
        line.spans
            .iter()
            .map(|s| s.content.as_ref())
            .collect::<String>()
    }

    #[test]
    fn parses_heading_levels() {
        assert_eq!(parse_heading("# foo"), Some((1, "foo")));
        assert_eq!(parse_heading("### bar"), Some((3, "bar")));
        assert_eq!(parse_heading("####### too many"), None);
        assert_eq!(parse_heading("nope"), None);
    }

    #[test]
    fn detects_hr() {
        assert!(is_hr("---"));
        assert!(is_hr("___"));
        assert!(is_hr("***"));
        assert!(!is_hr("--a"));
        assert!(!is_hr("- "));
    }

    #[test]
    fn parses_bullet_list() {
        let r = parse_list_item("- item");
        assert!(r.is_some());
        let (indent, marker, rest) = r.unwrap();
        assert_eq!(indent, 0);
        assert_eq!(marker, "•");
        assert_eq!(rest, "item");
    }

    #[test]
    fn parses_numbered_list() {
        let r = parse_list_item("3. item");
        assert!(r.is_some());
        let (_indent, marker, rest) = r.unwrap();
        assert_eq!(marker, "3.");
        assert_eq!(rest, "item");
    }

    #[test]
    fn inline_bold_keeps_markers_dimmed() {
        let ctx = ctx_default();
        let line = render_inline_line("**hello**", &ctx);
        let s = flat(&line);
        assert!(s.contains("hello"));
        assert!(s.contains("**"));
    }

    #[test]
    fn inline_italic_renders() {
        let ctx = ctx_default();
        let line = render_inline_line("*emph* text", &ctx);
        let s = flat(&line);
        assert!(s.contains("emph"));
    }

    #[test]
    fn inline_code_renders() {
        let ctx = ctx_default();
        let line = render_inline_line("here is `x` code", &ctx);
        let s = flat(&line);
        assert!(s.contains("`x`"));
    }

    #[test]
    fn inline_link_renders() {
        let ctx = ctx_default();
        let line = render_inline_line("see [docs](https://example.com)", &ctx);
        let s = flat(&line);
        assert!(s.contains("docs"));
        assert!(s.contains("example.com"));
    }

    #[test]
    fn render_writes_into_buffer_with_visible_text() {
        use ratatui::buffer::Buffer;
        let area = Rect::new(0, 0, 30, 6);
        let mut buf = Buffer::empty(area);
        let lines = vec![
            "# Title".to_string(),
            "**bold** word".to_string(),
            "plain".to_string(),
        ];
        let mut scroll = 0;
        let cursor = render(
            &mut buf,
            area,
            &lines,
            2, // cursor on "plain" — others should be styled
            0,
            None,
            &mut scroll,
            true,
            &theme(),
        );
        assert!(cursor.is_some());
        let mut text = String::new();
        for y in 0..area.height {
            for x in 0..area.width {
                text.push_str(buf[(x, y)].symbol());
            }
            text.push('\n');
        }
        assert!(text.contains("Title"), "got:\n{text}");
        assert!(text.contains("bold"), "got:\n{text}");
        assert!(text.contains("plain"), "got:\n{text}");
    }

    #[test]
    fn heading_with_inline_code_keeps_bold_modifier() {
        // Regression: `# `text in heading`` — inline code inside a heading
        // must keep the heading's BOLD modifier instead of falling back to
        // plain code style.
        let ctx = ctx_default();
        let line = render_inline_line("# `Text in title in code block`", &ctx);
        // Find the inner-code span whose content equals "Text in title in code block"
        let span = line
            .spans
            .iter()
            .find(|s| s.content == "Text in title in code block")
            .expect("inner code span not found");
        assert!(
            span.style.add_modifier.contains(Modifier::BOLD),
            "heading bold modifier was dropped on inline code: {:?}",
            span.style
        );
    }

    #[test]
    fn heading_with_inline_link_keeps_bold_modifier() {
        let ctx = ctx_default();
        let line = render_inline_line("# See [docs](https://x.test)", &ctx);
        let span = line
            .spans
            .iter()
            .find(|s| s.content == "docs")
            .expect("link label span not found");
        assert!(
            span.style.add_modifier.contains(Modifier::BOLD),
            "heading bold dropped on link label: {:?}",
            span.style
        );
        assert!(
            span.style.add_modifier.contains(Modifier::UNDERLINED),
            "link underline dropped: {:?}",
            span.style
        );
    }

    #[test]
    fn render_keeps_cursor_line_raw_for_editing() {
        use ratatui::buffer::Buffer;
        let area = Rect::new(0, 0, 30, 4);
        let mut buf = Buffer::empty(area);
        let lines = vec!["**bold** here".to_string()];
        let mut scroll = 0;
        // cursor is on line 0 — this should render as raw
        render(
            &mut buf,
            area,
            &lines,
            0,
            0,
            None,
            &mut scroll,
            true,
            &theme(),
        );
        let mut text = String::new();
        for x in 0..area.width {
            text.push_str(buf[(x, 1)].symbol());
        }
        assert!(
            text.contains("**bold**"),
            "raw markdown not preserved on cursor line: {text}"
        );
    }
}
