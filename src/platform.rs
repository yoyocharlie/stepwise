use crate::store::Store;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use clap::ValueEnum;
use std::env;
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::process::{Command, Stdio};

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
