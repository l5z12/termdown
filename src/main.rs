use std::io::{self, IsTerminal, Read, Stdout};
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::{Parser, ValueEnum};
use crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

use termdown::app::App;
use termdown::config::{Config, DisplayMode, KeybindMode};
use termdown::{keys, ui};

type Tui = Terminal<CrosstermBackend<Stdout>>;

#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
enum CliKeys {
    Default,
    Vim,
    Nano,
}

impl From<CliKeys> for KeybindMode {
    fn from(v: CliKeys) -> Self {
        match v {
            CliKeys::Default => KeybindMode::Default,
            CliKeys::Vim => KeybindMode::Vim,
            CliKeys::Nano => KeybindMode::Nano,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
enum CliDisplay {
    Source,
    Split,
    Inline,
}

impl From<CliDisplay> for DisplayMode {
    fn from(v: CliDisplay) -> Self {
        match v {
            CliDisplay::Source => DisplayMode::Source,
            CliDisplay::Split => DisplayMode::Split,
            CliDisplay::Inline => DisplayMode::Inline,
        }
    }
}

/// terminal markdown editor — Typora-style inline preview, Vim/Nano/Default
/// keybinds, fully customizable via TOML config.
#[derive(Parser, Debug)]
#[command(
    name = "termdown",
    version,
    about = "terminal markdown editor with inline preview and customizable keybindings",
    long_about = None,
)]
struct Cli {
    /// File(s) to open. Each one becomes a tab; the first is the active doc.
    /// Use `path:LINE` or `path:LINE:COL` to jump there on open
    /// (e.g. `termdown notes.md:42:8`). When stdin is piped, it is loaded
    /// into a new untitled buffer instead.
    #[arg(value_name = "FILE")]
    files: Vec<String>,

    /// Keybinding mode.
    #[arg(long, value_enum, value_name = "MODE")]
    keys: Option<CliKeys>,

    /// Shortcut for `--keys vim`.
    #[arg(long, conflicts_with_all = ["keys", "nano", "default_keys"])]
    vim: bool,

    /// Shortcut for `--keys nano`.
    #[arg(long, conflicts_with_all = ["keys", "vim", "default_keys"])]
    nano: bool,

    /// Shortcut for `--keys default`.
    #[arg(long = "default-keys", conflicts_with_all = ["keys", "vim", "nano"])]
    default_keys: bool,

    /// Display mode.
    #[arg(long, value_enum, value_name = "MODE")]
    display: Option<CliDisplay>,

    /// Shortcut for `--display inline` (Typora-style).
    #[arg(long, conflicts_with_all = ["display", "split", "source"])]
    inline: bool,

    /// Shortcut for `--display split`.
    #[arg(long, conflicts_with_all = ["display", "inline", "source"])]
    split: bool,

    /// Shortcut for `--display source`.
    #[arg(long, conflicts_with_all = ["display", "inline", "split"])]
    source: bool,

    /// Path to a TOML config (defaults to $XDG_CONFIG_HOME/termdown/config.toml).
    #[arg(long, value_name = "PATH")]
    config: Option<PathBuf>,

    /// Print the resolved config and exit (useful for debugging).
    #[arg(long)]
    print_config: bool,
}

impl Cli {
    fn keys_mode(&self) -> Option<KeybindMode> {
        if self.vim {
            Some(KeybindMode::Vim)
        } else if self.nano {
            Some(KeybindMode::Nano)
        } else if self.default_keys {
            Some(KeybindMode::Default)
        } else {
            self.keys.map(Into::into)
        }
    }

    fn display_mode(&self) -> Option<DisplayMode> {
        if self.inline {
            Some(DisplayMode::Inline)
        } else if self.split {
            Some(DisplayMode::Split)
        } else if self.source {
            Some(DisplayMode::Source)
        } else {
            self.display.map(Into::into)
        }
    }
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    // Load config (file + CLI overrides)
    let (mut config, _config_path) = Config::load_or_default(cli.config.clone())?;
    if let Some(k) = cli.keys_mode() {
        config.editor.keybind_mode = k;
    }
    if let Some(d) = cli.display_mode() {
        config.editor.display_mode = d;
    }

    if cli.print_config {
        println!("{}", toml::to_string_pretty(&config)?);
        return Ok(());
    }

    // Capture stdin BEFORE entering the alternate screen, so we can pipe
    // content in like `cat foo.md | termdown`. We only consume stdin if it
    // looks redirected (not a TTY) AND the user did not pass any file paths.
    let stdin_content: Option<String> = if !io::stdin().is_terminal() && cli.files.is_empty() {
        let mut buf = String::new();
        io::stdin().read_to_string(&mut buf).ok();
        if buf.is_empty() { None } else { Some(buf) }
    } else {
        None
    };

    // Parse file specs (file[:line[:col]]).
    let mut targets: Vec<FileTarget> = Vec::new();
    for raw in &cli.files {
        targets.push(parse_file_target(raw));
    }

    let mut terminal = setup_terminal().context("failed to set up terminal")?;
    let result = run(&mut terminal, targets, stdin_content, config);
    restore_terminal(&mut terminal).context("failed to restore terminal")?;
    result
}

#[derive(Debug, Clone)]
struct FileTarget {
    path: PathBuf,
    line: Option<usize>,
    col: Option<usize>,
}

/// Parse `path`, `path:line`, or `path:line:col`. On Windows, a leading drive
/// like `C:\foo` must not be consumed as line — we skip the first colon if it
/// looks like a drive letter.
fn parse_file_target(raw: &str) -> FileTarget {
    // Windows drive prefix: keep "C:" attached to the path.
    let scan_from =
        if raw.len() >= 2 && raw.as_bytes()[1] == b':' && raw.as_bytes()[0].is_ascii_alphabetic() {
            2
        } else {
            0
        };
    let tail = &raw[scan_from..];
    let parts: Vec<&str> = tail.splitn(3, ':').collect();
    let (path, line, col) = if parts.len() >= 2 {
        let line = parts[1].parse::<usize>().ok();
        let col = parts.get(2).and_then(|s| s.parse::<usize>().ok());
        if line.is_some() {
            let path_str = format!("{}{}", &raw[..scan_from], parts[0]);
            (PathBuf::from(path_str), line, col)
        } else {
            (PathBuf::from(raw), None, None)
        }
    } else {
        (PathBuf::from(raw), None, None)
    };
    FileTarget { path, line, col }
}

fn setup_terminal() -> Result<Tui> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let terminal = Terminal::new(backend)?;
    Ok(terminal)
}

fn restore_terminal(terminal: &mut Tui) -> Result<()> {
    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;
    Ok(())
}

fn run(
    terminal: &mut Tui,
    targets: Vec<FileTarget>,
    stdin_content: Option<String>,
    config: Config,
) -> Result<()> {
    let mut app = App::with_config(config);

    if let Some(content) = stdin_content {
        app.load_content(&content);
        app.set_status("Loaded from stdin (no path; use Save As to write)");
    } else if !targets.is_empty() {
        // First target is the active doc; remaining are opened as additional tabs.
        let first = &targets[0];
        if first.path.exists() {
            app.load_file(&first.path)?;
        } else {
            app.set_path(first.path.clone());
            app.set_status("New file (will be created on save)");
        }
        if let Some(line) = first.line {
            let max = app.editor.lines().len().saturating_sub(1);
            let row = (line.saturating_sub(1)).min(max) as u16;
            let col = first.col.map(|c| c.saturating_sub(1)).unwrap_or(0) as u16;
            app.editor
                .move_cursor(tui_textarea::CursorMove::Jump(row, col));
        }
        for tgt in targets.iter().skip(1) {
            app.open_in_new_doc(&tgt.path)?;
            if let Some(line) = tgt.line {
                let max = app.editor.lines().len().saturating_sub(1);
                let row = (line.saturating_sub(1)).min(max) as u16;
                let col = tgt.col.map(|c| c.saturating_sub(1)).unwrap_or(0) as u16;
                app.editor
                    .move_cursor(tui_textarea::CursorMove::Jump(row, col));
            }
        }
        // After opening additional tabs, switch back to the first doc.
        if targets.len() > 1 {
            app.switch_doc(0);
        }
    }

    while !app.should_quit {
        terminal.draw(|f| ui::draw(f, &mut app))?;

        // Use a tight poll cadence while drag-past-edge auto-scrolling so
        // the view scrolls smoothly even though no new mouse events arrive
        // (the OS only fires move/drag events when the cursor actually
        // moves). 25ms ≈ 40 ticks/s, matching microsoft/edit's behavior.
        let timeout = if app.drag_auto_scroll != 0 && app.mouse_dragging {
            Duration::from_millis(25)
        } else {
            Duration::from_millis(200)
        };

        if event::poll(timeout)? {
            match event::read()? {
                Event::Key(key)
                    if key.kind == KeyEventKind::Press || key.kind == KeyEventKind::Repeat =>
                {
                    keys::handle_key(&mut app, key);
                }
                Event::Mouse(m) => {
                    keys::handle_mouse(&mut app, m);
                }
                Event::Resize(_, _) => {}
                _ => {}
            }
        } else if app.drag_auto_scroll != 0 && app.mouse_dragging {
            keys::tick_auto_scroll(&mut app);
        }
    }
    Ok(())
}
