//! Per-mode keymaps. Each `KeybindMode` plus the in-prompt/help/confirm
//! states resolve a `KeyEvent` to either an `Action` or — in vim mode —
//! a multi-key sequence handled inline.

use std::collections::HashMap;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::action::Action;
use crate::config::{Config, KeyBinding, KeybindMode};

#[derive(Debug, Default)]
pub struct Keymap {
    map: HashMap<KeyBinding, Action>,
}

impl Keymap {
    pub fn lookup(&self, key: KeyEvent) -> Option<Action> {
        self.map.get(&KeyBinding::from_event(key)).copied()
    }

    pub fn insert(&mut self, kb: KeyBinding, a: Action) {
        self.map.insert(kb, a);
    }

    pub fn extend(&mut self, other: Self) {
        self.map.extend(other.map);
    }

    pub fn merge_overrides(&mut self, overrides: &[(KeyBinding, Action)]) {
        for (k, a) in overrides {
            self.map.insert(*k, *a);
        }
    }
}

fn kb(code: KeyCode, mods: KeyModifiers) -> KeyBinding {
    KeyBinding::new(code, mods)
}

/// Universal bindings shared by all modes (function keys, etc.).
pub fn universal() -> Keymap {
    let mut m = Keymap::default();
    m.insert(kb(KeyCode::F(1), KeyModifiers::NONE), Action::Help);
    m.insert(kb(KeyCode::F(2), KeyModifiers::NONE), Action::SaveAs);
    m.insert(kb(KeyCode::F(3), KeyModifiers::NONE), Action::FindNext);
    m.insert(kb(KeyCode::F(3), KeyModifiers::SHIFT), Action::FindPrev);
    m.insert(
        kb(KeyCode::F(5), KeyModifiers::NONE),
        Action::ToggleDisplayMode,
    );
    // navigation
    m.insert(kb(KeyCode::Left, KeyModifiers::NONE), Action::MoveLeft);
    m.insert(kb(KeyCode::Right, KeyModifiers::NONE), Action::MoveRight);
    m.insert(kb(KeyCode::Up, KeyModifiers::NONE), Action::MoveUp);
    m.insert(kb(KeyCode::Down, KeyModifiers::NONE), Action::MoveDown);
    m.insert(kb(KeyCode::Home, KeyModifiers::NONE), Action::MoveLineStart);
    m.insert(kb(KeyCode::End, KeyModifiers::NONE), Action::MoveLineEnd);
    m.insert(kb(KeyCode::PageUp, KeyModifiers::NONE), Action::PageUp);
    m.insert(kb(KeyCode::PageDown, KeyModifiers::NONE), Action::PageDown);
    // Indent / outdent (mirrors most editors)
    m.insert(kb(KeyCode::Tab, KeyModifiers::NONE), Action::Indent);
    m.insert(kb(KeyCode::BackTab, KeyModifiers::NONE), Action::Outdent);
    m.insert(kb(KeyCode::BackTab, KeyModifiers::SHIFT), Action::Outdent);
    // Move selected lines (matches edit + many other editors)
    m.insert(kb(KeyCode::Up, KeyModifiers::ALT), Action::MoveLineUp);
    m.insert(kb(KeyCode::Down, KeyModifiers::ALT), Action::MoveLineDown);
    // selection with shift+arrows is handled by tui-textarea itself in
    // Default/Nano modes; vim normal/visual mode overrides anyway.
    m
}

/// Default (familiar GUI-style) bindings.
pub fn default_mode() -> Keymap {
    let mut m = universal();

    // File
    m.insert(kb(KeyCode::Char('s'), KeyModifiers::CONTROL), Action::Save);
    m.insert(
        kb(
            KeyCode::Char('s'),
            KeyModifiers::CONTROL | KeyModifiers::SHIFT,
        ),
        Action::SaveAs,
    );
    m.insert(kb(KeyCode::Char('o'), KeyModifiers::CONTROL), Action::Open);
    m.insert(kb(KeyCode::Char('n'), KeyModifiers::CONTROL), Action::New);
    m.insert(kb(KeyCode::Char('q'), KeyModifiers::CONTROL), Action::Quit);

    // View
    m.insert(
        kb(KeyCode::Char('p'), KeyModifiers::CONTROL),
        Action::DocPicker,
    );
    m.insert(
        kb(
            KeyCode::Char('p'),
            KeyModifiers::CONTROL | KeyModifiers::SHIFT,
        ),
        Action::ToggleDisplayMode,
    );
    // Word-wrap toggle (matches edit's Alt+Z)
    m.insert(
        kb(KeyCode::Char('z'), KeyModifiers::ALT),
        Action::ToggleWordWrap,
    );
    // Duplicate line (matches VS Code Shift+Alt+Down/Up — we use Ctrl+D)
    m.insert(
        kb(KeyCode::Char('d'), KeyModifiers::CONTROL),
        Action::DuplicateLine,
    );
    // Toggle Insert/Overtype (Insert key)
    m.insert(
        kb(KeyCode::Insert, KeyModifiers::NONE),
        Action::ToggleOvertype,
    );
    // Close active doc (matches edit's Ctrl+W)
    m.insert(kb(KeyCode::Char('w'), KeyModifiers::CONTROL), Action::Close);
    // Save All (matches VS Code's Ctrl+K S; here we use Ctrl+Alt+S)
    m.insert(
        kb(
            KeyCode::Char('s'),
            KeyModifiers::CONTROL | KeyModifiers::ALT,
        ),
        Action::SaveAll,
    );

    // Search/nav
    m.insert(kb(KeyCode::Char('f'), KeyModifiers::CONTROL), Action::Find);
    m.insert(
        kb(KeyCode::Char('r'), KeyModifiers::CONTROL),
        Action::Replace,
    );
    m.insert(kb(KeyCode::Char('g'), KeyModifiers::CONTROL), Action::Goto);

    // Markdown — both Ctrl+B and Alt+B for bold (per-mode consistency)
    m.insert(kb(KeyCode::Char('b'), KeyModifiers::CONTROL), Action::Bold);
    m.insert(kb(KeyCode::Char('b'), KeyModifiers::ALT), Action::Bold);
    m.insert(kb(KeyCode::Char('k'), KeyModifiers::CONTROL), Action::Link);
    m.insert(kb(KeyCode::Char('i'), KeyModifiers::ALT), Action::Italic);
    m.insert(
        kb(KeyCode::Char('c'), KeyModifiers::ALT),
        Action::InlineCode,
    );
    m.insert(
        kb(KeyCode::Char('s'), KeyModifiers::ALT),
        Action::Strikethrough,
    );
    m.insert(kb(KeyCode::Char('k'), KeyModifiers::ALT), Action::CodeBlock);
    m.insert(
        kb(KeyCode::Char('l'), KeyModifiers::ALT),
        Action::BulletList,
    );
    m.insert(
        kb(KeyCode::Char('o'), KeyModifiers::ALT),
        Action::OrderedList,
    );
    m.insert(
        kb(KeyCode::Char('q'), KeyModifiers::ALT),
        Action::Blockquote,
    );
    m.insert(
        kb(KeyCode::Char('h'), KeyModifiers::ALT),
        Action::HorizontalRule,
    );
    m.insert(kb(KeyCode::Char('1'), KeyModifiers::ALT), Action::Heading1);
    m.insert(kb(KeyCode::Char('2'), KeyModifiers::ALT), Action::Heading2);
    m.insert(kb(KeyCode::Char('3'), KeyModifiers::ALT), Action::Heading3);
    m.insert(kb(KeyCode::Char('4'), KeyModifiers::ALT), Action::Heading4);
    m.insert(kb(KeyCode::Char('5'), KeyModifiers::ALT), Action::Heading5);
    m.insert(kb(KeyCode::Char('6'), KeyModifiers::ALT), Action::Heading6);
    m.insert(
        kb(KeyCode::Char('0'), KeyModifiers::ALT),
        Action::ClearHeading,
    );

    // Esc cancels selection (in default mode)
    m.insert(
        kb(KeyCode::Esc, KeyModifiers::NONE),
        Action::CancelSelection,
    );

    m
}

/// Nano-style. Uses Ctrl- shortcuts heavily and Alt-letters for markdown,
/// so we don't collide with editing.
pub fn nano_mode() -> Keymap {
    let mut m = universal();
    // Nano standard
    m.insert(
        kb(KeyCode::Char('x'), KeyModifiers::CONTROL),
        Action::NanoExit,
    ); // ^X exit
    m.insert(
        kb(KeyCode::Char('o'), KeyModifiers::CONTROL),
        Action::NanoWriteOut,
    ); // ^O write
    m.insert(
        kb(KeyCode::Char('r'), KeyModifiers::CONTROL),
        Action::NanoReadFile,
    ); // ^R read
    m.insert(
        kb(KeyCode::Char('w'), KeyModifiers::CONTROL),
        Action::NanoWhereIs,
    ); // ^W where-is
    m.insert(
        kb(KeyCode::Char('k'), KeyModifiers::CONTROL),
        Action::NanoCutLine,
    ); // ^K cut line
    m.insert(
        kb(KeyCode::Char('u'), KeyModifiers::CONTROL),
        Action::NanoUncut,
    ); // ^U uncut
    m.insert(kb(KeyCode::Char('g'), KeyModifiers::CONTROL), Action::Help); // ^G help
    m.insert(kb(KeyCode::Char('_'), KeyModifiers::CONTROL), Action::Goto); // ^_ goto
    m.insert(
        kb(KeyCode::Char('a'), KeyModifiers::CONTROL),
        Action::MoveLineStart,
    ); // ^A
    m.insert(
        kb(KeyCode::Char('e'), KeyModifiers::CONTROL),
        Action::MoveLineEnd,
    ); // ^E
    m.insert(
        kb(KeyCode::Char('y'), KeyModifiers::CONTROL),
        Action::PageUp,
    ); // ^Y prev page
    m.insert(
        kb(KeyCode::Char('v'), KeyModifiers::CONTROL),
        Action::PageDown,
    ); // ^V next page
    m.insert(kb(KeyCode::Char('\\'), KeyModifiers::CONTROL), Action::Find); // ^\ replace (we map to find)
    m.insert(
        kb(KeyCode::Char('t'), KeyModifiers::CONTROL),
        Action::ToggleDisplayMode,
    ); // ^T extras
    // Markdown via Alt (M-)
    m.insert(kb(KeyCode::Char('b'), KeyModifiers::ALT), Action::Bold);
    m.insert(kb(KeyCode::Char('i'), KeyModifiers::ALT), Action::Italic);
    m.insert(
        kb(KeyCode::Char('c'), KeyModifiers::ALT),
        Action::InlineCode,
    );
    m.insert(
        kb(KeyCode::Char('s'), KeyModifiers::ALT),
        Action::Strikethrough,
    );
    m.insert(kb(KeyCode::Char('k'), KeyModifiers::ALT), Action::CodeBlock);
    m.insert(
        kb(KeyCode::Char('l'), KeyModifiers::ALT),
        Action::BulletList,
    );
    m.insert(
        kb(KeyCode::Char('o'), KeyModifiers::ALT),
        Action::OrderedList,
    );
    m.insert(
        kb(KeyCode::Char('q'), KeyModifiers::ALT),
        Action::Blockquote,
    );
    m.insert(
        kb(KeyCode::Char('h'), KeyModifiers::ALT),
        Action::HorizontalRule,
    );
    m.insert(kb(KeyCode::Char('1'), KeyModifiers::ALT), Action::Heading1);
    m.insert(kb(KeyCode::Char('2'), KeyModifiers::ALT), Action::Heading2);
    m.insert(kb(KeyCode::Char('3'), KeyModifiers::ALT), Action::Heading3);
    m.insert(kb(KeyCode::Char('4'), KeyModifiers::ALT), Action::Heading4);
    m.insert(kb(KeyCode::Char('5'), KeyModifiers::ALT), Action::Heading5);
    m.insert(kb(KeyCode::Char('6'), KeyModifiers::ALT), Action::Heading6);
    // Esc cancels (in case of selection / message)
    m.insert(
        kb(KeyCode::Esc, KeyModifiers::NONE),
        Action::CancelSelection,
    );
    m
}

/// Vim normal-mode bindings (single-key actions). Multi-key sequences like
/// `gg`, `dd`, `yy` are handled in `keys::handle_vim_normal`.
pub fn vim_normal() -> Keymap {
    let mut m = universal();
    // motion
    m.insert(kb(KeyCode::Char('h'), KeyModifiers::NONE), Action::MoveLeft);
    m.insert(kb(KeyCode::Char('j'), KeyModifiers::NONE), Action::MoveDown);
    m.insert(kb(KeyCode::Char('k'), KeyModifiers::NONE), Action::MoveUp);
    m.insert(
        kb(KeyCode::Char('l'), KeyModifiers::NONE),
        Action::MoveRight,
    );
    m.insert(
        kb(KeyCode::Char('w'), KeyModifiers::NONE),
        Action::MoveWordForward,
    );
    m.insert(
        kb(KeyCode::Char('b'), KeyModifiers::NONE),
        Action::MoveWordBack,
    );
    m.insert(
        kb(KeyCode::Char('0'), KeyModifiers::NONE),
        Action::MoveLineStart,
    );
    m.insert(
        kb(KeyCode::Char('$'), KeyModifiers::NONE),
        Action::MoveLineEnd,
    );
    m.insert(
        kb(KeyCode::Char('^'), KeyModifiers::NONE),
        Action::MoveLineStart,
    );
    m.insert(
        kb(KeyCode::Char('G'), KeyModifiers::SHIFT),
        Action::MoveDocEnd,
    );
    // mode switches
    m.insert(
        kb(KeyCode::Char('i'), KeyModifiers::NONE),
        Action::VimEnterInsert,
    );
    m.insert(
        kb(KeyCode::Char('a'), KeyModifiers::NONE),
        Action::VimEnterInsertAfter,
    );
    m.insert(
        kb(KeyCode::Char('I'), KeyModifiers::SHIFT),
        Action::VimEnterInsertLineStart,
    );
    m.insert(
        kb(KeyCode::Char('A'), KeyModifiers::SHIFT),
        Action::VimEnterInsertLineEnd,
    );
    m.insert(
        kb(KeyCode::Char('o'), KeyModifiers::NONE),
        Action::VimOpenLineBelow,
    );
    m.insert(
        kb(KeyCode::Char('O'), KeyModifiers::SHIFT),
        Action::VimOpenLineAbove,
    );
    m.insert(
        kb(KeyCode::Char('v'), KeyModifiers::NONE),
        Action::VimEnterVisual,
    );
    m.insert(
        kb(KeyCode::Char('V'), KeyModifiers::SHIFT),
        Action::VimEnterVisualLine,
    );
    // editing
    m.insert(
        kb(KeyCode::Char('x'), KeyModifiers::NONE),
        Action::DeleteCharForward,
    );
    m.insert(
        kb(KeyCode::Char('p'), KeyModifiers::NONE),
        Action::VimPasteAfter,
    );
    m.insert(kb(KeyCode::Char('u'), KeyModifiers::NONE), Action::Undo);
    m.insert(kb(KeyCode::Char('r'), KeyModifiers::CONTROL), Action::Redo);
    m.insert(
        kb(KeyCode::Char('r'), KeyModifiers::NONE),
        Action::VimReplaceChar,
    );
    // search
    m.insert(kb(KeyCode::Char('/'), KeyModifiers::NONE), Action::Find);
    m.insert(kb(KeyCode::Char('n'), KeyModifiers::NONE), Action::FindNext);
    m.insert(
        kb(KeyCode::Char('N'), KeyModifiers::SHIFT),
        Action::FindPrev,
    );
    // ex command
    m.insert(
        kb(KeyCode::Char(':'), KeyModifiers::NONE),
        Action::VimExCommand,
    );

    m.insert(
        kb(KeyCode::Esc, KeyModifiers::NONE),
        Action::CancelSelection,
    );
    m
}

/// Vim visual-mode bindings.
pub fn vim_visual() -> Keymap {
    let mut m = vim_normal();
    // In visual mode, motions extend selection — we reuse the same Move*
    // actions but they're applied while a selection is active, so the
    // selection grows with the cursor (tui-textarea).
    // Override: y/d operate on selection
    m.insert(kb(KeyCode::Char('y'), KeyModifiers::NONE), Action::Copy);
    m.insert(kb(KeyCode::Char('d'), KeyModifiers::NONE), Action::Cut);
    m.insert(kb(KeyCode::Char('x'), KeyModifiers::NONE), Action::Cut);
    m.insert(kb(KeyCode::Char('c'), KeyModifiers::NONE), Action::Cut); // simplistic
    // Esc returns to normal
    m.insert(kb(KeyCode::Esc, KeyModifiers::NONE), Action::VimEnterNormal);
    // Markdown formatting works on the selection in visual mode
    insert_md_alt(&mut m);
    m
}

/// Vim insert-mode bindings — almost transparent, but we still want the
/// markdown formatting shortcuts and Esc to return to normal.
pub fn vim_insert() -> Keymap {
    let mut m = universal();
    m.insert(kb(KeyCode::Esc, KeyModifiers::NONE), Action::VimEnterNormal);
    insert_md_alt(&mut m);
    // Standard editor amenities
    m.insert(kb(KeyCode::Char('s'), KeyModifiers::CONTROL), Action::Save);
    m.insert(
        kb(
            KeyCode::Char('s'),
            KeyModifiers::CONTROL | KeyModifiers::SHIFT,
        ),
        Action::SaveAs,
    );
    m.insert(
        kb(KeyCode::Char('p'), KeyModifiers::CONTROL),
        Action::ToggleDisplayMode,
    );
    m
}

fn insert_md_alt(m: &mut Keymap) {
    m.insert(kb(KeyCode::Char('b'), KeyModifiers::ALT), Action::Bold);
    m.insert(kb(KeyCode::Char('i'), KeyModifiers::ALT), Action::Italic);
    m.insert(
        kb(KeyCode::Char('c'), KeyModifiers::ALT),
        Action::InlineCode,
    );
    m.insert(
        kb(KeyCode::Char('s'), KeyModifiers::ALT),
        Action::Strikethrough,
    );
    m.insert(kb(KeyCode::Char('k'), KeyModifiers::ALT), Action::CodeBlock);
    m.insert(
        kb(KeyCode::Char('l'), KeyModifiers::ALT),
        Action::BulletList,
    );
    m.insert(
        kb(KeyCode::Char('o'), KeyModifiers::ALT),
        Action::OrderedList,
    );
    m.insert(
        kb(KeyCode::Char('q'), KeyModifiers::ALT),
        Action::Blockquote,
    );
    m.insert(
        kb(KeyCode::Char('h'), KeyModifiers::ALT),
        Action::HorizontalRule,
    );
    m.insert(kb(KeyCode::Char('1'), KeyModifiers::ALT), Action::Heading1);
    m.insert(kb(KeyCode::Char('2'), KeyModifiers::ALT), Action::Heading2);
    m.insert(kb(KeyCode::Char('3'), KeyModifiers::ALT), Action::Heading3);
    m.insert(kb(KeyCode::Char('4'), KeyModifiers::ALT), Action::Heading4);
    m.insert(kb(KeyCode::Char('5'), KeyModifiers::ALT), Action::Heading5);
    m.insert(kb(KeyCode::Char('6'), KeyModifiers::ALT), Action::Heading6);
    m.insert(
        kb(KeyCode::Char('0'), KeyModifiers::ALT),
        Action::ClearHeading,
    );
}

/// Resolve the active keymap given current modes and config.
pub fn active_for(keybind: KeybindMode, vim: crate::app::VimMode, config: &Config) -> Keymap {
    let mut m = match keybind {
        KeybindMode::Default => default_mode(),
        KeybindMode::Nano => nano_mode(),
        KeybindMode::Vim => match vim {
            crate::app::VimMode::Normal => vim_normal(),
            crate::app::VimMode::Insert => vim_insert(),
            crate::app::VimMode::Visual => vim_visual(),
        },
    };
    m.merge_overrides(&config.parsed_overrides());
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_has_save() {
        let m = default_mode();
        assert_eq!(
            m.lookup(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL)),
            Some(Action::Save)
        );
    }

    #[test]
    fn nano_has_exit() {
        let m = nano_mode();
        assert_eq!(
            m.lookup(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::CONTROL)),
            Some(Action::NanoExit)
        );
    }

    #[test]
    fn vim_normal_motion() {
        let m = vim_normal();
        assert_eq!(
            m.lookup(KeyEvent::new(KeyCode::Char('h'), KeyModifiers::NONE)),
            Some(Action::MoveLeft)
        );
        assert_eq!(
            m.lookup(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE)),
            Some(Action::MoveDown)
        );
        assert_eq!(
            m.lookup(KeyEvent::new(KeyCode::Char('i'), KeyModifiers::NONE)),
            Some(Action::VimEnterInsert)
        );
    }

    #[test]
    fn user_override_wins() {
        let toml_text = r#"
[bindings]
"ctrl+t" = "save"
"#;
        let cfg = Config::parse_str(toml_text).unwrap();
        let m = active_for(KeybindMode::Default, crate::app::VimMode::Insert, &cfg);
        assert_eq!(
            m.lookup(KeyEvent::new(KeyCode::Char('t'), KeyModifiers::CONTROL)),
            Some(Action::Save)
        );
    }
}
