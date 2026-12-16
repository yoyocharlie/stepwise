use crate::platform::{
    command_exists, detect_browser_tool, detect_clipboard_tool, detect_multiplexer,
};
use crate::store::Store;
use clap::Args;
use serde::Serialize;
use std::collections::HashSet;
use std::env;
use std::fs;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

pub const DEFAULT_REPO: &str = "yoyocharlie/stepwise";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Args)]
pub struct UpdateArgs {
    /// Only check if a newer version is available without installing
    #[arg(long)]
    pub check: bool,
    /// Install a specific release tag (e.g. v0.2.0)
    #[arg(long)]
    pub version: Option<String>,
    /// Build and install from GitHub source with cargo instead of downloading prebuilt binary
    #[arg(long)]
    pub from_source: bool,
    /// Only update the Claude Code / agent skill files (skip binary)
    #[arg(long)]
    pub skill_only: bool,
    /// Also install or refresh ./.claude/skills/stepwise in the current directory
    #[arg(long)]
    pub project: bool,
    /// Also install or refresh ~/.agents/skills/stepwise
    #[arg(long)]
    pub all_agents: bool,
    /// Reinstall even if already on the latest version
    #[arg(long)]
    pub force: bool,
    /// GitHub repository in owner/repo format
    #[arg(long, default_value = DEFAULT_REPO)]
    pub repo: String,
    /// Output result as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct UninstallArgs {
    /// Skip confirmation prompt
    #[arg(short = 'y', long)]
    pub yes: bool,
    /// Keep saved guides and config in ~/.local/state/stepwise
    #[arg(long)]
    pub keep_data: bool,
    /// Also remove ./.claude/skills/stepwise in the current directory
    #[arg(long)]
    pub project: bool,
    /// Preview paths that would be removed without deleting anything
    #[arg(long)]
    pub dry_run: bool,
    /// Output result as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct DoctorArgs {
    /// Output diagnostics as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Serialize)]
struct UpdateReport {
    current_version: String,
    latest_version: Option<String>,
    update_available: bool,
    updated_binary: bool,
    binary_path: Option<String>,
    install_method: Option<String>,
    updated_skills: Vec<String>,
}

#[derive(Debug, Serialize)]
struct UninstallReport {
    dry_run: bool,
    removed: Vec<String>,
    kept_data: bool,
}

#[derive(Debug, Serialize)]
struct DoctorReport {
    version: String,
    binary_path: String,
    in_path: bool,
    claude_skill_personal: bool,
    claude_skill_project: bool,
    agent_skill_global: bool,
    clipboard: String,
    browser_opener: String,
    multiplexer: Option<String>,
    state_dir: String,
    saved_guides: usize,
    tui_running: bool,
    theme: String,
}

pub fn exec_update(args: &UpdateArgs) -> Result<String, String> {
    if !command_exists("curl") {
        return Err("'curl' is required for `stepwise update`.".to_string());
    }

    let current = normalize_ver(CURRENT_VERSION);
    let target_tag = match &args.version {
        Some(v) => {
            if v.starts_with('v') {
                v.clone()
            } else {
                format!("v{v}")
            }
        }
        None => fetch_latest_tag(&args.repo)?,
    };
    let latest_clean = normalize_ver(&target_tag);
    let update_available = is_newer_version(&latest_clean, &current);

    if args.check {
        let report = UpdateReport {
            current_version: format!("v{current}"),
            latest_version: Some(format!("v{latest_clean}")),
            update_available,
            updated_binary: false,
            binary_path: current_exe_display(),
            install_method: None,
            updated_skills: Vec::new(),
        };
        if args.json {
            return Ok(serde_json::to_string_pretty(&report).unwrap());
        }
        if update_available {
            return Ok(format!(
                "↑ Update available: v{current} → v{latest_clean}\n  Run `stepwise update` to install."
            ));
        }
        return Ok(format!("✓ stepwise v{current} is up to date."));
    }

    let mut updated_binary = false;
    let mut install_method: Option<String> = None;
    let mut binary_path = current_exe_display();

    if !args.skill_only && (update_available || args.force || args.version.is_some()) {
        let dest = resolve_binary_install_path()?;
        let method = if args.from_source {
            install_binary_from_source(&args.repo, &dest)?;
            "cargo (from source)".to_string()
        } else if let Some(target_triple) = detect_release_target() {
            match install_binary_from_release(&args.repo, &target_tag, target_triple, &dest) {
                Ok(verified) => {
                    if verified {
                        format!("prebuilt ({target_triple}, sha256 verified)")
                    } else {
                        format!("prebuilt ({target_triple})")
                    }
                }
                Err(_) => {
                    install_binary_from_source(&args.repo, &dest)?;
                    "cargo (source fallback)".to_string()
                }
            }
        } else {
            install_binary_from_source(&args.repo, &dest)?;
            "cargo (source fallback)".to_string()
        };
        updated_binary = true;
        install_method = Some(method);
        binary_path = Some(dest.to_string_lossy().to_string());
    }

    let skill_ref = if args.version.is_some() {
        target_tag.as_str()
    } else {
        "main"
    };
    let updated_skills =
        sync_installed_skills(&args.repo, skill_ref, args.project, args.all_agents)?;

    let report = UpdateReport {
        current_version: format!("v{current}"),
        latest_version: Some(format!("v{latest_clean}")),
        update_available,
        updated_binary,
        binary_path: binary_path.clone(),
        install_method: install_method.clone(),
        updated_skills: updated_skills
            .iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect(),
    };

    if args.json {
        return Ok(serde_json::to_string_pretty(&report).unwrap());
    }

    let mut lines = Vec::new();
    if updated_binary {
        lines.push(format!(
            "✓ Updated stepwise: v{current} → v{latest_clean} ({})",
            install_method.as_deref().unwrap_or("installed")
        ));
        if let Some(p) = binary_path {
            lines.push(format!("  Binary → {p}"));
        }
    } else if args.skill_only {
        lines.push(format!(
            "✓ Refreshed stepwise skill files (binary v{current} unchanged)."
        ));
    } else {
        lines.push(format!(
            "✓ stepwise v{current} is already on the latest release (v{latest_clean})."
        ));
    }
    for s in &updated_skills {
        lines.push(format!("  Skill  → {}", s.display()));
    }
    Ok(lines.join("\n"))
}

pub fn exec_uninstall(store: &Store, args: &UninstallArgs) -> Result<String, String> {
    let home = env::var_os("HOME").map(PathBuf::from);
    let cur_exe = env::current_exe().ok();
    let targets = collect_uninstall_targets(
        store.root(),
        home.as_deref(),
        cur_exe.as_deref(),
        args.project,
        args.keep_data,
    );

    if targets.is_empty() {
        if args.json {
            let report = UninstallReport {
                dry_run: args.dry_run,
                removed: Vec::new(),
                kept_data: args.keep_data,
            };
            return Ok(serde_json::to_string_pretty(&report).unwrap());
        }
        return Ok("Nothing to remove — stepwise files were not found.".to_string());
    }

    if args.dry_run {
        let paths: Vec<String> = targets
            .iter()
            .map(|t| t.path.to_string_lossy().to_string())
            .collect();
        if args.json {
            let report = UninstallReport {
                dry_run: true,
                removed: paths,
                kept_data: args.keep_data,
            };
            return Ok(serde_json::to_string_pretty(&report).unwrap());
        }
        let mut out = String::from("Dry run — would remove:\n");
        for t in &targets {
            out.push_str(&format!("  • {} ({})\n", t.path.display(), t.label));
        }
        out.push_str("Run `stepwise uninstall --yes` to remove these files.");
        return Ok(out);
    }

    if !args.yes {
        if !io::stdin().is_terminal() {
            return Err(
                "Refusing to uninstall non-interactively without `--yes`. Preview with `stepwise uninstall --dry-run`."
                    .to_string(),
            );
        }
        eprintln!("This will remove:");
        for t in &targets {
            eprintln!("  • {} ({})", t.path.display(), t.label);
        }
        eprint!("Proceed with uninstall? [y/N] ");
        let _ = io::stderr().flush();
        let mut answer = String::new();
        io::stdin()
            .read_line(&mut answer)
            .map_err(|e| format!("Failed to read confirmation: {e}"))?;
        let trimmed = answer.trim().to_ascii_lowercase();
        if trimmed != "y" && trimmed != "yes" {
            return Ok("Cancelled — nothing was removed.".to_string());
        }
    }

    let mut removed = Vec::new();
    for t in &targets {
        if t.is_dir {
            if t.path.exists() {
                fs::remove_dir_all(&t.path)
                    .map_err(|e| format!("Failed to remove {}: {e}", t.path.display()))?;
                removed.push(t.path.to_string_lossy().to_string());
            }
        } else if t.path.exists() || t.path.is_symlink() {
            fs::remove_file(&t.path)
                .map_err(|e| format!("Failed to remove {}: {e}", t.path.display()))?;
            removed.push(t.path.to_string_lossy().to_string());
        }
    }

    if args.json {
        let report = UninstallReport {
            dry_run: false,
            removed,
            kept_data: args.keep_data,
        };
        return Ok(serde_json::to_string_pretty(&report).unwrap());
    }

    let mut out = String::new();
    for p in &removed {
        out.push_str(&format!("✓ Removed {p}\n"));
    }
    out.push_str("stepwise uninstalled cleanly.");
    Ok(out)
}

pub fn exec_doctor(store: &Store, args: &DoctorArgs) -> Result<String, String> {
    let home = env::var_os("HOME").map(PathBuf::from);
    let binary_path = current_exe_display().unwrap_or_else(|| "stepwise".to_string());
    let in_path = command_exists("stepwise");

    let claude_personal = home
        .as_ref()
        .is_some_and(|h| h.join(".claude/skills/stepwise/SKILL.md").is_file());
    let claude_project = Path::new(".claude/skills/stepwise/SKILL.md").is_file();
    let agent_global = home
        .as_ref()
        .is_some_and(|h| h.join(".agents/skills/stepwise/SKILL.md").is_file());

    let guides_count = store.list_guides().map(|v| v.len()).unwrap_or(0);
    let tui_running = store.is_tui_running();
    let cfg = store.load_config();
    let theme = crate::ui::theme::ThemeMode::resolve(None, cfg.theme.as_deref())
        .key()
        .to_string();

    let report = DoctorReport {
        version: format!("v{CURRENT_VERSION}"),
        binary_path,
        in_path,
        claude_skill_personal: claude_personal,
        claude_skill_project: claude_project,
        agent_skill_global: agent_global,
        clipboard: detect_clipboard_tool().to_string(),
        browser_opener: detect_browser_tool().to_string(),
        multiplexer: detect_multiplexer().map(ToString::to_string),
        state_dir: store.root().to_string_lossy().to_string(),
        saved_guides: guides_count,
        tui_running,
        theme,
    };

    if args.json {
        return Ok(serde_json::to_string_pretty(&report).unwrap());
    }

    let mark = |ok: bool| if ok { "✓" } else { "○" };
    let mux = report
        .multiplexer
        .as_deref()
        .unwrap_or("none (run `stepwise` in a 2nd terminal)");
    let skill_summary = if report.claude_skill_personal {
        "installed (~/.claude/skills/stepwise)".to_string()
    } else if report.claude_skill_project {
        "installed (./.claude/skills/stepwise)".to_string()
    } else {
        "missing — run `stepwise update --skill-only`".to_string()
    };

    let out = format!(
        "◆ stepwise doctor ({version})\n\
         \n\
         {m_bin} Binary       {bin}\n\
         {m_path} On PATH      {path_msg}\n\
         {m_skill} Claude Skill {skill_summary}\n\
         {m_agent} Agent Skill  {agent_msg}\n\
         ✓ Clipboard    {clip}\n\
         {m_browser} Browser      {browser}\n\
         ✓ Multiplexer  {mux}\n\
         ✓ Theme        {theme}\n\
         ✓ State Dir    {state} ({guides} guide(s), TUI {tui})",
        version = report.version,
        m_bin = "✓",
        bin = report.binary_path,
        m_path = mark(report.in_path),
        path_msg = if report.in_path {
            "yes"
        } else {
            "no (add ~/.local/bin to PATH)"
        },
        m_skill = mark(report.claude_skill_personal || report.claude_skill_project),
        m_agent = mark(report.agent_skill_global),
        agent_msg = if report.agent_skill_global {
            "installed (~/.agents/skills/stepwise)"
        } else {
            "not installed (optional: --all-agents)"
        },
        clip = report.clipboard,
        m_browser = mark(report.browser_opener != "unavailable"),
        browser = report.browser_opener,
        theme = report.theme,
        state = report.state_dir,
        guides = report.saved_guides,
        tui = if report.tui_running {
            "running"
        } else {
            "idle"
        }
    );
    Ok(out)
}

#[derive(Debug, Clone)]
struct RemovalTarget {
    path: PathBuf,
    label: &'static str,
    is_dir: bool,
}

fn collect_uninstall_targets(
    state_dir: &Path,
    home: Option<&Path>,
    current_exe: Option<&Path>,
    include_project: bool,
    keep_data: bool,
) -> Vec<RemovalTarget> {
    let mut targets = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();

    let mut add_target = |p: PathBuf, label: &'static str, is_dir: bool| {
        let present = if is_dir {
            p.is_dir()
        } else {
            p.exists() || p.is_symlink()
        };
        if present {
            let key = fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
            if seen.insert(key) {
                targets.push(RemovalTarget {
                    path: p,
                    label,
                    is_dir,
                });
            }
        }
    };

    if let Some(exe) = current_exe {
        if exe
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n == "stepwise")
        {
            add_target(exe.to_path_buf(), "binary", false);
        }
    }

    if let Some(h) = home {
        add_target(h.join(".local/bin/stepwise"), "binary", false);
        add_target(h.join(".cargo/bin/stepwise"), "cargo binary", false);
        add_target(h.join(".claude/skills/stepwise"), "Claude Code skill", true);
        add_target(h.join(".agents/skills/stepwise"), "Agent skill", true);
    }

    if include_project {
        add_target(
            PathBuf::from(".claude/skills/stepwise"),
            "project Claude skill",
            true,
        );
    }

    if !keep_data {
        add_target(state_dir.to_path_buf(), "state & saved guides", true);
    }

    targets
}

fn current_exe_display() -> Option<String> {
    env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().to_string())
}

fn resolve_binary_install_path() -> Result<PathBuf, String> {
    if let Ok(exe) = env::current_exe() {
        if exe
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n == "stepwise")
            && !exe.to_string_lossy().contains("/target/")
        {
            return Ok(exe);
        }
    }
    let home = env::var_os("HOME").ok_or_else(|| "HOME is not set".to_string())?;
    Ok(PathBuf::from(home).join(".local/bin/stepwise"))
}

fn detect_release_target() -> Option<&'static str> {
    match (env::consts::OS, env::consts::ARCH) {
        ("macos", "aarch64") => Some("darwin-arm64"),
        ("macos", "x86_64") => Some("darwin-x86_64"),
        ("linux", "x86_64") => Some("linux-x86_64"),
        ("linux", "aarch64") => Some("linux-arm64"),
        _ => None,
    }
}

fn fetch_latest_tag(repo: &str) -> Result<String, String> {
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let output = Command::new("curl")
        .args([
            "-fsSL",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            "User-Agent: stepwise-cli",
            &url,
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Failed to invoke curl: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "Failed to check latest release for {repo}: {}",
            stderr.trim()
        ));
    }

    let v: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("Invalid GitHub release JSON: {e}"))?;
    v.get("tag_name")
        .and_then(|t| t.as_str())
        .map(ToString::to_string)
        .ok_or_else(|| "GitHub release response missing tag_name".to_string())
}

fn install_binary_from_release(
    repo: &str,
    tag: &str,
    target: &str,
    dest: &Path,
) -> Result<bool, String> {
    let tmp = make_temp_dir("update")?;
    let asset = format!("stepwise-{target}.tar.gz");
    let archive_url = format!("https://github.com/{repo}/releases/download/{tag}/{asset}");
    let checksums_url = format!("https://github.com/{repo}/releases/download/{tag}/checksums.txt");
    let archive_path = tmp.join(&asset);
    let checksums_path = tmp.join("checksums.txt");

    let dl = Command::new("curl")
        .args(["-fsSL", &archive_url, "-o"])
        .arg(&archive_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .status()
        .map_err(|e| format!("curl failed: {e}"))?;
    if !dl.success() {
        let _ = fs::remove_dir_all(&tmp);
        return Err(format!("Prebuilt archive not available at {archive_url}"));
    }

    // Best-effort SHA-256 verification when checksums.txt & shasum/sha256sum are available
    let mut verified = false;
    let csum_ok = Command::new("curl")
        .args(["-fsSL", &checksums_url, "-o"])
        .arg(&checksums_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if csum_ok {
        if let Ok(text) = fs::read_to_string(&checksums_path) {
            if let Some(expected) = find_checksum_for_asset(&text, &asset) {
                if let Some(actual) = compute_sha256(&archive_path) {
                    if actual != expected {
                        let _ = fs::remove_dir_all(&tmp);
                        return Err(format!(
                            "SHA-256 mismatch for {asset}: expected {expected}, got {actual}"
                        ));
                    }
                    verified = true;
                }
            }
        }
    }

    let untar = Command::new("tar")
        .arg("-xzf")
        .arg(&archive_path)
        .arg("-C")
        .arg(&tmp)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .status()
        .map_err(|e| format!("tar failed: {e}"))?;
    if !untar.success() {
        let _ = fs::remove_dir_all(&tmp);
        return Err("Failed to extract release archive".to_string());
    }

    let extracted = tmp.join("stepwise");
    if !extracted.is_file() {
        let _ = fs::remove_dir_all(&tmp);
        return Err("Release archive did not contain 'stepwise' binary".to_string());
    }

    let res = atomic_install_executable(&extracted, dest);
    let _ = fs::remove_dir_all(&tmp);
    res?;
    Ok(verified)
}

fn install_binary_from_source(repo: &str, dest: &Path) -> Result<(), String> {
    if !command_exists("cargo") || !command_exists("git") {
        return Err(
            "Prebuilt binary unavailable and `cargo`/`git` are required to build from source."
                .to_string(),
        );
    }

    let tmp = make_temp_dir("src")?;
    let src = tmp.join("repo");
    let clone_url = format!("https://github.com/{repo}.git");
    let clone = Command::new("git")
        .args(["clone", "--depth", "1", &clone_url])
        .arg(&src)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .status()
        .map_err(|e| format!("git clone failed: {e}"))?;
    if !clone.success() {
        let _ = fs::remove_dir_all(&tmp);
        return Err(format!("Failed to clone {clone_url}"));
    }

    let build = Command::new("cargo")
        .args(["build", "--release", "--locked", "--manifest-path"])
        .arg(src.join("Cargo.toml"))
        .stdin(Stdio::null())
        .status()
        .map_err(|e| format!("cargo build failed: {e}"))?;
    if !build.success() {
        let _ = fs::remove_dir_all(&tmp);
        return Err("cargo build --release failed".to_string());
    }

    let built = src.join("target/release/stepwise");
    let res = atomic_install_executable(&built, dest);
    let _ = fs::remove_dir_all(&tmp);
    res
}

fn atomic_install_executable(src: &Path, dest: &Path) -> Result<(), String> {
    let parent = dest
        .parent()
        .ok_or_else(|| format!("Invalid destination path: {}", dest.display()))?;
    fs::create_dir_all(parent)
        .map_err(|e| format!("Failed to create {}: {e}", parent.display()))?;

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let staged = parent.join(format!(".stepwise.new.{}.{nanos}", std::process::id()));
    fs::copy(src, &staged)
        .map_err(|e| format!("Failed to stage binary to {}: {e}", staged.display()))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = fs::Permissions::from_mode(0o755);
        fs::set_permissions(&staged, perms)
            .map_err(|e| format!("Failed to set permissions on {}: {e}", staged.display()))?;
    }

    fs::rename(&staged, dest).map_err(|e| {
        let _ = fs::remove_file(&staged);
        format!("Failed to replace {}: {e}", dest.display())
    })
}

fn sync_installed_skills(
    repo: &str,
    git_ref: &str,
    include_project: bool,
    all_agents: bool,
) -> Result<Vec<PathBuf>, String> {
    let mut dests = Vec::new();
    if let Some(home) = env::var_os("HOME").map(PathBuf::from) {
        dests.push(home.join(".claude/skills/stepwise"));
        let agent_dir = home.join(".agents/skills/stepwise");
        if all_agents || agent_dir.exists() {
            dests.push(agent_dir);
        }
    }
    let proj_dir = PathBuf::from(".claude/skills/stepwise");
    if include_project || proj_dir.exists() {
        dests.push(proj_dir);
    }

    if dests.is_empty() {
        return Ok(Vec::new());
    }

    let base_raw = format!("https://raw.githubusercontent.com/{repo}/{git_ref}/skills/stepwise");
    let skill_md = fetch_text(&format!("{base_raw}/SKILL.md"))?;
    let schema_md = fetch_text(&format!("{base_raw}/references/schema.md"))?;

    for dir in &dests {
        fs::create_dir_all(dir.join("references"))
            .map_err(|e| format!("Failed to create {}: {e}", dir.display()))?;
        fs::write(dir.join("SKILL.md"), &skill_md)
            .map_err(|e| format!("Failed to write SKILL.md: {e}"))?;
        fs::write(dir.join("references/schema.md"), &schema_md)
            .map_err(|e| format!("Failed to write references/schema.md: {e}"))?;
    }

    Ok(dests)
}

fn fetch_text(url: &str) -> Result<String, String> {
    let out = Command::new("curl")
        .args(["-fsSL", url])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("curl failed for {url}: {e}"))?;
    if !out.status.success() {
        return Err(format!("Failed to download {url}"));
    }
    String::from_utf8(out.stdout).map_err(|e| format!("Invalid UTF-8 from {url}: {e}"))
}

fn compute_sha256(path: &Path) -> Option<String> {
    if command_exists("sha256sum") {
        let out = Command::new("sha256sum").arg(path).output().ok()?;
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout);
            return s.split_whitespace().next().map(|h| h.to_ascii_lowercase());
        }
    }
    if command_exists("shasum") {
        let out = Command::new("shasum")
            .args(["-a", "256"])
            .arg(path)
            .output()
            .ok()?;
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout);
            return s.split_whitespace().next().map(|h| h.to_ascii_lowercase());
        }
    }
    None
}

fn find_checksum_for_asset(checksums: &str, asset: &str) -> Option<String> {
    for line in checksums.lines() {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        if name == asset || name.ends_with(&format!("/{asset}")) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn make_temp_dir(label: &str) -> Result<PathBuf, String> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let p = env::temp_dir().join(format!("stepwise-{label}-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&p).map_err(|e| format!("Failed to create temp dir: {e}"))?;
    Ok(p)
}

pub fn normalize_ver(v: &str) -> String {
    v.trim().trim_start_matches('v').to_string()
}

pub fn parse_semver_tuple(v: &str) -> (u64, u64, u64) {
    let clean = normalize_ver(v);
    let main = clean.split('-').next().unwrap_or(&clean);
    let mut parts = main.split('.');
    let major = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let minor = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    (major, minor, patch)
}

pub fn is_newer_version(candidate: &str, current: &str) -> bool {
    parse_semver_tuple(candidate) > parse_semver_tuple(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_works() {
        assert!(is_newer_version("v0.2.0", "0.1.0"));
        assert!(is_newer_version("0.1.1", "0.1.0"));
        assert!(is_newer_version("1.0.0", "0.9.9"));
        assert!(!is_newer_version("0.2.0", "0.2.0"));
        assert!(!is_newer_version("0.1.9", "0.2.0"));
    }

    #[test]
    fn checksum_parser_matches_asset() {
        let sample = "\
aaaa1111  stepwise-darwin-arm64.tar.gz
bbbb2222  *stepwise-linux-x86_64.tar.gz
";
        assert_eq!(
            find_checksum_for_asset(sample, "stepwise-darwin-arm64.tar.gz").as_deref(),
            Some("aaaa1111")
        );
        assert_eq!(
            find_checksum_for_asset(sample, "stepwise-linux-x86_64.tar.gz").as_deref(),
            Some("bbbb2222")
        );
        assert_eq!(find_checksum_for_asset(sample, "missing.tar.gz"), None);
    }

    #[test]
    fn uninstall_collects_and_deduplicates_targets() {
        let tmp = make_temp_dir("uninstall-test").unwrap();
        let home = tmp.join("home");
        let bin = home.join(".local/bin/stepwise");
        let skill = home.join(".claude/skills/stepwise");
        let state = home.join(".local/state/stepwise");
        fs::create_dir_all(bin.parent().unwrap()).unwrap();
        fs::create_dir_all(&skill).unwrap();
        fs::create_dir_all(&state).unwrap();
        fs::write(&bin, b"bin").unwrap();

        // Pass `bin` as both current_exe and ~/.local/bin/stepwise; should deduplicate to 1
        let targets = collect_uninstall_targets(&state, Some(&home), Some(&bin), false, false);
        assert_eq!(targets.len(), 3);

        let kept = collect_uninstall_targets(&state, Some(&home), Some(&bin), false, true);
        assert_eq!(kept.len(), 2);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn doctor_returns_valid_json() {
        let tmp = make_temp_dir("doctor-test").unwrap();
        let store = Store::with_root(tmp.clone());
        let json = exec_doctor(&store, &DoctorArgs { json: true }).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(
            parsed["version"].as_str(),
            Some(&format!("v{CURRENT_VERSION}")[..])
        );
        let _ = fs::remove_dir_all(&tmp);
    }
}
