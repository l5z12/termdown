//! Render markdown source into a `Vec<Line>` for ratatui, fully themed.

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use crate::config::{ThemeSettings, parse_color};

#[derive(Default, Clone)]
struct InlineStyle {
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
    link: bool,
    heading: Option<u8>,
    quote: bool,
}

struct ThemeColors {
    headings: [Color; 6],
    code: Color,
    link: Color,
    quote: Color,
    image: Color,
    footnote: Color,
    html: Color,
    task_marker: Color,
    list_marker: Color,
    rule: Color,
    blockquote_marker: Color,
    code_fence_label: Color,
}

impl ThemeColors {
    fn from(t: &ThemeSettings) -> Self {
        Self {
            headings: [
                parse_color(&t.heading1),
                parse_color(&t.heading2),
                parse_color(&t.heading3),
                parse_color(&t.heading4),
                parse_color(&t.heading5),
                parse_color(&t.heading6),
            ],
            code: parse_color(&t.code),
            link: parse_color(&t.link),
            quote: parse_color(&t.quote),
            image: parse_color(&t.image),
            footnote: parse_color(&t.footnote),
            html: parse_color(&t.html),
            task_marker: parse_color(&t.task_marker),
            list_marker: parse_color(&t.list_marker),
            rule: parse_color(&t.rule),
            blockquote_marker: parse_color(&t.blockquote_marker),
            code_fence_label: parse_color(&t.code_fence_label),
        }
    }
}

impl InlineStyle {
    fn to_style(&self, c: &ThemeColors) -> Style {
        let mut s = Style::default();
        let mut m = Modifier::empty();
        if self.bold {
            m |= Modifier::BOLD;
        }
        if self.italic {
            m |= Modifier::ITALIC;
        }
        if self.strike {
            m |= Modifier::CROSSED_OUT;
        }
        if let Some(level) = self.heading {
            m |= Modifier::BOLD;
            s = s.fg(c.headings[(level as usize - 1).min(5)]);
        }
        if self.code {
            s = s.fg(c.code);
        }
        if self.link {
            s = s.fg(c.link);
            m |= Modifier::UNDERLINED;
        }
        if self.quote {
            s = s.fg(c.quote);
            m |= Modifier::ITALIC;
        }
        s.add_modifier(m)
    }
}

struct Renderer<'a> {
    lines: Vec<Line<'static>>,
    current: Vec<Span<'static>>,
    style: InlineStyle,
    list_stack: Vec<ListState>,
    pending_break: bool,
    colors: &'a ThemeColors,
}

#[derive(Clone)]
struct ListState {
    ordered: bool,
    next_index: u64,
}

impl<'a> Renderer<'a> {
    fn new(colors: &'a ThemeColors) -> Self {
        Self {
            lines: Vec::new(),
            current: Vec::new(),
            style: InlineStyle::default(),
            list_stack: Vec::new(),
            pending_break: false,
            colors,
        }
    }

    fn flush_line(&mut self) {
        let spans = std::mem::take(&mut self.current);
        self.lines.push(Line::from(spans));
    }

    fn push_text(&mut self, t: &str) {
        let style = self.style.to_style(self.colors);
        let mut first = true;
        for chunk in t.split('\n') {
            if !first {
                self.flush_line();
            }
            if !chunk.is_empty() {
                self.current.push(Span::styled(chunk.to_string(), style));
            }
            first = false;
        }
    }

    fn push_blank(&mut self) {
        self.flush_line();
    }

    fn list_marker(&self) -> Option<String> {
        let depth = self.list_stack.len();
        if depth == 0 {
            return None;
        }
        let indent = "  ".repeat(depth - 1);
        let last = self.list_stack.last().unwrap();
        if last.ordered {
            Some(format!("{indent}{}. ", last.next_index))
        } else {
            Some(format!("{indent}• "))
        }
    }
}

pub fn render(source: &str, theme: &ThemeSettings) -> Vec<Line<'static>> {
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    opts.insert(Options::ENABLE_TABLES);
    opts.insert(Options::ENABLE_TASKLISTS);
    opts.insert(Options::ENABLE_FOOTNOTES);
    let parser = Parser::new_ext(source, opts);

    let colors = ThemeColors::from(theme);
    let mut r = Renderer::new(&colors);

    for event in parser {
        match event {
            Event::Start(tag) => start_tag(&mut r, tag),
            Event::End(tag) => end_tag(&mut r, tag),
            Event::Text(t) => r.push_text(&t),
            Event::Code(t) => {
                let mut s = r.style.clone();
                s.code = true;
                let style = s.to_style(r.colors);
                r.current.push(Span::styled(format!("`{t}`"), style));
            }
            Event::SoftBreak => {
                r.current.push(Span::raw(" "));
            }
            Event::HardBreak => {
                r.flush_line();
            }
            Event::Rule => {
                r.flush_line();
                r.current.push(Span::styled(
                    "─".repeat(40),
                    Style::default().fg(r.colors.rule),
                ));
                r.flush_line();
            }
            Event::TaskListMarker(checked) => {
                let mark = if checked { "[x] " } else { "[ ] " };
                r.current.push(Span::styled(
                    mark.to_string(),
                    Style::default().fg(r.colors.task_marker),
                ));
            }
            Event::Html(h) | Event::InlineHtml(h) => {
                r.current.push(Span::styled(
                    h.to_string(),
                    Style::default().fg(r.colors.html),
                ));
            }
            Event::FootnoteReference(name) => {
                r.current.push(Span::styled(
                    format!("[^{name}]"),
                    Style::default().fg(r.colors.footnote),
                ));
            }
            _ => {}
        }
    }
    if !r.current.is_empty() {
        r.flush_line();
    }
    r.lines
}

fn start_tag(r: &mut Renderer<'_>, tag: Tag<'_>) {
    match tag {
        Tag::Heading { level, .. } => {
            if !r.current.is_empty() {
                r.flush_line();
            }
            let n = match level {
                HeadingLevel::H1 => 1,
                HeadingLevel::H2 => 2,
                HeadingLevel::H3 => 3,
                HeadingLevel::H4 => 4,
                HeadingLevel::H5 => 5,
                HeadingLevel::H6 => 6,
            };
            r.style.heading = Some(n);
            let prefix = format!("{} ", "#".repeat(n as usize));
            let style = r.style.to_style(r.colors);
            r.current.push(Span::styled(prefix, style));
        }
        Tag::Paragraph if !r.current.is_empty() => {
            r.flush_line();
        }
        Tag::BlockQuote(_) => {
            if !r.current.is_empty() {
                r.flush_line();
            }
            r.style.quote = true;
            r.current.push(Span::styled(
                "│ ".to_string(),
                Style::default().fg(r.colors.blockquote_marker),
            ));
        }
        Tag::CodeBlock(kind) => {
            if !r.current.is_empty() {
                r.flush_line();
            }
            let lang = match kind {
                CodeBlockKind::Fenced(l) => l.to_string(),
                CodeBlockKind::Indented => String::new(),
            };
            let label = if lang.is_empty() {
                "─── code".to_string()
            } else {
                format!("─── code ({lang})")
            };
            r.current.push(Span::styled(
                label,
                Style::default().fg(r.colors.code_fence_label),
            ));
            r.flush_line();
            r.style.code = true;
        }
        Tag::List(start) => {
            if !r.current.is_empty() {
                r.flush_line();
            }
            r.list_stack.push(ListState {
                ordered: start.is_some(),
                next_index: start.unwrap_or(1),
            });
        }
        Tag::Item => {
            if !r.current.is_empty() {
                r.flush_line();
            }
            if let Some(marker) = r.list_marker() {
                r.current.push(Span::styled(
                    marker,
                    Style::default().fg(r.colors.list_marker),
                ));
            }
            if let Some(last) = r.list_stack.last_mut() {
                last.next_index += 1;
            }
        }
        Tag::Emphasis => r.style.italic = true,
        Tag::Strong => r.style.bold = true,
        Tag::Strikethrough => r.style.strike = true,
        Tag::Link { dest_url, .. } => {
            r.style.link = true;
            let _ = dest_url;
        }
        Tag::Image {
            dest_url, title, ..
        } => {
            let label = if !title.is_empty() {
                format!("[image: {}]", title)
            } else {
                format!("[image: {}]", dest_url)
            };
            r.current.push(Span::styled(
                label,
                Style::default()
                    .fg(r.colors.image)
                    .add_modifier(Modifier::ITALIC),
            ));
        }
        _ => {}
    }
}

fn end_tag(r: &mut Renderer<'_>, tag: TagEnd) {
    match tag {
        TagEnd::Heading(_) => {
            r.style.heading = None;
            r.flush_line();
            r.pending_break = true;
        }
        TagEnd::Paragraph => {
            r.flush_line();
            r.push_blank();
        }
        TagEnd::BlockQuote(_) => {
            r.style.quote = false;
            r.flush_line();
        }
        TagEnd::CodeBlock => {
            r.style.code = false;
            if !r.current.is_empty() {
                r.flush_line();
            }
            r.current.push(Span::styled(
                "───".to_string(),
                Style::default().fg(r.colors.code_fence_label),
            ));
            r.flush_line();
        }
        TagEnd::List(_) => {
            r.list_stack.pop();
            if r.list_stack.is_empty() {
                r.flush_line();
            }
        }
        TagEnd::Item => {
            r.flush_line();
        }
        TagEnd::Emphasis => r.style.italic = false,
        TagEnd::Strong => r.style.bold = false,
        TagEnd::Strikethrough => r.style.strike = false,
        TagEnd::Link => r.style.link = false,
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme() -> ThemeSettings {
        ThemeSettings::default()
    }

    fn flatten(lines: &[Line<'_>]) -> String {
        lines
            .iter()
            .map(|l| {
                l.spans
                    .iter()
                    .map(|s| s.content.as_ref())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn renders_heading() {
        let out = render("# Hello\n", &theme());
        let s = flatten(&out);
        assert!(s.contains("# Hello"), "got: {s:?}");
    }

    #[test]
    fn renders_bullet_list() {
        let out = render("- one\n- two\n", &theme());
        let s = flatten(&out);
        assert!(s.contains("• one"), "got: {s:?}");
        assert!(s.contains("• two"), "got: {s:?}");
    }

    #[test]
    fn renders_ordered_list() {
        let out = render("1. one\n2. two\n", &theme());
        let s = flatten(&out);
        assert!(s.contains("1. one"), "got: {s:?}");
        assert!(s.contains("2. two"), "got: {s:?}");
    }

    #[test]
    fn renders_code_block() {
        let out = render("```rust\nfn x() {}\n```\n", &theme());
        let s = flatten(&out);
        assert!(s.contains("fn x() {}"), "got: {s:?}");
        assert!(s.contains("code"), "got: {s:?}");
    }

    #[test]
    fn renders_blockquote() {
        let out = render("> a quote\n", &theme());
        let s = flatten(&out);
        assert!(s.contains("a quote"), "got: {s:?}");
    }

    #[test]
    fn renders_inline_styles() {
        let out = render("**bold** and *italic* and `code`\n", &theme());
        let s = flatten(&out);
        assert!(s.contains("bold"), "got: {s:?}");
        assert!(s.contains("italic"), "got: {s:?}");
        assert!(s.contains("`code`"), "got: {s:?}");
    }

    #[test]
    fn renders_task_list() {
        let out = render("- [x] done\n- [ ] todo\n", &theme());
        let s = flatten(&out);
        assert!(s.contains("done"), "got: {s:?}");
        assert!(s.contains("todo"), "got: {s:?}");
    }

    #[test]
    fn renders_hr() {
        let out = render("a\n\n---\n\nb\n", &theme());
        let s = flatten(&out);
        assert!(s.contains("─"), "got: {s:?}");
    }

    #[test]
    fn theme_colors_are_applied() {
        let mut t = theme();
        t.heading1 = "#abcdef".into();
        let out = render("# hi", &t);
        let h_style = out[0].spans[0].style;
        assert_eq!(h_style.fg, Some(Color::Rgb(0xab, 0xcd, 0xef)));
    }
}
