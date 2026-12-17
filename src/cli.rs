use crate::demo::demo_guide;
use crate::manage::{
    exec_doctor, exec_uninstall, exec_update, DoctorArgs, UninstallArgs, UpdateArgs,
};
use crate::model::{Guide, OledRole, Step, StepPatch, StepStatus};
use crate::platform::{launch_tui, LaunchResult, PaneMode};
use crate::store::Store;
use crate::ui;
use crate::ui::theme::ThemeMode;
use clap::{Args, Parser, Subcommand, ValueEnum};
use serde::Serialize;
use std::fs;
use std::io::{self, Read};
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Debug, Parser)]
#[command(
    name = "stepwise",
    version,
    about = "Zero-guesswork step-by-step instructions in a vim- and mouse-friendly Rust TUI"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Launch the interactive TUI (default when no subcommand is given)
    Ui(UiArgs),
    /// Load a guide from a JSON file or stdin and set it active
    Load(LoadArgs),
    /// Open or focus the interactive TUI in a multiplexer pane if available
    Open(OpenArgs),
    /// Print current guide status, inputs, and user notes
    Status(StatusArgs),
    /// Wait for user handoff (S), completion, blocker, or optional change
    Wait(WaitArgs),
    /// Mark a step (1-based number or step id) as done
    StepDone(StepDoneArgs),
    /// Set a step's status explicitly
    StepStatus(StepStatusArgs),
    /// Add or update an agent reply on a step
    Reply(ReplyArgs),
    /// Insert a new step from JSON file or stdin
    AddStep(AddStepArgs),
    /// Patch an existing step's fields from JSON file or stdin
    UpdateStep(UpdateStepArgs),
    /// List saved guides
    List(ListArgs),
    /// Load the interactive 4-step demo guide
    Demo(DemoArgs),
    /// Delete a specific guide or clear all guides
    Clear(ClearArgs),
    /// Update stepwise binary and Claude Code skill to the latest release
    #[command(visible_aliases = ["upgrade", "self-update"])]
    Update(UpdateArgs),
    /// Uninstall stepwise binary, Claude Code skill, and state data
    #[command(visible_alias = "self-uninstall")]
    Uninstall(UninstallArgs),
    /// Check installation health, skill status, clipboard, and multiplexer
    Doctor(DoctorArgs),
}

#[derive(Debug, Args, Default)]
pub struct UiArgs {
    #[arg(long)]
    pub id: Option<String>,
    #[arg(long, value_enum)]
    pub theme: Option<ThemeMode>,
}

#[derive(Debug, Args)]
pub struct LoadArgs {
    /// Path to guide JSON file (reads stdin if omitted or '-')
    pub file: Option<PathBuf>,
    #[arg(long)]
    pub id: Option<String>,
    #[arg(long)]
    pub open: bool,
    #[arg(long, value_enum, default_value_t = PaneMode::Right)]
    pub pane: PaneMode,
    #[arg(long)]
    pub no_focus: bool,
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct OpenArgs {
    #[arg(long)]
    pub id: Option<String>,
    #[arg(long, value_enum, default_value_t = PaneMode::Right)]
    pub pane: PaneMode,
    #[arg(long)]
    pub no_focus: bool,
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct StatusArgs {
    #[arg(long)]
    pub id: Option<String>,
    #[arg(long)]
    pub json: bool,
    #[arg(long)]
    pub redact_secrets: bool,
}

#[derive(Debug, Args)]
pub struct WaitArgs {
    #[arg(long)]
    pub id: Option<String>,
    #[arg(long, default_value_t = 110)]
    pub timeout: u64,
    #[arg(long)]
    pub on_change: bool,
    #[arg(long)]
    pub json: bool,
    #[arg(long)]
    pub redact_secrets: bool,
}

#[derive(Debug, Args)]
pub struct StepDoneArgs {
    pub step: String,
    #[arg(long)]
    pub id: Option<String>,
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum CliStepStatus {
    Pending,
    Active,
    Done,
    Skipped,
    Blocked,
}

impl From<CliStepStatus> for StepStatus {
    fn from(value: CliStepStatus) -> Self {
        match value {
            CliStepStatus::Pending => StepStatus::Pending,
            CliStepStatus::Active => StepStatus::Active,
            CliStepStatus::Done => StepStatus::Done,
            CliStepStatus::Skipped => StepStatus::Skipped,
            CliStepStatus::Blocked => StepStatus::Blocked,
        }
    }
}

#[derive(Debug, Args)]
pub struct StepStatusArgs {
    pub step: String,
    #[arg(value_enum)]
    pub status: CliStepStatus,
    #[arg(long)]
    pub id: Option<String>,
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct ReplyArgs {
    pub step: String,
    pub message: String,
    #[arg(long)]
    pub id: Option<String>,
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct AddStepArgs {
    /// Path to step JSON file (reads stdin if omitted or '-')
    pub file: Option<PathBuf>,
    #[arg(long)]
    pub after: Option<String>,
    #[arg(long)]
    pub id: Option<String>,
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct UpdateStepArgs {
    pub step: String,
    /// Path to step patch JSON file (reads stdin if omitted or '-')
    pub file: Option<PathBuf>,
    #[arg(long)]
    pub id: Option<String>,
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct ListArgs {
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct DemoArgs {
    #[arg(long)]
    pub open: bool,
    #[arg(long, value_enum, default_value_t = PaneMode::Right)]
    pub pane: PaneMode,
    #[arg(long)]
    pub no_focus: bool,
}

#[derive(Debug, Args)]
pub struct ClearArgs {
    #[arg(long)]
    pub id: Option<String>,
    #[arg(long)]
    pub all: bool,
}

#[derive(Serialize)]
struct LoadOutput {
    id: String,
    title: String,
    steps: usize,
    revision: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    opened: Option<&'static str>,
}

#[derive(Serialize)]
struct OpenOutput {
    id: Option<String>,
    opened: &'static str,
}

#[derive(Serialize)]
struct ListEntry {
    id: String,
    title: String,
    done: usize,
    total: usize,
    revision: u64,
    updated_at: String,
    active: bool,
}

#[derive(Debug)]
pub enum ExecOutcome {
    Ok(String),
    Timeout(String),
}

pub fn run(cli: Cli) -> Result<i32, String> {
    let store = Store::from_env().map_err(|e| format!("Failed to resolve state dir: {e}"))?;
    let command = cli.command.unwrap_or(Commands::Ui(UiArgs::default()));

    match command {
        Commands::Ui(args) => {
            ui::run_ui(store, args.id.as_deref(), args.theme)?;
            Ok(0)
        }
        Commands::Load(args) => {
            let raw = read_input(args.file.as_ref())?;
            match exec_load(&store, &raw, args)? {
                ExecOutcome::Ok(out) => {
                    if !out.is_empty() {
                        println!("{out}");
                    }
                    Ok(0)
                }
                ExecOutcome::Timeout(_) => Ok(124),
            }
        }
        Commands::Open(args) => {
            let guide = resolve_required(&store, args.id.as_deref())?;
            let res = launch_tui(&store, Some(&guide.id), args.pane, args.no_focus)?;
            if args.json {
                let out = OpenOutput {
                    id: Some(guide.id),
                    opened: res.as_str(),
                };
                println!("{}", serde_json::to_string_pretty(&out).unwrap());
            } else {
                match res {
                    LaunchResult::ReloadedExisting => {
                        println!("Reloaded running TUI for guide '{}'.", guide.id);
                    }
                    LaunchResult::Launched(mux) => {
                        println!("Launched TUI in {mux} for guide '{}'.", guide.id);
                    }
                    LaunchResult::ManualFallback => {
                        println!(
                            "Loaded guide '{}'. Run `stepwise` in another terminal to open the TUI.",
                            guide.id
                        );
                    }
                }
            }
            Ok(0)
        }
        Commands::Status(args) => {
            let out = exec_status(&store, args.id.as_deref(), args.json, args.redact_secrets)?;
            println!("{out}");
            Ok(0)
        }
        Commands::Wait(args) => match exec_wait(&store, &args)? {
            ExecOutcome::Ok(out) => {
                println!("{out}");
                Ok(0)
            }
            ExecOutcome::Timeout(msg) => {
                eprintln!("{msg}");
                Ok(124)
            }
        },
        Commands::StepDone(args) => {
            let out = exec_step_status(
                &store,
                args.id.as_deref(),
                &args.step,
                StepStatus::Done,
                args.json,
            )?;
            println!("{out}");
            Ok(0)
        }
        Commands::StepStatus(args) => {
            let out = exec_step_status(
                &store,
                args.id.as_deref(),
                &args.step,
                args.status.into(),
                args.json,
            )?;
            println!("{out}");
            Ok(0)
        }
        Commands::Reply(args) => {
            let out = exec_reply(
                &store,
                args.id.as_deref(),
                &args.step,
                &args.message,
                args.json,
            )?;
            println!("{out}");
            Ok(0)
        }
        Commands::AddStep(args) => {
            let raw = read_input(args.file.as_ref())?;
            let out = exec_add_step(
                &store,
                args.id.as_deref(),
                &raw,
                args.after.as_deref(),
                args.json,
            )?;
            println!("{out}");
            Ok(0)
        }
        Commands::UpdateStep(args) => {
            let raw = read_input(args.file.as_ref())?;
            let out = exec_update_step(&store, args.id.as_deref(), &args.step, &raw, args.json)?;
            println!("{out}");
            Ok(0)
        }
        Commands::List(args) => {
            let out = exec_list(&store, args.json)?;
            println!("{out}");
            Ok(0)
        }
        Commands::Demo(args) => {
            let out = exec_demo(&store, args.open, args.pane, args.no_focus)?;
            println!("{out}");
            Ok(0)
        }
        Commands::Clear(args) => {
            let out = exec_clear(&store, args.id.as_deref(), args.all)?;
            println!("{out}");
            Ok(0)
        }
        Commands::Update(args) => {
            let out = exec_update(&args)?;
            println!("{out}");
            Ok(0)
        }
        Commands::Uninstall(args) => {
            let out = exec_uninstall(&store, &args)?;
            println!("{out}");
            Ok(0)
        }
        Commands::Doctor(args) => {
            let out = exec_doctor(&store, &args)?;
            println!("{out}");
            Ok(0)
        }
    }
}

fn read_input(file: Option<&PathBuf>) -> Result<String, String> {
    match file {
        Some(path) if path.as_os_str() != "-" => {
            fs::read_to_string(path).map_err(|e| format!("Failed to read {}: {e}", path.display()))
        }
        _ => {
            let mut buf = String::new();
            io::stdin()
                .read_to_string(&mut buf)
                .map_err(|e| format!("Failed to read stdin: {e}"))?;
            Ok(buf)
        }
    }
}

fn resolve_required(store: &Store, explicit_id: Option<&str>) -> Result<Guide, String> {
    let cwd = std::env::current_dir()
        .ok()
        .map(|p| p.to_string_lossy().to_string());
    store
        .resolve_active_guide(explicit_id, cwd.as_deref())
        .map_err(|e| format!("Failed to load guide: {e}"))?
        .ok_or_else(|| {
            "No active guide found. Run `stepwise load` or `stepwise demo` first.".to_string()
        })
}

pub fn exec_load(store: &Store, raw_json: &str, args: LoadArgs) -> Result<ExecOutcome, String> {
    let mut guide: Guide =
        serde_json::from_str(raw_json).map_err(|e| format!("Invalid guide JSON: {e}"))?;
    if let Some(id_override) = args.id {
        guide.id = id_override;
    }
    if guide.cwd.is_none() {
        guide.cwd = std::env::current_dir()
            .ok()
            .map(|p| p.to_string_lossy().to_string());
    }
    store
        .save_new_or_replace(&mut guide)
        .map_err(|e| format!("Failed to save guide: {e}"))?;
    store
        .set_current(&guide.id)
        .map_err(|e| format!("Failed to set current guide: {e}"))?;

    let opened = if args.open {
        Some(launch_tui(store, Some(&guide.id), args.pane, args.no_focus)?.as_str())
    } else {
        None
    };

    if args.json {
        let payload = LoadOutput {
            id: guide.id,
            title: guide.title,
            steps: guide.steps.len(),
            revision: guide.revision,
            opened,
        };
        Ok(ExecOutcome::Ok(
            serde_json::to_string_pretty(&payload).unwrap(),
        ))
    } else {
        let mut msg = format!(
            "Loaded '{}' ({}, {} steps, rev {})",
            guide.title,
            guide.id,
            guide.steps.len(),
            guide.revision
        );
        if let Some(mode) = opened {
            msg.push_str(&format!(" | opened={mode}"));
        }
        Ok(ExecOutcome::Ok(msg))
    }
}

pub fn exec_status(
    store: &Store,
    explicit_id: Option<&str>,
    as_json: bool,
    redact_secrets: bool,
) -> Result<String, String> {
    let guide = resolve_required(store, explicit_id)?;
    let out_guide = if redact_secrets {
        guide.redact_secrets_clone()
    } else {
        guide
    };
    if as_json {
        Ok(serde_json::to_string_pretty(&out_guide).unwrap())
    } else {
        Ok(out_guide.format_markdown(redact_secrets))
    }
}

pub fn exec_wait(store: &Store, args: &WaitArgs) -> Result<ExecOutcome, String> {
    let initial = resolve_required(store, args.id.as_deref())?;
    let target_id = initial.id.clone();
    let initial_rev = initial.revision;
    let initial_seq = initial.handoff.as_ref().map(|h| h.sequence).unwrap_or(0);
    let initial_blocked = initial
        .steps
        .iter()
        .filter(|s| s.status == StepStatus::Blocked)
        .count();
    let initial_done = initial.all_finished();

    let deadline = Instant::now() + Duration::from_secs(args.timeout);

    loop {
        if let Ok(current) = store.load_guide(&target_id) {
            let cur_seq = current.handoff.as_ref().map(|h| h.sequence).unwrap_or(0);
            let cur_blocked = current
                .steps
                .iter()
                .filter(|s| s.status == StepStatus::Blocked)
                .count();
            let triggered = cur_seq > initial_seq
                || (!initial_done && current.all_finished())
                || cur_blocked > initial_blocked
                || (args.on_change && current.revision > initial_rev);

            if triggered {
                let out_guide = if args.redact_secrets {
                    current.redact_secrets_clone()
                } else {
                    current
                };
                let text = if args.json {
                    serde_json::to_string_pretty(&out_guide).unwrap()
                } else {
                    out_guide.format_markdown(args.redact_secrets)
                };
                return Ok(ExecOutcome::Ok(text));
            }
        }

        if Instant::now() >= deadline {
            return Ok(ExecOutcome::Timeout(format!(
                "Timed out after {}s waiting for updates on guide '{}'.",
                args.timeout, target_id
            )));
        }

        std::thread::sleep(Duration::from_millis(150));
    }
}

pub fn exec_step_status(
    store: &Store,
    explicit_id: Option<&str>,
    selector: &str,
    status: StepStatus,
    as_json: bool,
) -> Result<String, String> {
    let mut guide = resolve_required(store, explicit_id)?;
    let idx = guide
        .find_step_index(selector)
        .ok_or_else(|| format!("Step '{selector}' not found in guide '{}'", guide.id))?;
    let step_id = guide.steps[idx].id.clone();
    guide.steps[idx].status = status;
    guide.push_message(
        OledRole::Sys,
        Some(step_id),
        format!(
            "CH {:02} MARKED {}",
            idx + 1,
            status.to_string().to_uppercase()
        ),
    );
    store
        .save_guide(&mut guide)
        .map_err(|e| format!("Failed to save guide: {e}"))?;

    if as_json {
        Ok(serde_json::to_string_pretty(&guide).unwrap())
    } else {
        Ok(format!(
            "Step {} ('{}') → {} (rev {})",
            idx + 1,
            guide.steps[idx].id,
            status,
            guide.revision
        ))
    }
}

pub fn exec_reply(
    store: &Store,
    explicit_id: Option<&str>,
    selector: &str,
    message: &str,
    as_json: bool,
) -> Result<String, String> {
    let mut guide = resolve_required(store, explicit_id)?;
    let idx = guide
        .find_step_index(selector)
        .ok_or_else(|| format!("Step '{selector}' not found in guide '{}'", guide.id))?;
    let step_id = guide.steps[idx].id.clone();
    let trimmed = message.trim();
    guide.steps[idx].agent_note = if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    };
    if !trimmed.is_empty() {
        guide.push_message(OledRole::Claude, Some(step_id), trimmed);
    }
    store
        .save_guide(&mut guide)
        .map_err(|e| format!("Failed to save guide: {e}"))?;

    if as_json {
        Ok(serde_json::to_string_pretty(&guide).unwrap())
    } else {
        Ok(format!(
            "Updated agent reply on step {} ('{}', rev {})",
            idx + 1,
            guide.steps[idx].id,
            guide.revision
        ))
    }
}

pub fn exec_add_step(
    store: &Store,
    explicit_id: Option<&str>,
    raw_json: &str,
    after: Option<&str>,
    as_json: bool,
) -> Result<String, String> {
    let mut guide = resolve_required(store, explicit_id)?;
    let new_step: Step =
        serde_json::from_str(raw_json).map_err(|e| format!("Invalid step JSON: {e}"))?;

    let insert_idx = if let Some(after_sel) = after {
        let pos = guide
            .find_step_index(after_sel)
            .ok_or_else(|| format!("Reference step '{after_sel}' not found"))?;
        pos + 1
    } else {
        guide.steps.len()
    };

    let title = new_step.title.clone();
    let agent_note = new_step.agent_note.clone();
    guide.steps.insert(insert_idx, new_step);
    guide.normalize();
    let step_id = guide.steps[insert_idx].id.clone();
    guide.push_message(
        OledRole::Sys,
        Some(step_id.clone()),
        format!("CH {:02} ADDED // {}", insert_idx + 1, title),
    );
    if let Some(note) = agent_note
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        guide.push_message(OledRole::Claude, Some(step_id), note);
    }
    store
        .save_guide(&mut guide)
        .map_err(|e| format!("Failed to save guide: {e}"))?;

    if as_json {
        Ok(serde_json::to_string_pretty(&guide).unwrap())
    } else {
        Ok(format!(
            "Added step {} ('{}', rev {})",
            insert_idx + 1,
            guide.steps[insert_idx].id,
            guide.revision
        ))
    }
}

pub fn exec_update_step(
    store: &Store,
    explicit_id: Option<&str>,
    selector: &str,
    raw_json: &str,
    as_json: bool,
) -> Result<String, String> {
    let mut guide = resolve_required(store, explicit_id)?;
    let idx = guide
        .find_step_index(selector)
        .ok_or_else(|| format!("Step '{selector}' not found in guide '{}'", guide.id))?;
    let patch: StepPatch =
        serde_json::from_str(raw_json).map_err(|e| format!("Invalid step patch JSON: {e}"))?;
    let fields = patch.patched_field_names();
    let patched_note = patch.agent_note.clone();
    guide.steps[idx].apply_patch(patch);
    let step_id = guide.steps[idx].id.clone();
    if !fields.is_empty() {
        let fields_str = fields.join(", ");
        guide.push_message(
            OledRole::Sys,
            Some(step_id.clone()),
            format!("CH {:02} PATCHED // {}", idx + 1, fields_str.to_uppercase()),
        );
    }
    if let Some(note) = patched_note
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        guide.push_message(OledRole::Claude, Some(step_id), note);
    }
    store
        .save_guide(&mut guide)
        .map_err(|e| format!("Failed to save guide: {e}"))?;

    if as_json {
        Ok(serde_json::to_string_pretty(&guide).unwrap())
    } else {
        Ok(format!(
            "Updated step {} ('{}', rev {})",
            idx + 1,
            guide.steps[idx].id,
            guide.revision
        ))
    }
}

pub fn exec_list(store: &Store, as_json: bool) -> Result<String, String> {
    let guides = store
        .list_guides()
        .map_err(|e| format!("Failed to list guides: {e}"))?;
    let current = store.get_current_id();

    if as_json {
        let entries: Vec<ListEntry> = guides
            .iter()
            .map(|g| {
                let (done, total) = g.progress();
                ListEntry {
                    id: g.id.clone(),
                    title: g.title.clone(),
                    done,
                    total,
                    revision: g.revision,
                    updated_at: g.updated_at.clone(),
                    active: current.as_deref() == Some(g.id.as_str()),
                }
            })
            .collect();
        return Ok(serde_json::to_string_pretty(&entries).unwrap());
    }

    if guides.is_empty() {
        return Ok("No guides saved. Run `stepwise demo` or `stepwise load`.".to_string());
    }

    let mut out = String::new();
    for g in &guides {
        let (done, total) = g.progress();
        let marker = if current.as_deref() == Some(g.id.as_str()) {
            "*"
        } else {
            " "
        };
        out.push_str(&format!(
            "{marker} {} — {} ({done}/{total}, rev {})\n",
            g.id, g.title, g.revision
        ));
    }
    Ok(out.trim_end().to_string())
}

pub fn exec_demo(
    store: &Store,
    open: bool,
    pane: PaneMode,
    no_focus: bool,
) -> Result<String, String> {
    let mut guide = demo_guide();
    guide.cwd = std::env::current_dir()
        .ok()
        .map(|p| p.to_string_lossy().to_string());
    store
        .save_new_or_replace(&mut guide)
        .map_err(|e| format!("Failed to save demo guide: {e}"))?;
    store
        .set_current(&guide.id)
        .map_err(|e| format!("Failed to set active guide: {e}"))?;

    if open {
        let res = launch_tui(store, Some(&guide.id), pane, no_focus)?;
        Ok(format!(
            "Loaded demo guide '{}' ({} steps) | opened={}",
            guide.id,
            guide.steps.len(),
            res.as_str()
        ))
    } else {
        Ok(format!(
            "Loaded demo guide '{}' ({} steps). Run `stepwise` to open the TUI.",
            guide.id,
            guide.steps.len()
        ))
    }
}

pub fn exec_clear(store: &Store, explicit_id: Option<&str>, all: bool) -> Result<String, String> {
    if all {
        let n = store
            .clear_all()
            .map_err(|e| format!("Failed to clear guides: {e}"))?;
        return Ok(format!("Cleared {n} guide(s)."));
    }

    let target = explicit_id
        .map(ToString::to_string)
        .or_else(|| store.get_current_id())
        .ok_or_else(|| "Specify `--id <id>` or `--all` to clear guides.".to_string())?;

    let removed = store
        .delete_guide(&target)
        .map_err(|e| format!("Failed to delete guide: {e}"))?;
    if removed {
        Ok(format!("Deleted guide '{target}'."))
    } else {
        Ok(format!("Guide '{target}' not found."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{utc_now_iso, HandoffEvent, HandoffReason};
    use std::time::UNIX_EPOCH;

    fn temp_store(name: &str) -> Store {
        let nanos = std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "stepwise-cli-{name}-{}-{nanos}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        Store::with_root(dir)
    }

    #[test]
    fn cli_end_to_end_workflow_and_wait() {
        let store = temp_store("e2e");

        let guide_json = r#"{
            "title": "Cloudflare DNS Setup",
            "steps": [
                {
                    "id": "add-record",
                    "title": "Add CNAME record",
                    "urls": ["https://dash.cloudflare.com"],
                    "fields": [{"label": "Target", "value": "cname.vercel-dns.com"}],
                    "inputs": [{"key": "zone_id", "secret": false}]
                },
                {
                    "title": "Verify SSL"
                }
            ]
        }"#;

        let load_res = exec_load(
            &store,
            guide_json,
            LoadArgs {
                file: None,
                id: None,
                open: false,
                pane: PaneMode::Right,
                no_focus: false,
                json: true,
            },
        )
        .unwrap();
        match load_res {
            ExecOutcome::Ok(s) => assert!(s.contains("cloudflare-dns-setup")),
            _ => panic!("expected Ok"),
        }

        let status = exec_status(&store, None, false, false).unwrap();
        assert!(status.contains("Cloudflare DNS Setup"));
        assert!(status.contains("add-record"));

        exec_step_status(&store, None, "1", StepStatus::Done, false).unwrap();
        exec_reply(&store, None, "step-2", "Use Full (strict) mode", false).unwrap();

        let new_step_json = r#"{"id":"check-dig","title":"Run dig check","items":[{"kind":"command","content":"dig +short example.com"}]}"#;
        exec_add_step(&store, None, new_step_json, Some("1"), false).unwrap();

        let patch_json = r#"{"expect":"Returns 200 OK"}"#;
        exec_update_step(&store, None, "check-dig", patch_json, false).unwrap();

        let saved = store.load_guide("cloudflare-dns-setup").unwrap();
        assert_eq!(saved.messages.len(), 4);
        assert_eq!(saved.messages[0].text, "CH 01 MARKED DONE");
        assert_eq!(saved.messages[1].role, OledRole::Claude);
        assert_eq!(saved.messages[1].text, "Use Full (strict) mode");
        assert_eq!(saved.messages[2].text, "CH 02 ADDED // Run dig check");
        assert_eq!(saved.messages[3].text, "CH 02 PATCHED // EXPECT");

        let list_txt = exec_list(&store, false).unwrap();
        assert!(list_txt.contains("cloudflare-dns-setup"));
        assert!(list_txt.contains("1/3"));

        // Test wait waking up on external handoff from another thread
        let bg_store = store.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            let mut g = bg_store.load_guide("cloudflare-dns-setup").unwrap();
            g.handoff = Some(HandoffEvent {
                sequence: 1,
                reason: HandoffReason::Ping,
                step_id: Some("check-dig".to_string()),
                message: Some("Ready".to_string()),
                timestamp: utc_now_iso(),
            });
            bg_store.save_guide(&mut g).unwrap();
        });

        let wait_res = exec_wait(
            &store,
            &WaitArgs {
                id: None,
                timeout: 5,
                on_change: false,
                json: true,
                redact_secrets: false,
            },
        )
        .unwrap();
        match wait_res {
            ExecOutcome::Ok(s) => assert!(s.contains("\"sequence\": 1")),
            _ => panic!("expected wait wakeup"),
        }

        // Test clear
        let cleared = exec_clear(&store, None, true).unwrap();
        assert!(cleared.contains("Cleared 1"));

        let _ = fs::remove_dir_all(store.root());
    }
}
