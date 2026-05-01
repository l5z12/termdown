# termdown

A terminal markdown editor with Typora-style inline preview, Vim/Nano/Default
keybindings, multi-document tabs, and full TOML-based theming. Inspired by
[microsoft/edit](https://github.com/microsoft/edit) — uses edit's signature
blue-on-black palette out of the box and matches its mouse and dialog
conventions.

```
┌ inline ─────────────────────────────────────────────┐
│ # `termdown`                                         │
│                                                      │
│ A **terminal** markdown editor with *inline* preview │
│ │ — like Typora, but for the terminal.              │
│                                                      │
│ • multi-document tabs                                │
│ • Vim / Nano / Default keymaps                       │
│ • full mouse support (click, drag, scroll, ddl-clk)  │
│ • theme presets + per-field overrides                │
└──────────────────────────────────────────────────────┘
```

---

## Features

### Editing
- **Three display modes** — `source` (raw markdown), `split` (editor + rendered
  preview side-by-side), `inline` (Typora-style — current line raw, others
  rendered).
- **Markdown formatting shortcuts** for bold / italic / strikethrough /
  inline code / fenced code / link / horizontal rule / heading levels 1–6 /
  bullet & ordered lists / blockquote.
- **Standard editing**: undo / redo, cut / copy / paste, selection, find,
  goto-line, search forward / backward.
- **Find & replace** (`Ctrl+R`) with case-sensitivity, whole-word, and regex
  options.
- **Indent / outdent** selected line blocks (`Tab` / `Shift+Tab`), respecting
  the buffer's indent mode (tabs vs spaces).
- **Move lines up / down** (`Alt+Up` / `Alt+Down`), duplicate line (`Ctrl+D`),
  toggle insert / overtype (`Insert` key).
- **Word-wrap toggle** (`Alt+Z`).

### Multi-document
- Open multiple files at once: `termdown a.md b.md c.md`.
- **Document switcher** modal (`Ctrl+P`) — list, navigate with arrows, click
  or Enter to switch.
- **Save All** (`Ctrl+Alt+S`), **Close active doc** (`Ctrl+W`).
- A pristine empty buffer is replaced when you open a real file (no clutter
  after `termdown` followed by `Ctrl+O`).
- `path:LINE` and `path:LINE:COL` syntax to jump on open.

### Mouse (all display modes)
- Single-click to position cursor; **shift-click** extends selection from
  the current cursor.
- **Double-click** selects word, **triple-click** selects line, **quad-click+**
  selects all.
- Click-and-drag to select; **drag past the editor edge** auto-scrolls at
  variable speed (1 / 3 / 9 lines per tick depending on distance).
- Scroll wheel scrolls the buffer (vertical and horizontal).
- All dialogs are clickable: **`[ Yes ]` / `[ No ]`** in confirms, **`[ OK ]`
  / `[ Cancel ]`** in prompts; clicking outside a dialog dismisses it.

### Keybinding modes
Switch with `--vim`, `--nano`, or the `keybind_mode` setting in TOML.

- **Default**: Ctrl-style shortcuts familiar from VS Code, Sublime, etc.
- **Vim**: Normal / Insert / Visual modes; `hjkl/wb/0$/gg/G`, `i/I/a/A/o/O`,
  `v/V`, `dd/yy/p`, `x/r<x>`, `u`/`Ctrl+R`, `/n/N`, full ex commands
  (`:w`, `:q`, `:wq`, `:q!`, `:e <path>`, `:NN`, `:/pat`).
- **Nano**: `^X exit`, `^O write-out`, `^R read-file`, `^W where-is`,
  `^K cut-line`, `^U paste`, `^G help`, `^_ goto`, `^A`/`^E` line-start/end,
  `^Y`/`^V` page-up/down, `^T` cycle display.

In every mode, **markdown formatting is reachable via Alt-letter** so it
doesn't collide with the active mode's main bindings.

### File handling
- Auto-detect line endings (LF / CRLF) on load; preserve on save.
- Auto-detect indent mode (tabs vs N-space) by sampling the first ~200
  indented lines.
- Strip UTF-8 BOM on load.
- Auto-create parent directories on save.
- Optional `insert_final_newline` (default on).
- **Stdin support** — `cat foo.md | termdown` opens stdin contents in an
  unnamed buffer.

### Theming
- **35 individually customizable colors** covering every UI element and
  markdown style.
- **8 built-in presets**: `edit` (default), `dark`, `light`, `solarized-dark`,
  `solarized-light`, `monokai`, `gruvbox-dark`, `nord`, plus a `classic`
  palette preserving termdown's pre-edit colors.
- Per-field overrides on top of any preset.

---

## Installation

### From source

Requires Rust 1.85+ (Rust 2024 edition).

```sh
git clone https://github.com/l5z12/termdown termdown
cd termdown
cargo build --release
```

Or `cargo install --path .` to install into `~/.cargo/bin`.

---

## Usage

```sh
termdown [OPTIONS] [FILE]...
```

Each `FILE` becomes a tab; the first one is the active doc on startup.
Use `path:LINE` or `path:LINE:COL` to jump on open. If stdin is piped and
no files are given, stdin is loaded into an unnamed buffer instead.

### CLI flags

```
  --vim                 use Vim-style keybindings
  --nano                use Nano-style keybindings
  --default-keys        use familiar GUI-style keybindings (default)
  --keys MODE           one of: default | vim | nano
  --inline              start in Typora-like inline preview
  --split               start in split (editor + preview)
  --source              start in source-only view
  --display MODE        one of: source | split | inline
  --config PATH         load config from PATH
  --print-config        print resolved config and exit
  -h, --help            show help
  -V, --version         show version
```

### Examples

```sh
termdown                         # empty buffer, default mode
termdown notes.md                # open notes.md
termdown notes.md:42             # open at line 42
termdown notes.md:42:8           # open at line 42, column 8
termdown a.md b.md c.md          # three tabs; Ctrl+P to switch
termdown --vim --inline diary.md # Typora preview + Vim keys
echo '# title' | termdown        # load from stdin
```

---

## Default keybindings

| Action                | Default              | Vim (Normal)   | Nano   |
| --------------------- | -------------------- | -------------- | ------ |
| Save                  | Ctrl+S               | `:w`           | ^O     |
| Save As               | Ctrl+Shift+S / F2    | `:w <path>`    | ^O     |
| Save All              | Ctrl+Alt+S           |                |        |
| Open                  | Ctrl+O               | `:e <path>`    | ^R     |
| New                   | Ctrl+N               |                |        |
| Close active doc      | Ctrl+W               |                |        |
| Switch document       | Ctrl+P               | `:bn`-style    |        |
| Quit                  | Ctrl+Q               | `:q` / `:q!`   | ^X     |
| Help                  | F1                   | F1             | ^G     |
| Find                  | Ctrl+F / F3          | `/`            | ^W     |
| Find & Replace        | Ctrl+R               |                | ^\\    |
| Goto line             | Ctrl+G               | `:NN`          | ^_     |
| Cycle display mode    | Ctrl+Shift+P / F5    |                | ^T     |
| Toggle word wrap      | Alt+Z                | Alt+Z          | Alt+Z  |
| Indent / Outdent      | Tab / Shift+Tab      |                |        |
| Move line up / down   | Alt+Up / Alt+Down    |                |        |
| Duplicate line        | Ctrl+D               |                |        |
| Toggle Insert/Overtype| Insert key           |                |        |

### Markdown formatting (all modes, via Alt-letter)

| Effect            | Key       |
| ----------------- | --------- |
| Bold              | Alt+B / Ctrl+B |
| Italic            | Alt+I     |
| Strikethrough     | Alt+S     |
| Inline code       | Alt+C     |
| Fenced code block | Alt+K     |
| Link              | Ctrl+K    |
| Heading 1–6       | Alt+1–6   |
| Clear heading     | Alt+0     |
| Bullet list       | Alt+L     |
| Ordered list      | Alt+O     |
| Blockquote        | Alt+Q     |
| Horizontal rule   | Alt+H     |

Press **F1** in the editor for a context-sensitive cheat sheet of the active
keybind mode.

---

## Configuration

termdown reads `~/.config/termdown/config.toml` (or
`%APPDATA%\termdown\config.toml` on Windows). Pass `--config PATH` to use a
different file. Run `termdown --print-config` to dump the fully-resolved
defaults — copy any of them into your file to override.

```toml
[editor]
keybind_mode = "vim"             # "default" | "vim" | "nano"
display_mode = "inline"          # "source" | "split" | "inline"
tab_width = 4
focus_mode = true                # Typora-style cursor-line raw rendering
soft_wrap = true                 # Alt+Z toggles at runtime
insert_final_newline = true
indent_with_spaces = true

[theme]
preset = "nord"                  # see "Theme presets" below
heading1 = "#ff5577"             # individual fields override the preset

[bindings]
"ctrl+t" = "toggle_display_mode" # any action name → any key combo
"ctrl+shift+s" = "save_all"
```

### Theme presets

Set `theme.preset = "..."` to use one of:

`edit` (default), `dark`, `light`, `solarized-dark`, `solarized-light`,
`monokai`, `gruvbox-dark`, `nord`, `classic`.

### Themable elements

Every color is individually overridable. Names accept standard color words
(`red`, `cyan`, `lightblue`, …), `#rrggbb` hex, or `default` / `reset` to
inherit the terminal's default.

```
Headings:    heading1, heading2, heading3, heading4, heading5, heading6
Inline:      code, link, quote, image, footnote, html, task_marker
Block:       list_marker, rule, blockquote_marker, code_fence_label
UI chrome:   status_fg, status_bg, title_fg, title_bg, marker_dim,
             line_numbers, hints_fg, border, selection_bg
Dialogs:     prompt_border, prompt_accent, confirm_border, help_border,
             help_title, help_key, help_active
```

### Customizing keybindings

Any `Action` can be bound to any key combo via the `[bindings]` table.
Common action names: `save`, `save_as`, `save_all`, `open`, `new`, `close`,
`quit`, `find`, `replace`, `goto`, `bold`, `italic`, `strikethrough`,
`inline_code`, `code_block`, `link`, `heading1`–`heading6`, `clear_heading`,
`bullet_list`, `ordered_list`, `blockquote`, `horizontal_rule`,
`toggle_display_mode`, `toggle_word_wrap`, `move_line_up`, `move_line_down`,
`duplicate_line`, `indent`, `outdent`, `doc_picker`, `find_next`,
`find_prev`, `undo`, `redo`, `cut`, `copy`, `paste`, `select_all`,
`page_up`, `page_down`, `move_left`, `move_right`, `move_up`, `move_down`,
`line_start`, `line_end`, `doc_start`, `doc_end`, `word_forward`,
`word_back`, `cancel_selection`.

Key strings accept modifier prefixes `ctrl+`, `alt+`, `shift+` (any order)
and named keys: `esc`, `enter`, `tab`, `backspace`, `space`, `left`,
`right`, `up`, `down`, `home`, `end`, `pageup`, `pagedown`, `delete`,
`insert`, `f1`–`f12`, plus any single character.

---

## Inspiration & comparison: microsoft/edit

termdown borrows several patterns from [microsoft/edit](https://github.com/microsoft/edit):

- **Color palette** — termdown's default theme uses edit's signature
  bright-on-blue palette (`#204dbe` background, `#ffffff` text, the bright
  ANSI-16 variants for accent colors).
- **Multi-click selection** — double-click word, triple-click line,
  quadruple-click select-all, with a 400 ms timeout and 2-cell drift
  tolerance matching edit's "slow click" behaviour.
- **Drag-past-edge auto-scroll** — variable-speed table (1 / 3 / 9 rows per
  tick) with a 25 ms heartbeat while dragging out-of-bounds.
- **Clickable dialogs** — every modal has clickable `[ Yes ]` / `[ No ]`
  / `[ OK ]` / `[ Cancel ]` buttons, and clicking outside dismisses.
- **Multi-document workflow** — pristine-untitled replacement on first
  open, document switcher modal, save-all, close-active, all matching
  edit's behaviour.

Where termdown differs:

- termdown is a **markdown-specialist** — split / inline preview,
  pulldown-cmark rendering, markdown formatting shortcuts.
- Three keybinding modes (Default, Vim, Nano) instead of just one.
- TOML configuration instead of JSON.
- No menubar (yet) — every command is reachable via keybinding or `F1`
  cheat sheet.

---

## Building from source

```sh
cargo build              # debug build
cargo build --release    # optimized build
cargo test               # run all unit + integration tests
cargo test -- --nocapture  # see test output
```

Targets: anything Rust 1.85+ supports (Linux, macOS, Windows).

---

## License

termdown is licensed under the **GNU General Public License v3.0 or later**.
See [`LICENSE`](LICENSE).

Third-party dependencies and their licenses are listed in
[`THIRD_PARTY_LICENSES`](THIRD_PARTY_LICENSES).
