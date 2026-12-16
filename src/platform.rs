use crate::model::{utc_now_iso, CommandResult};
use crate::store::Store;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use clap::ValueEnum;
use std::env;
use std::fs::OpenOptions;
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, ValueEnum)]
pub enum PaneMode {
    #[default]
    Right,
    Bottom,
    Popup,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchResult {
    ReloadedExisting,
    Launched(&'static str),
    ManualFallback,
}

impl LaunchResult {
    pub fn as_str(&self) -> &'static str {
        match self {
            LaunchResult::ReloadedExisting => "reloaded_existing",
            LaunchResult::Launched(mux) => mux,
            LaunchResult::ManualFallback => "manual",
        }
    }
}

pub fn copy_to_clipboard(text: &str) -> Result<&'static str, String> {
    let osc_ok = write_osc52(text).is_ok();
    let native = copy_native(text);

    match (native, osc_ok) {
        (Some(tool), _) => Ok(tool),
        (None, true) => Ok("osc52"),
        (None, false) => {
            Err("No clipboard tool available (install pbcopy, wl-copy, xclip, or xsel)".to_string())
        }
    }
}

fn write_osc52(text: &str) -> io::Result<()> {
    let b64 = BASE64.encode(text.as_bytes());
    let seq = if env::var_os("TMUX").is_some_and(|v| !v.is_empty()) {
        format!("\x1bPtmux;\x1b\x1b]52;c;{b64}\x07\x1b\\")
    } else {
        format!("\x1b]52;c;{b64}\x07")
    };

    if let Ok(mut tty) = OpenOptions::new().write(true).open("/dev/tty") {
        tty.write_all(seq.as_bytes())?;
        tty.flush()?;
        return Ok(());
    }

    let mut stdout = io::stdout();
    stdout.write_all(seq.as_bytes())?;
    stdout.flush()
}

fn copy_native(text: &str) -> Option<&'static str> {
    if cfg!(target_os = "macos") && pipe_to_cmd("pbcopy", &[], text) {
        return Some("pbcopy");
    }
    if env::var_os("WSL_DISTRO_NAME").is_some() && pipe_to_cmd("clip.exe", &[], text) {
        return Some("clip.exe");
    }
    if env::var_os("WAYLAND_DISPLAY").is_some() && pipe_to_cmd("wl-copy", &[], text) {
        return Some("wl-copy");
    }
    if env::var_os("DISPLAY").is_some() {
        if pipe_to_cmd("xclip", &["-selection", "clipboard"], text) {
            return Some("xclip");
        }
        if pipe_to_cmd("xsel", &["--clipboard", "--input"], text) {
            return Some("xsel");
        }
    }
    None
}

fn pipe_to_cmd(cmd: &str, args: &[&str], text: &str) -> bool {
    let Ok(mut child) = Command::new(cmd)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };

    if let Some(mut stdin) = child.stdin.take() {
        if stdin.write_all(text.as_bytes()).is_err() {
            let _ = child.wait();
            return false;
        }
    }

    child.wait().is_ok_and(|s| s.success())
}

pub fn open_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://")
        || trimmed.starts_with("http://")
        || trimmed.starts_with("mailto:"))
    {
        return Err(format!("Unsupported URL scheme: {trimmed}"));
    }

    if cfg!(target_os = "macos") {
        return spawn_detached("open", &[trimmed]);
    }

    if env::var_os("WSL_DISTRO_NAME").is_some() {
        if spawn_detached("wslview", &[trimmed]).is_ok() {
            return Ok(());
        }
        return spawn_detached("cmd.exe", &["/c", "start", "", trimmed]);
    }

    spawn_detached("xdg-open", &[trimmed])
}

fn spawn_detached(cmd: &str, args: &[&str]) -> Result<(), String> {
    Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Failed to launch {cmd}: {e}"))
}

pub fn launch_tui(
    store: &Store,
    guide_id: Option<&str>,
    pane: PaneMode,
    no_focus: bool,
) -> Result<LaunchResult, String> {
    if store.is_tui_running() {
        return Ok(LaunchResult::ReloadedExisting);
    }

    let exe = env::current_exe()
        .ok()
        .and_then(|p| p.into_os_string().into_string().ok())
        .unwrap_or_else(|| "stepwise".to_string());

    let mut ui_args = vec!["ui".to_string()];
    if let Some(id) = guide_id {
        ui_args.push("--id".to_string());
        ui_args.push(id.to_string());
    }

    let state_dir = store.root().to_string_lossy().to_string();

    if env::var_os("TMUX").is_some_and(|v| !v.is_empty()) {
        let shell_cmd = build_shell_cmd(&state_dir, &exe, &ui_args);
        let mut args: Vec<&str> = match pane {
            PaneMode::Right => vec!["split-window", "-h", "-l", "44%"],
            PaneMode::Bottom => vec!["split-window", "-v", "-l", "42%"],
            PaneMode::Popup => vec!["display-popup", "-E", "-w", "86%", "-h", "86%"],
        };
        if no_focus && pane != PaneMode::Popup {
            args.push("-d");
        }
        args.push(&shell_cmd);
        let status = Command::new("tmux")
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| format!("Failed to run tmux: {e}"))?;
        if status.success() {
            return Ok(LaunchResult::Launched("tmux"));
        }
    }

    if env::var_os("ZELLIJ").is_some_and(|v| !v.is_empty()) {
        let mut args = vec!["run", "--direction", "right", "--", &exe];
        let refs: Vec<&str> = ui_args.iter().map(String::as_str).collect();
        args.extend(refs);
        if Command::new("zellij")
            .env("STEPWISE_DIR", &state_dir)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
        {
            return Ok(LaunchResult::Launched("zellij"));
        }
    }

    if env::var_os("WEZTERM_PANE").is_some_and(|v| !v.is_empty()) {
        let mut args = vec![
            "cli",
            "split-pane",
            "--right",
            "--percent",
            "45",
            "--",
            &exe,
        ];
        let refs: Vec<&str> = ui_args.iter().map(String::as_str).collect();
        args.extend(refs);
        if Command::new("wezterm")
            .env("STEPWISE_DIR", &state_dir)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
        {
            return Ok(LaunchResult::Launched("wezterm"));
        }
    }

    if env::var_os("KITTY_WINDOW_ID").is_some_and(|v| !v.is_empty()) {
        let mut args = vec!["@", "launch", "--location=vsplit", &exe];
        let refs: Vec<&str> = ui_args.iter().map(String::as_str).collect();
        args.extend(refs);
        if Command::new("kitten")
            .env("STEPWISE_DIR", &state_dir)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
        {
            return Ok(LaunchResult::Launched("kitty"));
        }
    }

    Ok(LaunchResult::ManualFallback)
}

fn build_shell_cmd(state_dir: &str, exe: &str, args: &[String]) -> String {
    let mut parts = vec![
        format!("STEPWISE_DIR={}", shell_quote(state_dir)),
        shell_quote(exe),
    ];
    for arg in args {
        parts.push(shell_quote(arg));
    }
    parts.join(" ")
}

fn shell_quote(s: &str) -> String {
    let escaped = s.replace('\'', "'\\''");
    format!("'{escaped}'")
}

#[allow(dead_code)]
pub fn run_shell_command(cmd: &str, cwd: Option<&str>, timeout_secs: u64) -> CommandResult {
    run_shell_command_cancellable(cmd, cwd, timeout_secs, None).0
}

pub fn run_shell_command_cancellable(
    cmd: &str,
    cwd: Option<&str>,
    timeout_secs: u64,
    cancel: Option<&AtomicBool>,
) -> (CommandResult, bool) {
    let started = Instant::now();
    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
        return (
            CommandResult {
                command: cmd.to_string(),
                exit_code: 130,
                stdout: String::new(),
                stderr: "Aborted by user".to_string(),
                duration_ms: 0,
                ran_at: utc_now_iso(),
            },
            true,
        );
    }

    let mut command = Command::new("sh");
    command
        .args(["-c", cmd])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    if let Some(dir) = cwd {
        let p = Path::new(dir);
        if p.is_dir() {
            command.current_dir(p);
        }
    }

    let Ok(mut child) = command.spawn() else {
        return (
            CommandResult {
                command: cmd.to_string(),
                exit_code: 127,
                stdout: String::new(),
                stderr: "Failed to spawn sh".to_string(),
                duration_ms: started.elapsed().as_millis() as u64,
                ran_at: utc_now_iso(),
            },
            false,
        );
    };

    let stdout_rx = child.stdout.take().map(|mut pipe| {
        let (tx, rx) = mpsc::sync_channel::<String>(1);
        std::thread::spawn(move || {
            let _ = tx.send(read_bounded(&mut pipe, 8192));
        });
        rx
    });
    let stderr_rx = child.stderr.take().map(|mut pipe| {
        let (tx, rx) = mpsc::sync_channel::<String>(1);
        std::thread::spawn(move || {
            let _ = tx.send(read_bounded(&mut pipe, 8192));
        });
        rx
    });

    let deadline = Instant::now() + Duration::from_secs(timeout_secs.max(1));
    let mut timed_out = false;
    let mut cancelled = false;
    let exit_code = loop {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            cancelled = true;
            let _ = child.kill();
            let _ = child.wait();
            break 130;
        }
        match child.try_wait() {
            Ok(Some(status)) => break status.code().unwrap_or(1),
            Ok(None) => {
                if Instant::now() >= deadline {
                    timed_out = true;
                    let _ = child.kill();
                    let _ = child.wait();
                    break 124;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => break 1,
        }
    };

    let read_pipe = |rx_opt: Option<mpsc::Receiver<String>>| -> String {
        let Some(rx) = rx_opt else {
            return String::new();
        };
        if timed_out || cancelled {
            rx.recv_timeout(Duration::from_millis(120))
                .unwrap_or_default()
        } else {
            rx.recv().unwrap_or_default()
        }
    };

    let stdout = read_pipe(stdout_rx);
    let mut stderr = read_pipe(stderr_rx);

    if cancelled {
        stderr = "Aborted by user".to_string();
    } else if timed_out {
        if !stderr.is_empty() {
            stderr.push('\n');
        }
        stderr.push_str(&format!("Command timed out after {timeout_secs}s"));
    }

    (
        CommandResult {
            command: cmd.to_string(),
            exit_code,
            stdout: stdout.trim_end().to_string(),
            stderr: stderr.trim_end().to_string(),
            duration_ms: started.elapsed().as_millis() as u64,
            ran_at: utc_now_iso(),
        },
        cancelled,
    )
}

fn read_bounded<R: Read>(reader: &mut R, limit: usize) -> String {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    let mut truncated = false;
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if buf.len() < limit {
                    let take = (limit - buf.len()).min(n);
                    buf.extend_from_slice(&chunk[..take]);
                    if take < n {
                        truncated = true;
                    }
                } else {
                    truncated = true;
                }
            }
            Err(_) => break,
        }
    }
    let mut text = String::from_utf8_lossy(&buf).to_string();
    if truncated {
        text.push_str("\n… [truncated]");
    }
    text
}

pub fn command_exists(name: &str) -> bool {
    let Some(path_var) = env::var_os("PATH") else {
        return false;
    };
    for dir in env::split_paths(&path_var) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return true;
        }
    }
    false
}

pub fn detect_clipboard_tool() -> &'static str {
    if cfg!(target_os = "macos") && command_exists("pbcopy") {
        return "pbcopy + OSC 52";
    }
    if env::var_os("WSL_DISTRO_NAME").is_some() && command_exists("clip.exe") {
        return "clip.exe + OSC 52";
    }
    if env::var_os("WAYLAND_DISPLAY").is_some() && command_exists("wl-copy") {
        return "wl-copy + OSC 52";
    }
    if env::var_os("DISPLAY").is_some() {
        if command_exists("xclip") {
            return "xclip + OSC 52";
        }
        if command_exists("xsel") {
            return "xsel + OSC 52";
        }
    }
    "OSC 52 (terminal)"
}

pub fn detect_browser_tool() -> &'static str {
    if cfg!(target_os = "macos") {
        return "open";
    }
    if env::var_os("WSL_DISTRO_NAME").is_some() {
        if command_exists("wslview") {
            return "wslview";
        }
        return "cmd.exe";
    }
    if command_exists("xdg-open") {
        return "xdg-open";
    }
    "unavailable"
}

pub fn detect_multiplexer() -> Option<&'static str> {
    if env::var_os("TMUX").is_some_and(|v| !v.is_empty()) {
        return Some("tmux");
    }
    if env::var_os("ZELLIJ").is_some_and(|v| !v.is_empty()) {
        return Some("zellij");
    }
    if env::var_os("WEZTERM_PANE").is_some_and(|v| !v.is_empty()) {
        return Some("wezterm");
    }
    if env::var_os("KITTY_WINDOW_ID").is_some_and(|v| !v.is_empty()) {
        return Some("kitty");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_shell_command_wrapper_returns_output() {
        let res = run_shell_command("echo ok-wrapper", None, 5);
        assert_eq!(res.exit_code, 0);
        assert_eq!(res.stdout, "ok-wrapper");
    }
}
