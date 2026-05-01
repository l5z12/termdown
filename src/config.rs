//! TOML-loaded configuration. Defaults are baked in; user file at
//! `~/.config/termdown/config.toml` (or `%APPDATA%\termdown\config.toml`)
//! overrides any subset.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result};
use crossterm::event::{KeyCode, KeyModifiers};
use ratatui::style::Color;
use serde::{Deserialize, Serialize};

use crate::action::Action;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum KeybindMode {
    #[default]
    Default,
    Vim,
    Nano,
}

impl KeybindMode {
    pub fn label(&self) -> &'static str {
        match self {
            KeybindMode::Default => "DEFAULT",
            KeybindMode::Vim => "VIM",
            KeybindMode::Nano => "NANO",
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DisplayMode {
    Source,
    #[default]
    Split,
    Inline,
}

impl DisplayMode {
    pub fn cycle(self) -> Self {
        match self {
            DisplayMode::Source => DisplayMode::Split,
            DisplayMode::Split => DisplayMode::Inline,
            DisplayMode::Inline => DisplayMode::Source,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            DisplayMode::Source => "SOURCE",
            DisplayMode::Split => "SPLIT",
            DisplayMode::Inline => "INLINE",
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct EditorSettings {
    pub keybind_mode: KeybindMode,
    pub display_mode: DisplayMode,
    pub tab_width: u8,
    /// In inline-preview mode, dim/hide markdown markers on non-cursor lines.
    pub focus_mode: bool,
    /// Soft-wrap long lines in preview.
    pub soft_wrap: bool,
    /// Insert (or keep) a trailing newline when saving.
    pub insert_final_newline: bool,
    /// When typing Tab, insert spaces instead of '\t' (false = literal tab).
    pub indent_with_spaces: bool,
}

impl Default for EditorSettings {
    fn default() -> Self {
        Self {
            keybind_mode: KeybindMode::default(),
            display_mode: DisplayMode::default(),
            tab_width: 4,
            focus_mode: true,
            soft_wrap: true,
            insert_final_newline: true,
            indent_with_spaces: true,
        }
    }
}

/// Every color the editor uses, individually customisable. Names accept
/// standard color names (`red`, `cyan`, `lightblue`, ...) or `#rrggbb` hex.
/// Use `"reset"` or `"default"` to inherit the terminal's default.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct ThemeSettings {
    /// Optional preset name (`dark`, `light`, `solarized-dark`, `solarized-light`,
    /// `monokai`, `gruvbox-dark`, `nord`). Applied first; individual fields
    /// below override it.
    pub preset: String,

    // ---- Headings ----
    pub heading1: String,
    pub heading2: String,
    pub heading3: String,
    pub heading4: String,
    pub heading5: String,
    pub heading6: String,

    // ---- Inline elements ----
    pub code: String,
    pub link: String,
    pub quote: String,
    pub image: String,
    pub footnote: String,
    pub html: String,
    pub task_marker: String,

    // ---- Block elements ----
    pub list_marker: String,
    pub rule: String,
    pub blockquote_marker: String,
    pub code_fence_label: String,

    // ---- UI chrome ----
    pub status_fg: String,
    pub status_bg: String,
    pub title_fg: String,
    pub title_bg: String,
    /// Color used for dimmed markdown markers (e.g. `**` in inline mode).
    pub marker_dim: String,
    pub line_numbers: String,
    pub hints_fg: String,
    pub border: String,
    pub prompt_border: String,
    pub prompt_accent: String,
    pub confirm_border: String,
    pub help_border: String,
    pub help_title: String,
    pub help_key: String,
    pub help_active: String,
    /// Background color used to highlight selection in inline-preview mode.
    pub selection_bg: String,
}

impl Default for ThemeSettings {
    /// Default theme matches Microsoft's `edit`. Title and status bars use
    /// edit's signature blue (#204dbe) with bright-white text; markdown
    /// elements use the bright/normal variants of edit's palette. See
    /// `framebuffer.rs` in microsoft/edit for the source palette.
    fn default() -> Self {
        Self {
            preset: String::new(),
            // Headings — bright variants for clear hierarchy
            heading1: "#ff3e30".into(), // bright red
            heading2: "#00e1f0".into(), // bright cyan
            heading3: "#58ea51".into(), // bright green
            heading4: "#ffc944".into(), // bright yellow
            heading5: "#2f6aff".into(), // bright blue
            heading6: "#fc74ff".into(), // bright magenta
            // Inline elements
            code: "#be9a4a".into(),        // yellow
            link: "#2f6aff".into(),        // bright blue
            quote: "#bebebe".into(),       // foreground
            image: "#bb54be".into(),       // magenta
            footnote: "#2f6aff".into(),    // bright blue
            html: "#808080".into(),        // bright black
            task_marker: "#3fae3a".into(), // green
            // Block elements
            list_marker: "#be9a4a".into(),       // yellow
            rule: "#808080".into(),              // bright black
            blockquote_marker: "#808080".into(), // bright black
            code_fence_label: "#808080".into(),  // bright black
            // UI chrome — edit's signature blue
            status_fg: "#ffffff".into(),      // bright white
            status_bg: "#204dbe".into(),      // blue
            title_fg: "#ffffff".into(),       // bright white
            title_bg: "#204dbe".into(),       // blue
            marker_dim: "#808080".into(),     // bright black
            line_numbers: "#808080".into(),   // bright black
            hints_fg: "#808080".into(),       // bright black
            border: "#808080".into(),         // bright black
            prompt_border: "#be9a4a".into(),  // yellow
            prompt_accent: "#ffc944".into(),  // bright yellow
            confirm_border: "#ff3e30".into(), // bright red
            help_border: "#be9a4a".into(),    // yellow
            help_title: "#ffc944".into(),     // bright yellow
            help_key: "#00e1f0".into(),       // bright cyan
            help_active: "#58ea51".into(),    // bright green
            selection_bg: "#2f6aff".into(),   // bright blue (edit's selection color)
        }
    }
}

impl ThemeSettings {
    /// Apply a named preset. Unknown presets leave the theme unchanged.
    pub fn apply_preset(&mut self, name: &str) {
        match name.trim().to_ascii_lowercase().as_str() {
            "" => {}
            "edit" | "dark" => *self = ThemeSettings::default(),
            "classic" => {
                // The original termdown palette before adopting edit's look.
                *self = Self {
                    preset: "classic".into(),
                    heading1: "magenta".into(),
                    heading2: "cyan".into(),
                    heading3: "green".into(),
                    heading4: "yellow".into(),
                    heading5: "blue".into(),
                    heading6: "blue".into(),
                    code: "lightyellow".into(),
                    link: "lightblue".into(),
                    quote: "gray".into(),
                    image: "magenta".into(),
                    footnote: "lightblue".into(),
                    html: "darkgray".into(),
                    task_marker: "green".into(),
                    list_marker: "yellow".into(),
                    rule: "darkgray".into(),
                    blockquote_marker: "darkgray".into(),
                    code_fence_label: "darkgray".into(),
                    status_fg: "white".into(),
                    status_bg: "blue".into(),
                    title_fg: "black".into(),
                    title_bg: "lightcyan".into(),
                    marker_dim: "darkgray".into(),
                    line_numbers: "darkgray".into(),
                    hints_fg: "darkgray".into(),
                    border: "darkgray".into(),
                    prompt_border: "yellow".into(),
                    prompt_accent: "yellow".into(),
                    confirm_border: "red".into(),
                    help_border: "yellow".into(),
                    help_title: "yellow".into(),
                    help_key: "cyan".into(),
                    help_active: "lightyellow".into(),
                    selection_bg: "darkgray".into(),
                };
            }
            "light" => {
                *self = Self {
                    preset: "light".into(),
                    heading1: "#cc0066".into(),
                    heading2: "#0077aa".into(),
                    heading3: "#117733".into(),
                    heading4: "#996600".into(),
                    heading5: "#003388".into(),
                    heading6: "#003388".into(),
                    code: "#aa5500".into(),
                    link: "#0044aa".into(),
                    quote: "#666666".into(),
                    image: "#aa00aa".into(),
                    footnote: "#0044aa".into(),
                    html: "#999999".into(),
                    task_marker: "#117733".into(),
                    list_marker: "#aa6600".into(),
                    rule: "#999999".into(),
                    blockquote_marker: "#999999".into(),
                    code_fence_label: "#999999".into(),
                    status_fg: "white".into(),
                    status_bg: "#0044aa".into(),
                    title_fg: "white".into(),
                    title_bg: "#0066cc".into(),
                    marker_dim: "#bbbbbb".into(),
                    line_numbers: "#bbbbbb".into(),
                    hints_fg: "#888888".into(),
                    border: "#cccccc".into(),
                    prompt_border: "#aa6600".into(),
                    prompt_accent: "#aa6600".into(),
                    confirm_border: "#cc0033".into(),
                    help_border: "#aa6600".into(),
                    help_title: "#aa6600".into(),
                    help_key: "#0077aa".into(),
                    help_active: "#aa5500".into(),
                    selection_bg: "#cce0ff".into(),
                };
            }
            "solarized-dark" => {
                *self = Self {
                    preset: "solarized-dark".into(),
                    heading1: "#d33682".into(), // magenta
                    heading2: "#268bd2".into(), // blue
                    heading3: "#859900".into(), // green
                    heading4: "#b58900".into(), // yellow
                    heading5: "#2aa198".into(), // cyan
                    heading6: "#6c71c4".into(), // violet
                    code: "#cb4b16".into(),     // orange
                    link: "#268bd2".into(),
                    quote: "#93a1a1".into(),
                    image: "#d33682".into(),
                    footnote: "#268bd2".into(),
                    html: "#586e75".into(),
                    task_marker: "#859900".into(),
                    list_marker: "#b58900".into(),
                    rule: "#586e75".into(),
                    blockquote_marker: "#586e75".into(),
                    code_fence_label: "#586e75".into(),
                    status_fg: "#fdf6e3".into(),
                    status_bg: "#073642".into(),
                    title_fg: "#fdf6e3".into(),
                    title_bg: "#268bd2".into(),
                    marker_dim: "#586e75".into(),
                    line_numbers: "#586e75".into(),
                    hints_fg: "#586e75".into(),
                    border: "#586e75".into(),
                    prompt_border: "#b58900".into(),
                    prompt_accent: "#b58900".into(),
                    confirm_border: "#dc322f".into(),
                    help_border: "#b58900".into(),
                    help_title: "#b58900".into(),
                    help_key: "#2aa198".into(),
                    help_active: "#cb4b16".into(),
                    selection_bg: "#073642".into(),
                };
            }
            "solarized-light" => {
                *self = Self {
                    preset: "solarized-light".into(),
                    heading1: "#d33682".into(),
                    heading2: "#268bd2".into(),
                    heading3: "#859900".into(),
                    heading4: "#b58900".into(),
                    heading5: "#2aa198".into(),
                    heading6: "#6c71c4".into(),
                    code: "#cb4b16".into(),
                    link: "#268bd2".into(),
                    quote: "#586e75".into(),
                    image: "#d33682".into(),
                    footnote: "#268bd2".into(),
                    html: "#93a1a1".into(),
                    task_marker: "#859900".into(),
                    list_marker: "#b58900".into(),
                    rule: "#93a1a1".into(),
                    blockquote_marker: "#93a1a1".into(),
                    code_fence_label: "#93a1a1".into(),
                    status_fg: "#fdf6e3".into(),
                    status_bg: "#268bd2".into(),
                    title_fg: "#fdf6e3".into(),
                    title_bg: "#073642".into(),
                    marker_dim: "#93a1a1".into(),
                    line_numbers: "#93a1a1".into(),
                    hints_fg: "#93a1a1".into(),
                    border: "#93a1a1".into(),
                    prompt_border: "#b58900".into(),
                    prompt_accent: "#b58900".into(),
                    confirm_border: "#dc322f".into(),
                    help_border: "#b58900".into(),
                    help_title: "#b58900".into(),
                    help_key: "#2aa198".into(),
                    help_active: "#cb4b16".into(),
                    selection_bg: "#eee8d5".into(),
                };
            }
            "monokai" => {
                *self = Self {
                    preset: "monokai".into(),
                    heading1: "#f92672".into(),
                    heading2: "#66d9ef".into(),
                    heading3: "#a6e22e".into(),
                    heading4: "#fd971f".into(),
                    heading5: "#ae81ff".into(),
                    heading6: "#ae81ff".into(),
                    code: "#e6db74".into(),
                    link: "#66d9ef".into(),
                    quote: "#75715e".into(),
                    image: "#f92672".into(),
                    footnote: "#66d9ef".into(),
                    html: "#75715e".into(),
                    task_marker: "#a6e22e".into(),
                    list_marker: "#fd971f".into(),
                    rule: "#75715e".into(),
                    blockquote_marker: "#75715e".into(),
                    code_fence_label: "#75715e".into(),
                    status_fg: "#f8f8f2".into(),
                    status_bg: "#272822".into(),
                    title_fg: "#272822".into(),
                    title_bg: "#a6e22e".into(),
                    marker_dim: "#49483e".into(),
                    line_numbers: "#75715e".into(),
                    hints_fg: "#75715e".into(),
                    border: "#49483e".into(),
                    prompt_border: "#fd971f".into(),
                    prompt_accent: "#fd971f".into(),
                    confirm_border: "#f92672".into(),
                    help_border: "#fd971f".into(),
                    help_title: "#fd971f".into(),
                    help_key: "#66d9ef".into(),
                    help_active: "#e6db74".into(),
                    selection_bg: "#49483e".into(),
                };
            }
            "gruvbox-dark" => {
                *self = Self {
                    preset: "gruvbox-dark".into(),
                    heading1: "#fb4934".into(),
                    heading2: "#83a598".into(),
                    heading3: "#b8bb26".into(),
                    heading4: "#fabd2f".into(),
                    heading5: "#d3869b".into(),
                    heading6: "#8ec07c".into(),
                    code: "#fe8019".into(),
                    link: "#83a598".into(),
                    quote: "#a89984".into(),
                    image: "#d3869b".into(),
                    footnote: "#83a598".into(),
                    html: "#928374".into(),
                    task_marker: "#b8bb26".into(),
                    list_marker: "#fabd2f".into(),
                    rule: "#928374".into(),
                    blockquote_marker: "#928374".into(),
                    code_fence_label: "#928374".into(),
                    status_fg: "#ebdbb2".into(),
                    status_bg: "#3c3836".into(),
                    title_fg: "#282828".into(),
                    title_bg: "#fabd2f".into(),
                    marker_dim: "#665c54".into(),
                    line_numbers: "#665c54".into(),
                    hints_fg: "#928374".into(),
                    border: "#504945".into(),
                    prompt_border: "#fabd2f".into(),
                    prompt_accent: "#fabd2f".into(),
                    confirm_border: "#fb4934".into(),
                    help_border: "#fabd2f".into(),
                    help_title: "#fabd2f".into(),
                    help_key: "#83a598".into(),
                    help_active: "#fe8019".into(),
                    selection_bg: "#504945".into(),
                };
            }
            "nord" => {
                *self = Self {
                    preset: "nord".into(),
                    heading1: "#bf616a".into(),
                    heading2: "#88c0d0".into(),
                    heading3: "#a3be8c".into(),
                    heading4: "#ebcb8b".into(),
                    heading5: "#b48ead".into(),
                    heading6: "#5e81ac".into(),
                    code: "#d08770".into(),
                    link: "#88c0d0".into(),
                    quote: "#d8dee9".into(),
                    image: "#b48ead".into(),
                    footnote: "#88c0d0".into(),
                    html: "#4c566a".into(),
                    task_marker: "#a3be8c".into(),
                    list_marker: "#ebcb8b".into(),
                    rule: "#4c566a".into(),
                    blockquote_marker: "#4c566a".into(),
                    code_fence_label: "#4c566a".into(),
                    status_fg: "#eceff4".into(),
                    status_bg: "#3b4252".into(),
                    title_fg: "#2e3440".into(),
                    title_bg: "#88c0d0".into(),
                    marker_dim: "#4c566a".into(),
                    line_numbers: "#4c566a".into(),
                    hints_fg: "#4c566a".into(),
                    border: "#4c566a".into(),
                    prompt_border: "#ebcb8b".into(),
                    prompt_accent: "#ebcb8b".into(),
                    confirm_border: "#bf616a".into(),
                    help_border: "#ebcb8b".into(),
                    help_title: "#ebcb8b".into(),
                    help_key: "#88c0d0".into(),
                    help_active: "#d08770".into(),
                    selection_bg: "#434c5e".into(),
                };
            }
            _ => {}
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Config {
    pub editor: EditorSettings,
    pub theme: ThemeSettings,
    /// User-level overrides that apply to *all* keybind modes (after the
    /// mode-specific defaults). Keys are like "ctrl+shift+t".
    pub bindings: HashMap<String, String>,
}

/// A user-supplied theme block. Every field is optional so we can tell
/// "user didn't specify this" from "user set this to the same value as the
/// default", which matters when applying a preset.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawTheme {
    preset: Option<String>,
    heading1: Option<String>,
    heading2: Option<String>,
    heading3: Option<String>,
    heading4: Option<String>,
    heading5: Option<String>,
    heading6: Option<String>,
    code: Option<String>,
    link: Option<String>,
    quote: Option<String>,
    image: Option<String>,
    footnote: Option<String>,
    html: Option<String>,
    task_marker: Option<String>,
    list_marker: Option<String>,
    rule: Option<String>,
    blockquote_marker: Option<String>,
    code_fence_label: Option<String>,
    status_fg: Option<String>,
    status_bg: Option<String>,
    title_fg: Option<String>,
    title_bg: Option<String>,
    marker_dim: Option<String>,
    line_numbers: Option<String>,
    hints_fg: Option<String>,
    border: Option<String>,
    prompt_border: Option<String>,
    prompt_accent: Option<String>,
    confirm_border: Option<String>,
    help_border: Option<String>,
    help_title: Option<String>,
    help_key: Option<String>,
    help_active: Option<String>,
    selection_bg: Option<String>,
}

impl RawTheme {
    fn into_theme(self) -> ThemeSettings {
        let mut t = ThemeSettings::default();
        if let Some(ref p) = self.preset {
            t.apply_preset(p);
            t.preset = p.clone();
        }
        macro_rules! ov {
            ($field:ident) => {
                if let Some(v) = self.$field {
                    t.$field = v;
                }
            };
        }
        ov!(heading1);
        ov!(heading2);
        ov!(heading3);
        ov!(heading4);
        ov!(heading5);
        ov!(heading6);
        ov!(code);
        ov!(link);
        ov!(quote);
        ov!(image);
        ov!(footnote);
        ov!(html);
        ov!(task_marker);
        ov!(list_marker);
        ov!(rule);
        ov!(blockquote_marker);
        ov!(code_fence_label);
        ov!(status_fg);
        ov!(status_bg);
        ov!(title_fg);
        ov!(title_bg);
        ov!(marker_dim);
        ov!(line_numbers);
        ov!(hints_fg);
        ov!(border);
        ov!(prompt_border);
        ov!(prompt_accent);
        ov!(confirm_border);
        ov!(help_border);
        ov!(help_title);
        ov!(help_key);
        ov!(help_active);
        ov!(selection_bg);
        t
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawConfig {
    editor: EditorSettings,
    theme: RawTheme,
    bindings: HashMap<String, String>,
}

impl Config {
    pub fn default_path() -> Option<PathBuf> {
        let cfg = dirs::config_dir()?.join("termdown").join("config.toml");
        Some(cfg)
    }

    pub fn load_or_default(custom: Option<PathBuf>) -> Result<(Self, Option<PathBuf>)> {
        let path = custom.or_else(Self::default_path);
        let Some(p) = path else {
            return Ok((Self::default(), None));
        };
        if !p.exists() {
            return Ok((Self::default(), Some(p)));
        }
        let text =
            fs::read_to_string(&p).with_context(|| format!("reading config {}", p.display()))?;
        let cfg = Self::parse_str(&text).with_context(|| format!("parsing {}", p.display()))?;
        Ok((cfg, Some(p)))
    }

    pub fn parse_str(s: &str) -> Result<Self> {
        let raw: RawConfig = toml::from_str(s)?;
        Ok(Self {
            editor: raw.editor,
            theme: raw.theme.into_theme(),
            bindings: raw.bindings,
        })
    }

    /// Resolve `bindings` map into (KeyBinding, Action) pairs, dropping ones
    /// that fail to parse.
    pub fn parsed_overrides(&self) -> Vec<(KeyBinding, Action)> {
        let mut out = Vec::new();
        for (k, v) in &self.bindings {
            let Ok(kb) = parse_key(k) else {
                continue;
            };
            let Ok(action) = v.parse::<Action>() else {
                continue;
            };
            out.push((kb, action));
        }
        out
    }
}

/// Parse a color name into a ratatui Color. Accepts standard names plus
/// hex like "#ff8800".
pub fn parse_color(s: &str) -> Color {
    let s = s.trim();
    if let Some(hex) = s.strip_prefix('#')
        && hex.len() == 6
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&hex[0..2], 16),
            u8::from_str_radix(&hex[2..4], 16),
            u8::from_str_radix(&hex[4..6], 16),
        )
    {
        return Color::Rgb(r, g, b);
    }
    match s.to_ascii_lowercase().as_str() {
        "black" => Color::Black,
        "red" => Color::Red,
        "green" => Color::Green,
        "yellow" => Color::Yellow,
        "blue" => Color::Blue,
        "magenta" | "purple" => Color::Magenta,
        "cyan" => Color::Cyan,
        "gray" | "grey" => Color::Gray,
        "darkgray" | "darkgrey" => Color::DarkGray,
        "lightred" => Color::LightRed,
        "lightgreen" => Color::LightGreen,
        "lightyellow" => Color::LightYellow,
        "lightblue" => Color::LightBlue,
        "lightmagenta" | "lightpurple" => Color::LightMagenta,
        "lightcyan" => Color::LightCyan,
        "white" => Color::White,
        "reset" | "default" => Color::Reset,
        _ => Color::Reset,
    }
}

/// (KeyCode, KeyModifiers) but with a stable Eq/Hash impl tolerant of the
/// fact that `KeyEvent::SHIFT` is sometimes set on uppercase chars.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyBinding {
    pub code: KeyCode,
    pub mods: KeyModifiers,
}

impl KeyBinding {
    pub fn new(code: KeyCode, mods: KeyModifiers) -> Self {
        Self {
            code: normalize_code(code, mods),
            mods: normalize_mods(code, mods),
        }
    }

    pub fn from_event(ev: crossterm::event::KeyEvent) -> Self {
        Self::new(ev.code, ev.modifiers)
    }
}

/// Terminals are inconsistent about how they report Shift+letter — some send
/// `(Char('I'), SHIFT)`, others `(Char('I'), NONE)`, others `(Char('i'),
/// SHIFT)`. We canonicalise to UPPERCASE letter without SHIFT for shifted
/// alphabetics, and lowercase without SHIFT for unshifted. The casing thus
/// fully encodes the Shift state for plain alphabetic keys, and our keymap
/// can register `Char('I')` for one binding and `Char('i')` for another.
fn normalize_code(code: KeyCode, mods: KeyModifiers) -> KeyCode {
    if let KeyCode::Char(c) = code
        && c.is_ascii_alphabetic()
        && !mods.contains(KeyModifiers::CONTROL)
        && !mods.contains(KeyModifiers::ALT)
        && mods.contains(KeyModifiers::SHIFT)
        && c.is_ascii_lowercase()
    {
        return KeyCode::Char(c.to_ascii_uppercase());
    }
    code
}

fn normalize_mods(code: KeyCode, mods: KeyModifiers) -> KeyModifiers {
    let mut m = mods;
    if let KeyCode::Char(c) = code {
        // For plain alphabetic chars without Ctrl/Alt, drop the Shift bit
        // because the casing already encodes it.
        if c.is_ascii_alphabetic()
            && !m.contains(KeyModifiers::CONTROL)
            && !m.contains(KeyModifiers::ALT)
        {
            m.remove(KeyModifiers::SHIFT);
        }
    }
    m
}

/// Parse strings like "ctrl+s", "alt+1", "F1", "ctrl+shift+s", "esc", "tab".
pub fn parse_key(s: &str) -> Result<KeyBinding> {
    let s = s.trim();
    let mut mods = KeyModifiers::NONE;
    let mut last: Option<&str> = None;
    for part in s.split('+') {
        let p = part.trim();
        match p.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => mods |= KeyModifiers::CONTROL,
            "alt" | "meta" | "opt" | "option" => mods |= KeyModifiers::ALT,
            "shift" => mods |= KeyModifiers::SHIFT,
            _ => last = Some(p),
        }
    }
    let token = last.ok_or_else(|| anyhow::anyhow!("missing key in '{}'", s))?;
    let code = parse_code_token(token)?;
    Ok(KeyBinding::new(code, mods))
}

fn parse_code_token(t: &str) -> Result<KeyCode> {
    let lower = t.to_ascii_lowercase();
    Ok(match lower.as_str() {
        "esc" | "escape" => KeyCode::Esc,
        "enter" | "return" | "ret" => KeyCode::Enter,
        "tab" => KeyCode::Tab,
        "backspace" | "bs" => KeyCode::Backspace,
        "space" | "spc" => KeyCode::Char(' '),
        "left" => KeyCode::Left,
        "right" => KeyCode::Right,
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        "home" => KeyCode::Home,
        "end" => KeyCode::End,
        "pageup" | "pgup" => KeyCode::PageUp,
        "pagedown" | "pgdn" => KeyCode::PageDown,
        "delete" | "del" => KeyCode::Delete,
        "insert" | "ins" => KeyCode::Insert,
        s if s.starts_with('f') && s.len() <= 3 => {
            let n: u8 = s[1..]
                .parse()
                .map_err(|_| anyhow::anyhow!("bad function key '{}'", t))?;
            KeyCode::F(n)
        }
        _ => {
            let chars: Vec<char> = t.chars().collect();
            if chars.len() == 1 {
                KeyCode::Char(chars[0])
            } else {
                anyhow::bail!("unknown key token '{}'", t);
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_basic_keys() {
        let b = parse_key("ctrl+s").unwrap();
        assert_eq!(b.mods, KeyModifiers::CONTROL);
        assert_eq!(b.code, KeyCode::Char('s'));

        let b = parse_key("Alt+1").unwrap();
        assert_eq!(b.mods, KeyModifiers::ALT);
        assert_eq!(b.code, KeyCode::Char('1'));

        let b = parse_key("F1").unwrap();
        assert_eq!(b.code, KeyCode::F(1));

        let b = parse_key("ctrl+shift+s").unwrap();
        assert!(b.mods.contains(KeyModifiers::CONTROL));
        assert!(b.mods.contains(KeyModifiers::SHIFT));

        let b = parse_key("esc").unwrap();
        assert_eq!(b.code, KeyCode::Esc);
    }

    #[test]
    fn parses_color_named_and_hex() {
        assert_eq!(parse_color("magenta"), Color::Magenta);
        assert_eq!(parse_color("#ff8800"), Color::Rgb(0xff, 0x88, 0x00));
        assert_eq!(parse_color("LightCyan"), Color::LightCyan);
    }

    #[test]
    fn loads_full_config() {
        let toml_text = r##"
[editor]
keybind_mode = "vim"
display_mode = "inline"
tab_width = 2
focus_mode = false

[theme]
heading1 = "#ff5577"

[bindings]
"ctrl+t" = "toggle_display_mode"
"##;
        let cfg = Config::parse_str(toml_text).unwrap();
        assert_eq!(cfg.editor.keybind_mode, KeybindMode::Vim);
        assert_eq!(cfg.editor.display_mode, DisplayMode::Inline);
        assert_eq!(cfg.editor.tab_width, 2);
        assert!(!cfg.editor.focus_mode);
        assert_eq!(cfg.theme.heading1, "#ff5577");
        assert!(cfg.bindings.contains_key("ctrl+t"));
    }

    #[test]
    fn empty_config_uses_defaults() {
        let cfg = Config::parse_str("").unwrap();
        assert_eq!(cfg.editor.keybind_mode, KeybindMode::Default);
        assert_eq!(cfg.editor.display_mode, DisplayMode::Split);
        // Default theme matches microsoft/edit's signature blue + bright palette.
        assert_eq!(cfg.theme.title_bg, "#204dbe");
        assert_eq!(cfg.theme.heading1, "#ff3e30");
    }

    #[test]
    fn binding_overrides_resolve() {
        let toml_text = r#"
[bindings]
"ctrl+t" = "toggle_display_mode"
"ctrl+shift+s" = "save_as"
"#;
        let cfg = Config::parse_str(toml_text).unwrap();
        let v = cfg.parsed_overrides();
        assert_eq!(v.len(), 2);
    }

    #[test]
    fn preset_changes_all_theme_colors() {
        let cfg = Config::parse_str("[theme]\npreset = \"nord\"\n").unwrap();
        // Nord should differ from defaults across the board.
        assert_eq!(cfg.theme.preset, "nord");
        assert_ne!(cfg.theme.heading1, ThemeSettings::default().heading1);
        assert_ne!(cfg.theme.code, ThemeSettings::default().code);
        assert_ne!(cfg.theme.status_bg, ThemeSettings::default().status_bg);
    }

    #[test]
    fn preset_then_field_override() {
        let toml_text = concat!(
            "[theme]\n",
            "preset = \"nord\"\n",
            "heading1 = \"#ff0000\"\n",
        );
        let cfg = Config::parse_str(toml_text).unwrap();
        // heading1 overridden, others come from nord
        assert_eq!(cfg.theme.heading1, "#ff0000");
        assert_eq!(cfg.theme.heading2, "#88c0d0"); // nord blue
    }

    #[test]
    fn unknown_preset_is_ignored() {
        let cfg = Config::parse_str("[theme]\npreset = \"bogus\"\n").unwrap();
        // Unknown preset doesn't change defaults.
        assert_eq!(cfg.theme.heading1, ThemeSettings::default().heading1);
    }

    #[test]
    fn every_theme_field_is_overridable() {
        // Override one of each previously-hardcoded color and verify the
        // round-trip through parse_str produces the requested value.
        let toml_text = r##"
[theme]
heading1 = "#111111"
heading2 = "#222222"
heading3 = "#333333"
heading4 = "#444444"
heading5 = "#555555"
heading6 = "#666666"
code = "#aaaa00"
link = "#0000aa"
quote = "#888888"
image = "#ff00ff"
footnote = "#00ffff"
html = "#777777"
task_marker = "#00ff00"
list_marker = "#ffaa00"
rule = "#999999"
blockquote_marker = "#9999aa"
code_fence_label = "#bbbbcc"
status_fg = "#ddeeff"
status_bg = "#102030"
title_fg = "#abcdef"
title_bg = "#fedcba"
marker_dim = "#bbccdd"
line_numbers = "#445566"
hints_fg = "#778899"
border = "#aabbcc"
prompt_border = "#ddccbb"
prompt_accent = "#ccbbaa"
confirm_border = "#ff3344"
help_border = "#33ff44"
help_title = "#3344ff"
help_key = "#aa55ee"
help_active = "#eeaa55"
selection_bg = "#223344"
"##;
        let cfg = Config::parse_str(toml_text).unwrap();
        assert_eq!(cfg.theme.heading1, "#111111");
        assert_eq!(cfg.theme.heading6, "#666666");
        assert_eq!(cfg.theme.code, "#aaaa00");
        assert_eq!(cfg.theme.image, "#ff00ff");
        assert_eq!(cfg.theme.html, "#777777");
        assert_eq!(cfg.theme.task_marker, "#00ff00");
        assert_eq!(cfg.theme.line_numbers, "#445566");
        assert_eq!(cfg.theme.hints_fg, "#778899");
        assert_eq!(cfg.theme.border, "#aabbcc");
        assert_eq!(cfg.theme.prompt_border, "#ddccbb");
        assert_eq!(cfg.theme.prompt_accent, "#ccbbaa");
        assert_eq!(cfg.theme.confirm_border, "#ff3344");
        assert_eq!(cfg.theme.help_title, "#3344ff");
        assert_eq!(cfg.theme.help_key, "#aa55ee");
        assert_eq!(cfg.theme.selection_bg, "#223344");
        assert_eq!(cfg.theme.blockquote_marker, "#9999aa");
        assert_eq!(cfg.theme.code_fence_label, "#bbbbcc");
    }

    #[test]
    fn all_named_presets_load() {
        for preset in [
            "dark",
            "light",
            "solarized-dark",
            "solarized-light",
            "monokai",
            "gruvbox-dark",
            "nord",
        ] {
            let toml = format!("[theme]\npreset = \"{preset}\"\n");
            let cfg =
                Config::parse_str(&toml).unwrap_or_else(|e| panic!("preset {preset} failed: {e}"));
            assert!(
                !cfg.theme.heading1.is_empty(),
                "preset {preset} produced empty heading1"
            );
        }
    }
}
