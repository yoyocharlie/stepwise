pub mod app;
pub mod channels;
pub mod chrome;
pub mod deck;
pub mod hw;
pub mod modals;
pub mod oled;
pub mod render;
pub mod runner;
#[cfg(test)]
pub mod snapshot_html;
pub mod text;
pub mod theme;

use crate::store::Store;
use app::App;
use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use std::io;
use std::time::Duration;
use theme::ThemeMode;

struct TerminalGuard {
    terminal: Terminal<CrosstermBackend<io::Stdout>>,
}

impl TerminalGuard {
    fn new() -> io::Result<Self> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        execute!(
            stdout,
            EnterAlternateScreen,
            EnableMouseCapture,
            EnableBracketedPaste
        )?;
        let backend = CrosstermBackend::new(stdout);
        let terminal = Terminal::new(backend)?;
        Ok(Self { terminal })
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(
            self.terminal.backend_mut(),
            DisableBracketedPaste,
            DisableMouseCapture,
            LeaveAlternateScreen
        );
        let _ = self.terminal.show_cursor();
    }
}

fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let mut stdout = io::stdout();
        let _ = execute!(
            stdout,
            DisableBracketedPaste,
            DisableMouseCapture,
            LeaveAlternateScreen
        );
        default_hook(info);
    }));
}

pub fn run_ui(
    store: Store,
    explicit_id: Option<&str>,
    theme_mode: Option<ThemeMode>,
) -> Result<(), String> {
    install_panic_hook();
    let _lock = store
        .acquire_tui_lock()
        .map_err(|e| format!("Failed to acquire TUI lock: {e}"))?;

    let mut guard =
        TerminalGuard::new().map_err(|e| format!("Failed to initialize terminal: {e}"))?;
    let mut app = App::new(store, explicit_id, theme_mode);

    while !app.should_quit {
        app.drain_runner_events();

        guard
            .terminal
            .draw(|frame| render::render(frame, &mut app))
            .map_err(|e| format!("Render error: {e}"))?;

        let poll_ms = if app.needs_fast_tick() { 80 } else { 160 };
        if event::poll(Duration::from_millis(poll_ms))
            .map_err(|e| format!("Event poll error: {e}"))?
        {
            let ev = event::read().map_err(|e| format!("Event read error: {e}"))?;
            app.handle_event(ev);
            while event::poll(Duration::ZERO).unwrap_or(false) {
                if let Ok(extra) = event::read() {
                    app.handle_event(extra);
                } else {
                    break;
                }
            }
        }

        app.drain_runner_events();
        app.on_tick();
        app.poll_external_changes();
    }

    Ok(())
}
