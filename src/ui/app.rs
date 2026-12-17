use crate::demo::demo_guide;
use crate::model::{
    utc_now_iso, CommandResult, CopyKind, Guide, HandoffEvent, HandoffReason, OledRole, Step,
    StepStatus,
};
use crate::platform::{copy_to_clipboard, open_url};
use crate::store::{Store, UiConfig};
use crate::ui::runner::{
    fault_code, latest_failed_output, step_fault_code, CommandRunner, RunEvent, RunKind, RunTarget,
    StepRuntimeOutputs,
};
use crate::ui::text::{apply_line_edit_key, truncate_display, truncate_mid};
use crate::ui::theme::{Theme, ThemeMode};
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::Rect;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HwMode {
    Deck,
    #[default]
    Coop,
    Oled,
}

impl HwMode {
    pub fn next(self) -> Self {
        match self {
            HwMode::Deck => HwMode::Coop,
            HwMode::Coop => HwMode::Oled,
            HwMode::Oled => HwMode::Deck,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            HwMode::Deck => HwMode::Oled,
            HwMode::Coop => HwMode::Deck,
            HwMode::Oled => HwMode::Coop,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            HwMode::Deck => "deck",
            HwMode::Coop => "coop",
            HwMode::Oled => "oled",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            HwMode::Deck => "DECK",
            HwMode::Coop => "CO-OP",
            HwMode::Oled => "OLED",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "deck" => Some(HwMode::Deck),
            "coop" | "co-op" | "split" => Some(HwMode::Coop),
            "oled" | "chat" => Some(HwMode::Oled),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Channels,
    Deck,
    Oled,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LineBuffer {
    pub text: String,
    pub cursor: usize,
}

impl LineBuffer {
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
    }

    pub fn insert_str(&mut self, s: &str) {
        let cur = self.cursor.min(self.text.len());
        self.text.insert_str(cur, s);
        self.cursor = cur + s.len();
    }

    pub fn apply_key(&mut self, key: KeyEvent) -> bool {
        apply_line_edit_key(&mut self.text, &mut self.cursor, key)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingHandoff {
    pub step_id: Option<String>,
    pub target_label: String,
    pub preview_lines: Vec<String>,
    pub missing_inputs_count: usize,
    pub custom_message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Normal,
    OledCompose,
    ConfirmHandoff(PendingHandoff),
    InsertInput {
        input_idx: usize,
        buffer: String,
        cursor: usize,
        reveal: bool,
    },
    EditNote {
        buffer: String,
        cursor: usize,
        mark_blocked: bool,
    },
    CommandPalette {
        buffer: String,
        cursor: usize,
    },
    Search {
        query: String,
    },
    GuidePicker {
        selected: usize,
        guides: Vec<Guide>,
    },
    Help,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Warn,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionItem {
    Url {
        num: usize,
        label: Option<String>,
        url: String,
    },
    Field {
        num: usize,
        label: String,
        value: String,
    },
    Input {
        num: usize,
        input_idx: usize,
        key: String,
        label: String,
    },
    CopyBlock {
        num: usize,
        block_idx: usize,
        kind: CopyKind,
        label: Option<String>,
        content: String,
    },
    Verify {
        num: usize,
        command: String,
    },
}

impl ActionItem {
    pub fn num(&self) -> usize {
        match self {
            ActionItem::Url { num, .. }
            | ActionItem::Field { num, .. }
            | ActionItem::Input { num, .. }
            | ActionItem::CopyBlock { num, .. }
            | ActionItem::Verify { num, .. } => *num,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HitAction {
    Noop,
    SelectStep(usize),
    StepPrev,
    StepNext,
    FocusChannels,
    FocusDeck,
    FocusOled,
    SetHwMode(HwMode),
    OpenUrl {
        label: String,
        url: String,
    },
    CopyText {
        label: String,
        text: String,
    },
    RunBlock {
        block_idx: usize,
        label: String,
        command: String,
    },
    RunVerify,
    CancelRun,
    DiagnoseFault,
    EditInput(usize),
    ToggleDone,
    OpenBlockerNote,
    OpenNote,
    FocusOledCompose,
    SubmitOledCompose,
    RequestHandoff,
    ApproveHandoff,
    CancelHandoff,
    EditMissingInput,
    CycleTheme,
    ToggleHelp,
    OpenGuidePicker,
    SelectPickerGuide(usize),
    CloseModal,
    LoadDemo,
}

#[derive(Debug, Clone)]
pub struct HitRegion {
    pub rect: Rect,
    pub action: HitAction,
}

impl HitRegion {
    pub fn contains(&self, col: u16, row: u16) -> bool {
        rect_contains(self.rect, col, row)
    }
}

pub const PALETTE_COMMANDS: &[(&str, &str)] = &[
    ("deck", "Switch layout to DECK (full deck + OLED ticker)"),
    ("coop", "Switch layout to CO-OP (split deck + OLED)"),
    ("oled", "Switch layout to OLED (full Co-Pilot screen)"),
    ("mode", "Switch layout (:mode deck|coop|oled)"),
    ("done", "Toggle current channel done"),
    ("skip", "Toggle current channel skipped"),
    ("block", "Mark channel blocked (:block <reason>)"),
    ("note", "Set channel note (:note <text>)"),
    ("send", "Send progress or message to Claude (:send [msg])"),
    ("run", "Run focused or first shell command"),
    ("verify", "Run channel verify check"),
    ("fault", "Send failed output diagnostics to Claude"),
    ("diagnose", "Send failed output diagnostics to Claude"),
    ("cancel", "Cancel currently running command"),
    ("open", "Open focused or first URL"),
    ("copy", "Copy focused item (never executes)"),
    ("export", "Copy full guide as Markdown"),
    (
        "theme",
        "Switch faceplate (:theme chalk|carbon|phosphor|ansi)",
    ),
    ("zen", "Toggle Zen mode (collapse channel strip)"),
    ("undo", "Undo last status change"),
    ("guides", "Open guide switcher"),
    ("demo", "Load interactive demo guide"),
    ("help", "Show keyboard and mouse controls"),
    ("quit", "Quit stepwise"),
];

pub struct App {
    pub store: Store,
    pub theme_mode: ThemeMode,
    pub theme: Theme,
    pub hw_mode: HwMode,
    pub zen_mode: bool,
    pub guide: Option<Guide>,
    pub loaded_revision: u64,
    pub loaded_stamp: Option<(u128, u64)>,
    pub last_poll_at: Instant,
    pub selected_step: usize,
    pub selected_action: usize,
    pub focus: Focus,
    pub mode: Mode,
    pub oled_composer: LineBuffer,
    pub deck_scroll: u16,
    pub deck_max_scroll: u16,
    pub deck_viewport_h: u16,
    pub oled_scroll: u16,
    pub oled_max_scroll: u16,
    pub oled_viewport_h: u16,
    pub oled_follow: bool,
    pub sidebar_scroll: u16,
    pub channels_visible_cards: usize,
    pub help_scroll: u16,
    pub help_max_scroll: u16,
    pub pending_g: bool,
    pub undo_stack: Vec<(usize, StepStatus)>,
    pub toast: Option<(String, ToastKind, Instant)>,
    pub copied_flash: Option<(String, Instant)>,
    pub copied_values: HashSet<(String, String)>,
    pub opened_urls: HashSet<(String, String)>,
    pub step_outputs: HashMap<String, StepRuntimeOutputs>,
    pub runner: CommandRunner,
    pub awaiting_agent_since: Option<Instant>,
    pub last_sync_at: Option<Instant>,
    pub unread_agent_steps: HashSet<String>,
    pub hover_pos: Option<(u16, u16)>,
    pub started_at: Instant,
    pub tick: u64,
    pub hits: Vec<HitRegion>,
    pub channels_rect: Rect,
    pub deck_rect: Rect,
    pub oled_rect: Rect,
    pub action_line_ranges: Vec<(u16, u16)>,
    pub should_quit: bool,
}

impl App {
    pub fn new(store: Store, explicit_id: Option<&str>, cli_theme: Option<ThemeMode>) -> Self {
        Self::with_runner(store, explicit_id, cli_theme, CommandRunner::new())
    }

    pub fn with_runner(
        store: Store,
        explicit_id: Option<&str>,
        cli_theme: Option<ThemeMode>,
        runner: CommandRunner,
    ) -> Self {
        let cfg = store.load_config();
        let theme_mode = ThemeMode::resolve(cli_theme, cfg.theme.as_deref());
        let theme = Theme::from_mode(theme_mode);
        let hw_mode = cfg
            .hw_mode
            .as_deref()
            .and_then(HwMode::from_name)
            .unwrap_or(HwMode::Coop);

        let cwd = std::env::current_dir()
            .ok()
            .map(|p| p.to_string_lossy().to_string());
        let guide = store
            .resolve_active_guide(explicit_id, cwd.as_deref())
            .ok()
            .flatten();

        let mut step_outputs = HashMap::new();
        let (loaded_revision, loaded_stamp, selected_step) = if let Some(ref g) = guide {
            hydrate_guide_outputs(g, &mut step_outputs);
            let stamp = store.file_stamp(&g.id);
            let initial_step = first_unfinished_step(g).unwrap_or(0);
            (g.revision, stamp, initial_step)
        } else {
            (0, None, 0)
        };

        let mut app = Self {
            store,
            theme_mode,
            theme,
            hw_mode,
            zen_mode: false,
            guide,
            loaded_revision,
            loaded_stamp,
            last_poll_at: Instant::now()
                .checked_sub(Duration::from_secs(1))
                .unwrap_or_else(Instant::now),
            selected_step,
            selected_action: 0,
            focus: Focus::Channels,
            mode: Mode::Normal,
            oled_composer: LineBuffer::default(),
            deck_scroll: 0,
            deck_max_scroll: 0,
            deck_viewport_h: 10,
            oled_scroll: 0,
            oled_max_scroll: 0,
            oled_viewport_h: 8,
            oled_follow: true,
            sidebar_scroll: 0,
            channels_visible_cards: 4,
            help_scroll: 0,
            help_max_scroll: 0,
            pending_g: false,
            undo_stack: Vec::new(),
            toast: None,
            copied_flash: None,
            copied_values: HashSet::new(),
            opened_urls: HashSet::new(),
            step_outputs,
            runner,
            awaiting_agent_since: None,
            last_sync_at: None,
            unread_agent_steps: HashSet::new(),
            hover_pos: None,
            started_at: Instant::now(),
            tick: 0,
            hits: Vec::new(),
            channels_rect: Rect::default(),
            deck_rect: Rect::default(),
            oled_rect: Rect::default(),
            action_line_ranges: Vec::new(),
            should_quit: false,
        };
        app.seed_demo_copies();
        app
    }

    /// The bundled demo opens with one pad already copied so the READY state is visible.
    fn seed_demo_copies(&mut self) {
        let Some(ref guide) = self.guide else {
            return;
        };
        if guide.id != "demo-github-oauth" {
            return;
        }
        for (step_id, value) in crate::demo::DEMO_PRECOPIED {
            self.copied_values
                .insert((step_id.to_string(), value.to_string()));
        }
    }

    pub fn on_tick(&mut self) {
        self.tick = self.tick.wrapping_add(1);
        if self
            .awaiting_agent_since
            .is_some_and(|at| at.elapsed() >= Duration::from_secs(30))
        {
            self.awaiting_agent_since = None;
        }
    }

    pub fn needs_fast_tick(&self) -> bool {
        self.runner.is_running()
            || self.awaiting_agent_since.is_some()
            || self.any_step_fault()
            || self
                .copied_flash
                .as_ref()
                .is_some_and(|(_, at)| at.elapsed() < Duration::from_millis(1600))
    }

    pub fn any_step_fault(&self) -> bool {
        let Some(ref guide) = self.guide else {
            return false;
        };
        guide
            .steps
            .iter()
            .any(|s| step_fault_code(s, self.step_outputs.get(&s.id)).is_some())
    }

    pub fn current_step_fault(&self) -> Option<i32> {
        let step = self.current_step()?;
        step_fault_code(step, self.step_outputs.get(&step.id))
    }

    pub fn is_recently_synced(&self) -> bool {
        self.last_sync_at
            .is_some_and(|at| at.elapsed() < Duration::from_millis(2400))
    }

    pub fn is_recently_copied(&self, text: &str) -> bool {
        self.copied_flash.as_ref().is_some_and(|(copied, at)| {
            copied == text && at.elapsed() < Duration::from_millis(1600)
        })
    }

    pub fn is_value_copied(&self, step_id: &str, value: &str) -> bool {
        self.copied_values
            .contains(&(step_id.to_string(), value.to_string()))
    }

    pub fn is_url_opened(&self, step_id: &str, url: &str) -> bool {
        self.opened_urls
            .contains(&(step_id.to_string(), url.to_string()))
    }

    pub fn is_hovered(&self, rect: Rect) -> bool {
        let Some((col, row)) = self.hover_pos else {
            return false;
        };
        rect_contains(rect, col, row)
    }

    pub fn elapsed_secs(&self) -> u64 {
        self.started_at.elapsed().as_secs()
    }

    pub fn elapsed_mm_ss(&self) -> String {
        let secs = self.elapsed_secs();
        if secs < 6_000 {
            format!("{:02}:{:02}", secs / 60, secs % 60)
        } else {
            let hrs = (secs / 3_600).min(99);
            let mins = (secs % 3_600) / 60;
            format!("{hrs:02}:{mins:02}")
        }
    }

    pub fn elapsed_label(&self) -> String {
        let secs = self.elapsed_secs();
        let mins = secs / 60;
        let rem = secs % 60;
        if mins >= 60 {
            let hrs = mins / 60;
            let m = mins % 60;
            format!("{hrs}h {m:02}m")
        } else {
            format!("{mins:02}:{rem:02}")
        }
    }

    pub fn set_toast(&mut self, msg: impl Into<String>, kind: ToastKind) {
        self.toast = Some((msg.into(), kind, Instant::now()));
    }

    pub fn active_toast(&self) -> Option<(&str, ToastKind)> {
        let (msg, kind, at) = self.toast.as_ref()?;
        if at.elapsed() < Duration::from_secs(4) {
            Some((msg.as_str(), *kind))
        } else {
            None
        }
    }

    pub fn current_step(&self) -> Option<&Step> {
        self.guide.as_ref()?.steps.get(self.selected_step)
    }

    pub fn current_action_items(&self) -> Vec<ActionItem> {
        let Some(step) = self.current_step() else {
            return Vec::new();
        };
        let mut items = Vec::new();
        let mut num = 1usize;

        for u in &step.urls {
            items.push(ActionItem::Url {
                num,
                label: u.label.clone(),
                url: u.url.clone(),
            });
            num += 1;
        }
        for f in &step.fields {
            items.push(ActionItem::Field {
                num,
                label: f.label.clone(),
                value: f.value.clone(),
            });
            num += 1;
        }
        for (block_idx, item) in step.items.iter().enumerate() {
            items.push(ActionItem::CopyBlock {
                num,
                block_idx,
                kind: item.kind,
                label: item.label.clone(),
                content: item.content.clone(),
            });
            num += 1;
        }
        if let Some(ref cmd) = step.verify {
            items.push(ActionItem::Verify {
                num,
                command: cmd.clone(),
            });
            num += 1;
        }
        for (idx, input) in step.inputs.iter().enumerate() {
            items.push(ActionItem::Input {
                num,
                input_idx: idx,
                key: input.key.clone(),
                label: input.display_label().to_string(),
            });
            num += 1;
        }
        items
    }

    pub fn visible_step_indices(&self) -> Vec<usize> {
        let Some(ref g) = self.guide else {
            return Vec::new();
        };
        let query = match &self.mode {
            Mode::Search { query } => query.trim().to_ascii_lowercase(),
            _ => String::new(),
        };
        if query.is_empty() {
            return (0..g.steps.len()).collect();
        }
        g.steps
            .iter()
            .enumerate()
            .filter(|(_, s)| step_matches_query(s, &query))
            .map(|(i, _)| i)
            .collect()
    }

    pub fn drain_runner_events(&mut self) {
        let events = self.runner.drain();
        for RunEvent::Completed(ev) in events {
            let step_id = ev.target.step_id.clone();
            let Some(step_idx) = self
                .guide
                .as_ref()
                .and_then(|g| g.steps.iter().position(|s| s.id == step_id))
            else {
                continue;
            };

            if ev.cancelled {
                if let Some(ref mut guide) = self.guide {
                    guide.push_message(
                        OledRole::Sys,
                        Some(step_id),
                        format!("EXEC CANCELLED ON CH {:02}", step_idx + 1),
                    );
                }
                self.oled_follow = true;
                self.set_toast("EXEC CANCELLED", ToastKind::Warn);
                continue;
            }

            let code = ev.result.exit_code;
            let ms = ev.result.duration_ms;

            {
                let rt = self.step_outputs.entry(step_id.clone()).or_default();
                match &ev.target.kind {
                    RunKind::Verify => rt.record_verify(ev.result.clone()),
                    RunKind::Block { block_idx, .. } => {
                        rt.record_block(*block_idx, ev.result.clone());
                    }
                }
            }

            match ev.target.kind {
                RunKind::Verify => {
                    let mut marked_done = false;
                    let mut all_done = false;
                    if let Some(ref mut guide) = self.guide {
                        if let Some(step) = guide.steps.get_mut(step_idx) {
                            step.last_output = Some(ev.result.clone());
                            if code == 0 && step.status != StepStatus::Done {
                                self.undo_stack.push((step_idx, step.status));
                                step.status = StepStatus::Done;
                                marked_done = true;
                            }
                        }
                        if code == 0 {
                            guide.push_message(
                                OledRole::Sys,
                                Some(step_id.clone()),
                                format!("CH {:02} VERIFY PASS (0) // {ms}ms", step_idx + 1),
                            );
                            all_done = guide.all_finished();
                            if marked_done && all_done {
                                let next_seq =
                                    guide.handoff.as_ref().map(|h| h.sequence + 1).unwrap_or(1);
                                guide.handoff = Some(HandoffEvent {
                                    sequence: next_seq,
                                    reason: HandoffReason::Completed,
                                    step_id: Some(step_id.clone()),
                                    message: Some("All steps verified and completed".to_string()),
                                    timestamp: utc_now_iso(),
                                });
                            }
                        } else {
                            let snippet = first_output_snippet(&ev.result);
                            let msg = if snippet.is_empty() {
                                format!(
                                    "FAULT {} ON CH {:02} — PRESS [F] TO PATCH",
                                    fault_code(code),
                                    step_idx + 1
                                )
                            } else {
                                format!(
                                    "FAULT {} ON CH {:02}: {snippet} — PRESS [F] TO PATCH",
                                    fault_code(code),
                                    step_idx + 1
                                )
                            };
                            guide.push_message(OledRole::Fault, Some(step_id.clone()), msg);
                        }
                    }
                    self.persist_guide();
                    self.oled_follow = true;
                    if code == 0 {
                        if all_done {
                            self.set_toast(
                                format!("CH {:02} VERIFIED — ALL CHANNELS COMPLETE", step_idx + 1),
                                ToastKind::Success,
                            );
                        } else if marked_done {
                            self.set_toast(
                                format!("CH {:02} VERIFIED — LED GREEN", step_idx + 1),
                                ToastKind::Success,
                            );
                        } else {
                            self.set_toast(format!("VERIFY PASS ({ms}ms)"), ToastKind::Success);
                        }
                    } else {
                        if self.hw_mode == HwMode::Deck {
                            self.hw_mode = HwMode::Coop;
                        }
                        self.set_toast(
                            format!(
                                "FAULT LED LIT ON CH {:02} — PRESS [F] TO PATCH",
                                step_idx + 1
                            ),
                            ToastKind::Error,
                        );
                    }
                }
                RunKind::Block { label, .. } => {
                    if let Some(ref mut guide) = self.guide {
                        if let Some(step) = guide.steps.get_mut(step_idx) {
                            step.last_output = Some(ev.result.clone());
                        }
                        if code != 0 {
                            let snippet = first_output_snippet(&ev.result);
                            let msg = if snippet.is_empty() {
                                format!(
                                    "FAULT {} ON CH {:02} // {label} — PRESS [F] TO PATCH",
                                    fault_code(code),
                                    step_idx + 1
                                )
                            } else {
                                format!(
                                    "FAULT {} ON CH {:02} // {label}: {snippet} — PRESS [F] TO PATCH",
                                    fault_code(code),
                                    step_idx + 1
                                )
                            };
                            guide.push_message(OledRole::Fault, Some(step_id.clone()), msg);
                        }
                    }
                    self.persist_guide();
                    if code == 0 {
                        self.set_toast(format!("EXEC EXIT 0 ({ms}ms)"), ToastKind::Success);
                    } else {
                        if self.hw_mode == HwMode::Deck {
                            self.hw_mode = HwMode::Coop;
                        }
                        self.oled_follow = true;
                        self.set_toast(
                            format!(
                                "FAULT LED LIT ON CH {:02} — PRESS [F] TO PATCH",
                                step_idx + 1
                            ),
                            ToastKind::Error,
                        );
                    }
                }
            }
        }
    }

    pub fn poll_external_changes(&mut self) {
        if self.last_poll_at.elapsed() < Duration::from_millis(250) {
            return;
        }
        self.poll_external_changes_now();
    }

    pub fn poll_external_changes_now(&mut self) {
        self.last_poll_at = Instant::now();
        if matches!(
            self.mode,
            Mode::InsertInput { .. }
                | Mode::EditNote { .. }
                | Mode::GuidePicker { .. }
                | Mode::ConfirmHandoff(_)
        ) {
            return;
        }

        let current_disk_id = self.store.get_current_id();
        let active_id = self.guide.as_ref().map(|g| g.id.clone());

        if let Some(ref cur_id) = current_disk_id {
            if active_id.as_deref() != Some(cur_id.as_str()) {
                if let Ok(new_guide) = self.store.load_guide(cur_id) {
                    let title = new_guide.title.clone();
                    self.switch_to_loaded_guide(new_guide);
                    self.last_sync_at = Some(Instant::now());
                    self.set_toast(format!("LOADED UNIT: {title}"), ToastKind::Info);
                    return;
                }
            }
        }

        let Some(ref id) = active_id else {
            if let Ok(Some(new_guide)) = self.store.resolve_active_guide(None, None) {
                let title = new_guide.title.clone();
                self.switch_to_loaded_guide(new_guide);
                self.last_sync_at = Some(Instant::now());
                self.set_toast(format!("LOADED UNIT: {title}"), ToastKind::Info);
            }
            return;
        };

        let stamp = self.store.file_stamp(id);
        if stamp.is_some() && stamp != self.loaded_stamp {
            if let Ok(disk_guide) = self.store.load_guide(id) {
                self.loaded_stamp = stamp;
                if disk_guide.revision > self.loaded_revision {
                    let mut reply_step: Option<usize> = None;
                    let mut added_count = 0usize;

                    if let Some(ref old_guide) = self.guide {
                        let old_map: HashMap<&str, &Step> =
                            old_guide.steps.iter().map(|s| (s.id.as_str(), s)).collect();
                        for (idx, step) in disk_guide.steps.iter().enumerate() {
                            match old_map.get(step.id.as_str()) {
                                None => {
                                    added_count += 1;
                                    self.unread_agent_steps.insert(step.id.clone());
                                    hydrate_step_output(step, &mut self.step_outputs);
                                }
                                Some(prev) => {
                                    if step.verify != prev.verify {
                                        if let Some(rt) = self.step_outputs.get_mut(&step.id) {
                                            rt.clear_verify();
                                        }
                                    }
                                    if step.last_output != prev.last_output {
                                        hydrate_step_output(step, &mut self.step_outputs);
                                    }
                                    if step.agent_note != prev.agent_note
                                        && step.agent_note.is_some()
                                    {
                                        reply_step = Some(idx + 1);
                                        if idx != self.selected_step {
                                            self.unread_agent_steps.insert(step.id.clone());
                                        }
                                    }
                                }
                            }
                        }
                    }

                    let step_count = disk_guide.steps.len();
                    self.loaded_revision = disk_guide.revision;
                    self.awaiting_agent_since = None;
                    self.guide = Some(disk_guide);
                    if step_count == 0 {
                        self.selected_step = 0;
                    } else if self.selected_step >= step_count {
                        self.selected_step = step_count - 1;
                    }
                    self.clamp_action_index();
                    self.last_sync_at = Some(Instant::now());

                    if let Some(step_num) = reply_step {
                        self.set_toast(
                            format!("CLAUDE REPLIED ON CH {:02}", step_num),
                            ToastKind::Info,
                        );
                    } else if added_count > 0 {
                        self.set_toast(
                            format!(
                                "CLAUDE ADDED {added_count} CHANNEL{}",
                                if added_count == 1 { "" } else { "S" }
                            ),
                            ToastKind::Info,
                        );
                    } else {
                        self.set_toast("UNIT UPDATED BY CLAUDE", ToastKind::Info);
                    }
                }
            }
        }
    }

    fn switch_to_loaded_guide(&mut self, guide: Guide) {
        self.runner.cancel_active();
        self.loaded_revision = guide.revision;
        self.loaded_stamp = self.store.file_stamp(&guide.id);
        self.selected_step = first_unfinished_step(&guide).unwrap_or(0);
        self.selected_action = 0;
        self.deck_scroll = 0;
        self.oled_scroll = 0;
        self.oled_follow = true;
        self.sidebar_scroll = 0;
        self.undo_stack.clear();
        self.unread_agent_steps.clear();
        self.copied_values.clear();
        self.opened_urls.clear();
        self.step_outputs.clear();
        hydrate_guide_outputs(&guide, &mut self.step_outputs);
        self.awaiting_agent_since = None;
        self.started_at = Instant::now();
        self.guide = Some(guide);
        self.seed_demo_copies();
    }

    fn persist_guide(&mut self) {
        if let Some(ref mut guide) = self.guide {
            match self.store.save_guide(guide) {
                Ok(()) => {
                    self.loaded_revision = guide.revision;
                    self.loaded_stamp = self.store.file_stamp(&guide.id);
                }
                Err(e) => {
                    self.set_toast(format!("SAVE FAILED: {e}"), ToastKind::Error);
                }
            }
        }
    }

    fn save_ui_config(&self) {
        let _ = self.store.save_config(&UiConfig {
            theme: Some(self.theme_mode.key().to_string()),
            hw_mode: Some(self.hw_mode.key().to_string()),
        });
    }

    pub fn handle_event(&mut self, event: Event) {
        match event {
            Event::Key(key) => self.handle_key(key),
            Event::Mouse(mouse) => self.handle_mouse(mouse),
            Event::Paste(text) => self.handle_paste(text),
            Event::Resize(_, _) => {}
            _ => {}
        }
    }

    fn handle_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.runner.cancel_active();
            self.should_quit = true;
            return;
        }

        match &self.mode {
            Mode::Normal => self.handle_normal_key(key),
            Mode::OledCompose => self.handle_oled_compose_key(key),
            Mode::ConfirmHandoff(_) => self.handle_confirm_handoff_key(key),
            Mode::InsertInput { .. } => self.handle_insert_key(key),
            Mode::EditNote { .. } => self.handle_note_key(key),
            Mode::CommandPalette { .. } => self.handle_palette_key(key),
            Mode::Search { .. } => self.handle_search_key(key),
            Mode::GuidePicker { .. } => self.handle_picker_key(key),
            Mode::Help => self.handle_help_key(key),
        }
    }

    fn handle_normal_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

        if self.pending_g {
            self.pending_g = false;
            if key.code == KeyCode::Char('g') && !ctrl {
                self.jump_first();
                return;
            }
        }

        if ctrl {
            match key.code {
                KeyCode::Char('d') => {
                    self.scroll_active_pane(self.half_page());
                    return;
                }
                KeyCode::Char('u') => {
                    self.scroll_active_pane(-self.half_page());
                    return;
                }
                KeyCode::Char('p') => {
                    self.open_guide_picker();
                    return;
                }
                KeyCode::Char('x') => {
                    self.cancel_active_run();
                    return;
                }
                _ => {}
            }
        }

        match key.code {
            KeyCode::Char('q') => {
                self.runner.cancel_active();
                self.should_quit = true;
            }
            KeyCode::Char('?') => {
                self.help_scroll = 0;
                self.mode = Mode::Help;
            }
            KeyCode::Esc => {
                if self.runner.is_running() {
                    self.cancel_active_run();
                } else if self.focus == Focus::Oled && self.hw_mode != HwMode::Oled {
                    self.focus = Focus::Deck;
                }
            }
            KeyCode::Tab => self.set_hw_mode(self.hw_mode.next()),
            KeyCode::BackTab => self.set_hw_mode(self.hw_mode.prev()),
            KeyCode::Char('g') => self.pending_g = true,
            KeyCode::Char('G') => self.jump_last(),
            KeyCode::Char('j') | KeyCode::Down => self.move_down(),
            KeyCode::Char('k') | KeyCode::Up => self.move_up(),
            KeyCode::Char('{') => self.move_step_in_visible(-1),
            KeyCode::Char('}') => self.move_step_in_visible(1),
            KeyCode::Char('h') | KeyCode::Left => {
                if !self.zen_mode {
                    self.focus = Focus::Channels;
                } else if self.focus == Focus::Oled && self.hw_mode != HwMode::Oled {
                    self.focus = Focus::Deck;
                }
            }
            KeyCode::Char('l') | KeyCode::Right => {
                if self.hw_mode == HwMode::Oled {
                    self.focus = Focus::Oled;
                } else {
                    self.focus = Focus::Deck;
                    self.clamp_action_index();
                }
            }
            KeyCode::Char('J') | KeyCode::PageDown => self.scroll_active_pane(4),
            KeyCode::Char('K') | KeyCode::PageUp => self.scroll_active_pane(-4),
            KeyCode::Char(' ') => self.toggle_current_done(),
            KeyCode::Enter => match self.focus {
                Focus::Channels => self.toggle_current_done(),
                Focus::Deck => self.activate_selected_item(),
                Focus::Oled => self.focus_oled_composer(),
            },
            KeyCode::Char('s') => self.toggle_current_skipped(),
            KeyCode::Char('b') => self.open_note_modal(true),
            KeyCode::Char('n') => self.open_note_modal(false),
            KeyCode::Char('m') => self.focus_oled_composer(),
            KeyCode::Char(':') => {
                self.mode = Mode::CommandPalette {
                    buffer: String::new(),
                    cursor: 0,
                };
            }
            KeyCode::Char('u') => self.undo_last(),
            KeyCode::Char('o') => self.open_focused_or_first_url(),
            KeyCode::Char('y') => self.copy_focused_or_first_item(),
            KeyCode::Char('Y') => self.copy_full_step(),
            KeyCode::Char('x') => self.run_focused_or_first_command(),
            KeyCode::Char('v') => self.run_step_verify(),
            KeyCode::Char('f') => self.diagnose_current_fault(),
            KeyCode::Char('i') => self.enter_insert_mode(None),
            KeyCode::Char('S') => self.request_handoff(),
            KeyCode::Char('t') => self.cycle_theme(),
            KeyCode::Char('z') => self.toggle_zen_mode(),
            KeyCode::Char('/') => {
                self.mode = Mode::Search {
                    query: String::new(),
                };
            }
            KeyCode::Char('p') => self.open_guide_picker(),
            KeyCode::Char('[') => self.cycle_guide(-1),
            KeyCode::Char(']') => self.cycle_guide(1),
            KeyCode::Char('d') if self.guide.is_none() => self.load_demo_guide(),
            KeyCode::Char(c @ '1'..='9') => {
                let target = (c as u8 - b'0') as usize;
                self.trigger_numbered_action(target);
            }
            _ => {}
        }
    }

    fn handle_oled_compose_key(&mut self, key: KeyEvent) {
        if self.oled_composer.apply_key(key) {
            return;
        }
        match key.code {
            KeyCode::Up => self.scroll_oled(-1),
            KeyCode::Down => self.scroll_oled(1),
            KeyCode::PageUp => self.scroll_oled(-4),
            KeyCode::PageDown => self.scroll_oled(4),
            KeyCode::Esc => {
                self.mode = Mode::Normal;
            }
            KeyCode::Enter => {
                self.submit_oled_composer();
            }
            _ => {}
        }
    }

    fn submit_oled_composer(&mut self) {
        let msg = self.oled_composer.text.trim().to_string();
        if msg.is_empty() {
            self.mode = Mode::Normal;
            self.set_toast("TYPE A MESSAGE FOR CLAUDE FIRST", ToastKind::Info);
            return;
        }
        self.oled_composer.clear();
        self.mode = Mode::Normal;
        self.commit_handoff(Some(msg));
    }

    fn handle_confirm_handoff_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('a') | KeyCode::Enter => self.approve_pending_handoff(),
            KeyCode::Char('d') | KeyCode::Esc => {
                self.mode = Mode::Normal;
                self.set_toast("COMMIT ABORTED", ToastKind::Warn);
            }
            KeyCode::Char('i') => {
                self.mode = Mode::Normal;
                self.jump_to_empty_input();
            }
            _ => {}
        }
    }

    fn approve_pending_handoff(&mut self) {
        let prev = std::mem::replace(&mut self.mode, Mode::Normal);
        if let Mode::ConfirmHandoff(pending) = prev {
            self.commit_handoff(pending.custom_message);
        }
    }

    fn jump_to_empty_input(&mut self) {
        let cur_empty = self
            .current_step()
            .and_then(|s| s.inputs.iter().position(|i| !i.has_value()));
        if let Some(idx) = cur_empty {
            self.enter_insert_mode(Some(idx));
            return;
        }
        let any_empty = self.guide.as_ref().and_then(|g| {
            g.steps.iter().enumerate().find_map(|(si, s)| {
                s.inputs
                    .iter()
                    .position(|i| !i.has_value())
                    .map(|ii| (si, ii))
            })
        });
        if let Some((si, ii)) = any_empty {
            self.select_step(si);
            self.enter_insert_mode(Some(ii));
        } else if self.current_step().is_some_and(|s| !s.inputs.is_empty()) {
            self.enter_insert_mode(Some(0));
        } else {
            self.set_toast("ALL KEYS ALREADY LOADED", ToastKind::Info);
        }
    }

    fn handle_insert_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl && key.code == KeyCode::Char('r') {
            if let Mode::InsertInput { ref mut reveal, .. } = self.mode {
                *reveal = !*reveal;
            }
            return;
        }

        match key.code {
            KeyCode::Esc | KeyCode::Enter => {
                let prev = std::mem::replace(&mut self.mode, Mode::Normal);
                if let Mode::InsertInput {
                    input_idx, buffer, ..
                } = prev
                {
                    self.save_input_value(input_idx, buffer);
                }
            }
            KeyCode::Tab => {
                let prev = std::mem::replace(&mut self.mode, Mode::Normal);
                if let Mode::InsertInput {
                    input_idx, buffer, ..
                } = prev
                {
                    self.save_input_value(input_idx, buffer);
                    let total_inputs = self.current_step().map(|s| s.inputs.len()).unwrap_or(0);
                    if total_inputs > 1 {
                        let next = (input_idx + 1) % total_inputs;
                        self.enter_insert_mode(Some(next));
                    }
                }
            }
            KeyCode::BackTab => {
                let prev = std::mem::replace(&mut self.mode, Mode::Normal);
                if let Mode::InsertInput {
                    input_idx, buffer, ..
                } = prev
                {
                    self.save_input_value(input_idx, buffer);
                    let total_inputs = self.current_step().map(|s| s.inputs.len()).unwrap_or(0);
                    if total_inputs > 1 {
                        let prev_idx = (input_idx + total_inputs - 1) % total_inputs;
                        self.enter_insert_mode(Some(prev_idx));
                    }
                }
            }
            _ => {
                if let Mode::InsertInput {
                    ref mut buffer,
                    ref mut cursor,
                    ..
                } = self.mode
                {
                    apply_line_edit_key(buffer, cursor, key);
                }
            }
        }
    }

    fn handle_note_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => self.mode = Mode::Normal,
            KeyCode::Enter => {
                let prev = std::mem::replace(&mut self.mode, Mode::Normal);
                if let Mode::EditNote {
                    buffer,
                    mark_blocked,
                    ..
                } = prev
                {
                    self.save_note_value(buffer, mark_blocked);
                }
            }
            _ => {
                if let Mode::EditNote {
                    ref mut buffer,
                    ref mut cursor,
                    ..
                } = self.mode
                {
                    apply_line_edit_key(buffer, cursor, key);
                }
            }
        }
    }

    fn handle_palette_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Tab => {
                if let Mode::CommandPalette {
                    ref mut buffer,
                    ref mut cursor,
                } = self.mode
                {
                    if let Some((cmd, _)) = palette_suggestion(buffer) {
                        *buffer = cmd.to_string();
                        *cursor = buffer.len();
                    }
                }
            }
            KeyCode::Esc => self.mode = Mode::Normal,
            KeyCode::Enter => {
                let prev = std::mem::replace(&mut self.mode, Mode::Normal);
                if let Mode::CommandPalette { buffer, .. } = prev {
                    let cmd = buffer.trim().to_string();
                    if !cmd.is_empty() {
                        self.execute_palette_command(&cmd);
                    }
                }
            }
            _ => {
                if let Mode::CommandPalette {
                    ref mut buffer,
                    ref mut cursor,
                } = self.mode
                {
                    apply_line_edit_key(buffer, cursor, key);
                }
            }
        }
    }

    fn handle_help_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl {
            match key.code {
                KeyCode::Char('d') => {
                    self.scroll_help(6);
                    return;
                }
                KeyCode::Char('u') => {
                    self.scroll_help(-6);
                    return;
                }
                _ => {}
            }
        }
        match key.code {
            KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q') | KeyCode::Enter => {
                self.mode = Mode::Normal;
            }
            KeyCode::Char('j') | KeyCode::Down => self.scroll_help(1),
            KeyCode::Char('k') | KeyCode::Up => self.scroll_help(-1),
            KeyCode::PageDown => self.scroll_help(6),
            KeyCode::PageUp => self.scroll_help(-6),
            _ => {}
        }
    }

    fn scroll_help(&mut self, delta: i32) {
        let next = (self.help_scroll as i32 + delta).clamp(0, self.help_max_scroll as i32);
        self.help_scroll = next as u16;
    }

    pub fn execute_palette_command(&mut self, raw: &str) {
        let trimmed = raw.trim().trim_start_matches(':');
        if trimmed.is_empty() {
            return;
        }

        if let Ok(one_based) = trimmed.parse::<usize>() {
            let total = self.guide.as_ref().map(|g| g.steps.len()).unwrap_or(0);
            if one_based >= 1 && one_based <= total {
                self.select_step(one_based - 1);
                self.set_toast(format!("JUMPED TO CH {:02}", one_based), ToastKind::Info);
            } else {
                self.set_toast(
                    format!("CH {one_based} OUT OF RANGE (1–{total})"),
                    ToastKind::Warn,
                );
            }
            return;
        }

        let mut parts = trimmed.splitn(2, char::is_whitespace);
        let cmd = parts.next().unwrap_or("").to_ascii_lowercase();
        let arg = parts.next().map(str::trim).unwrap_or("");

        match cmd.as_str() {
            "q" | "quit" | "wq" | "x" => {
                self.runner.cancel_active();
                self.should_quit = true;
            }
            "deck" => self.set_hw_mode(HwMode::Deck),
            "coop" | "co-op" => self.set_hw_mode(HwMode::Coop),
            "oled" => self.set_hw_mode(HwMode::Oled),
            "mode" => {
                if arg.is_empty() {
                    self.set_hw_mode(self.hw_mode.next());
                } else if let Some(m) = HwMode::from_name(arg) {
                    self.set_hw_mode(m);
                } else {
                    self.set_toast("MODES: DECK, COOP, OLED", ToastKind::Warn);
                }
            }
            "done" | "d" => self.toggle_current_done(),
            "skip" => self.toggle_current_skipped(),
            "undo" | "u" => self.undo_last(),
            "block" | "stuck" => {
                if arg.is_empty() {
                    self.open_note_modal(true);
                } else {
                    self.save_note_value(arg.to_string(), true);
                }
            }
            "note" => {
                if arg.is_empty() {
                    self.open_note_modal(false);
                } else {
                    self.save_note_value(arg.to_string(), false);
                }
            }
            "send" | "msg" | "handoff" => {
                if arg.is_empty() {
                    self.request_handoff();
                } else {
                    self.commit_handoff(Some(arg.to_string()));
                }
            }
            "run" => self.run_focused_or_first_command(),
            "verify" | "check" => self.run_step_verify(),
            "fault" | "diagnose" => self.diagnose_current_fault(),
            "cancel" => self.cancel_active_run(),
            "open" | "o" => self.open_focused_or_first_url(),
            "copy" | "y" => self.copy_focused_or_first_item(),
            "export" => self.export_guide_markdown(),
            "theme" => {
                if arg.is_empty() {
                    self.cycle_theme();
                } else if let Some(mode) = ThemeMode::from_name(arg) {
                    self.apply_theme(mode);
                } else {
                    self.set_toast("FACEPLATES: CHALK, CARBON, PHOSPHOR, ANSI", ToastKind::Warn);
                }
            }
            "zen" | "z" => self.toggle_zen_mode(),
            "guides" | "picker" | "p" => self.open_guide_picker(),
            "demo" => self.load_demo_guide(),
            "help" | "h" => {
                self.help_scroll = 0;
                self.mode = Mode::Help;
            }
            _ => {
                self.set_toast(
                    format!("UNKNOWN COMMAND :{cmd} — TRY :help :theme :mode :verify"),
                    ToastKind::Warn,
                );
            }
        }
    }

    fn handle_search_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl {
            match key.code {
                KeyCode::Char('u') => {
                    if let Mode::Search { ref mut query } = self.mode {
                        query.clear();
                    }
                    self.snap_to_first_visible();
                }
                KeyCode::Char('n') => self.move_step_in_visible(1),
                KeyCode::Char('p') => self.move_step_in_visible(-1),
                _ => {}
            }
            return;
        }
        match key.code {
            KeyCode::Esc | KeyCode::Enter => self.mode = Mode::Normal,
            KeyCode::Down => self.move_step_in_visible(1),
            KeyCode::Up => self.move_step_in_visible(-1),
            KeyCode::Backspace => {
                if let Mode::Search { ref mut query } = self.mode {
                    query.pop();
                }
                self.snap_to_first_visible();
            }
            KeyCode::Char(c) => {
                if let Mode::Search { ref mut query } = self.mode {
                    query.push(c);
                }
                self.snap_to_first_visible();
            }
            _ => {}
        }
    }

    fn handle_picker_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => self.mode = Mode::Normal,
            KeyCode::Char('j') | KeyCode::Down => {
                if let Mode::GuidePicker {
                    ref mut selected,
                    ref guides,
                } = self.mode
                {
                    if !guides.is_empty() {
                        *selected = (*selected + 1).min(guides.len() - 1);
                    }
                }
            }
            KeyCode::Char('k') | KeyCode::Up => {
                if let Mode::GuidePicker {
                    ref mut selected, ..
                } = self.mode
                {
                    *selected = selected.saturating_sub(1);
                }
            }
            KeyCode::Enter => {
                let prev = std::mem::replace(&mut self.mode, Mode::Normal);
                if let Mode::GuidePicker { selected, guides } = prev {
                    if let Some(chosen) = guides.into_iter().nth(selected) {
                        let _ = self.store.set_current(&chosen.id);
                        let title = chosen.title.clone();
                        self.switch_to_loaded_guide(chosen);
                        self.set_toast(format!("LOADED UNIT: {title}"), ToastKind::Info);
                    }
                }
            }
            _ => {}
        }
    }

    fn handle_paste(&mut self, text: String) {
        let clean = text.trim_matches(['\r', '\n']).replace(['\r', '\n'], " ");
        match &mut self.mode {
            Mode::OledCompose => {
                self.oled_composer.insert_str(&clean);
            }
            Mode::InsertInput { buffer, cursor, .. }
            | Mode::EditNote { buffer, cursor, .. }
            | Mode::CommandPalette { buffer, cursor } => {
                let cur = (*cursor).min(buffer.len());
                buffer.insert_str(cur, &clean);
                *cursor = cur + clean.len();
            }
            Mode::Search { query } => {
                query.push_str(&clean);
                self.snap_to_first_visible();
            }
            _ => {}
        }
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) {
        let col = mouse.column;
        let row = mouse.row;

        match mouse.kind {
            MouseEventKind::Moved => {
                self.hover_pos = Some((col, row));
            }
            MouseEventKind::Down(MouseButton::Left) => {
                self.hover_pos = Some((col, row));
                let matched = self
                    .hits
                    .iter()
                    .rev()
                    .find(|h| h.contains(col, row))
                    .map(|h| h.action.clone());

                if matches!(self.mode, Mode::InsertInput { .. }) {
                    let prev = std::mem::replace(&mut self.mode, Mode::Normal);
                    if let Mode::InsertInput {
                        input_idx, buffer, ..
                    } = prev
                    {
                        self.save_input_value(input_idx, buffer);
                    }
                    if let Some(action) = matched {
                        self.dispatch_hit(action);
                    }
                    return;
                }

                if self.mode == Mode::OledCompose {
                    match matched {
                        Some(HitAction::SubmitOledCompose) => self.submit_oled_composer(),
                        Some(HitAction::FocusOledCompose) => {}
                        Some(action) => {
                            self.mode = Mode::Normal;
                            self.dispatch_hit(action);
                        }
                        None => {
                            self.mode = Mode::Normal;
                        }
                    }
                    return;
                }

                if matches!(self.mode, Mode::ConfirmHandoff(_)) {
                    match matched {
                        Some(HitAction::ApproveHandoff) => self.approve_pending_handoff(),
                        Some(HitAction::CancelHandoff) => {
                            self.mode = Mode::Normal;
                            self.set_toast("COMMIT ABORTED", ToastKind::Warn);
                        }
                        Some(HitAction::EditMissingInput) => {
                            self.mode = Mode::Normal;
                            self.jump_to_empty_input();
                        }
                        Some(HitAction::EditInput(idx)) => {
                            self.mode = Mode::Normal;
                            self.enter_insert_mode(Some(idx));
                        }
                        Some(action) => {
                            self.mode = Mode::Normal;
                            self.dispatch_hit(action);
                        }
                        None => {
                            self.mode = Mode::Normal;
                        }
                    }
                    return;
                }

                if matches!(self.mode, Mode::Search { .. } | Mode::CommandPalette { .. }) {
                    self.mode = Mode::Normal;
                    if let Some(action) = matched {
                        self.dispatch_hit(action);
                    }
                    return;
                }

                if let Some(action) = matched {
                    self.dispatch_hit(action);
                }
            }
            MouseEventKind::ScrollDown => self.handle_scroll(col, row, 1),
            MouseEventKind::ScrollUp => self.handle_scroll(col, row, -1),
            _ => {}
        }
    }

    fn handle_scroll(&mut self, col: u16, row: u16, dir: i32) {
        match &mut self.mode {
            Mode::Help => {
                self.scroll_help(dir * 2);
                return;
            }
            Mode::GuidePicker { selected, guides } => {
                if !guides.is_empty() {
                    if dir > 0 {
                        *selected = (*selected + 1).min(guides.len() - 1);
                    } else {
                        *selected = selected.saturating_sub(1);
                    }
                }
                return;
            }
            Mode::EditNote { .. } => {
                return;
            }
            _ => {}
        }

        if rect_contains(self.channels_rect, col, row) {
            let vis_len = self.visible_step_indices().len();
            let cap = self.channels_visible_cards;
            if cap > 0 && vis_len > cap {
                let max_sb = vis_len.saturating_sub(cap) as u16;
                let next = (self.sidebar_scroll as i32 + dir).clamp(0, max_sb as i32) as u16;
                self.sidebar_scroll = next;
            } else {
                self.move_step_in_visible(dir as isize);
            }
        } else if rect_contains(self.oled_rect, col, row) {
            self.scroll_oled(dir * 3);
        } else if rect_contains(self.deck_rect, col, row) {
            self.scroll_deck(dir * 3);
        } else if self.hw_mode == HwMode::Oled {
            self.scroll_oled(dir * 3);
        } else {
            self.scroll_deck(dir * 3);
        }
    }

    pub fn dispatch_hit(&mut self, action: HitAction) {
        match action {
            HitAction::Noop => {}
            HitAction::SelectStep(idx) => {
                self.select_step(idx);
                if !self.zen_mode {
                    self.focus = Focus::Channels;
                }
            }
            HitAction::StepPrev => self.move_step_in_visible(-1),
            HitAction::StepNext => self.move_step_in_visible(1),
            HitAction::FocusChannels => {
                if !self.zen_mode {
                    self.focus = Focus::Channels;
                }
            }
            HitAction::FocusDeck => self.focus = Focus::Deck,
            HitAction::FocusOled => self.focus = Focus::Oled,
            HitAction::SetHwMode(m) => self.set_hw_mode(m),
            HitAction::OpenUrl { label, url } => self.trigger_open_url(&label, &url),
            HitAction::CopyText { label, text } => self.trigger_copy(&label, &text),
            HitAction::RunBlock {
                block_idx,
                label,
                command,
            } => self.start_block_run(block_idx, &label, &command),
            HitAction::RunVerify => self.run_step_verify(),
            HitAction::CancelRun => self.cancel_active_run(),
            HitAction::DiagnoseFault => self.diagnose_current_fault(),
            HitAction::EditInput(idx) => self.enter_insert_mode(Some(idx)),
            HitAction::ToggleDone => self.toggle_current_done(),
            HitAction::OpenBlockerNote => self.open_note_modal(true),
            HitAction::OpenNote => self.open_note_modal(false),
            HitAction::FocusOledCompose => self.focus_oled_composer(),
            HitAction::SubmitOledCompose => self.submit_oled_composer(),
            HitAction::RequestHandoff => self.request_handoff(),
            HitAction::ApproveHandoff => self.approve_pending_handoff(),
            HitAction::CancelHandoff => {
                self.mode = Mode::Normal;
                self.set_toast("COMMIT ABORTED", ToastKind::Warn);
            }
            HitAction::EditMissingInput => {
                self.mode = Mode::Normal;
                self.jump_to_empty_input();
            }
            HitAction::CycleTheme => self.cycle_theme(),
            HitAction::ToggleHelp => {
                if self.mode == Mode::Help {
                    self.mode = Mode::Normal;
                } else {
                    self.help_scroll = 0;
                    self.mode = Mode::Help;
                }
            }
            HitAction::OpenGuidePicker => self.open_guide_picker(),
            HitAction::SelectPickerGuide(idx) => {
                let prev = std::mem::replace(&mut self.mode, Mode::Normal);
                if let Mode::GuidePicker { guides, .. } = prev {
                    if let Some(chosen) = guides.into_iter().nth(idx) {
                        let _ = self.store.set_current(&chosen.id);
                        let title = chosen.title.clone();
                        self.switch_to_loaded_guide(chosen);
                        self.set_toast(format!("LOADED UNIT: {title}"), ToastKind::Info);
                    }
                }
            }
            HitAction::CloseModal => self.mode = Mode::Normal,
            HitAction::LoadDemo => self.load_demo_guide(),
        }
    }

    pub fn set_hw_mode(&mut self, mode: HwMode) {
        self.hw_mode = mode;
        match mode {
            HwMode::Deck => {
                if self.focus == Focus::Oled {
                    self.focus = Focus::Deck;
                }
            }
            HwMode::Coop => {
                if self.zen_mode && self.focus == Focus::Channels {
                    self.focus = Focus::Deck;
                }
            }
            HwMode::Oled => {
                if self.focus == Focus::Deck || self.zen_mode {
                    self.focus = Focus::Oled;
                }
            }
        }
        self.save_ui_config();
        self.set_toast(
            format!("MODE: {}", mode.label().to_uppercase()),
            ToastKind::Info,
        );
    }

    fn focus_oled_composer(&mut self) {
        if self.guide.is_none() {
            self.set_toast("NO ACTIVE GUIDE", ToastKind::Warn);
            return;
        }
        if self.hw_mode == HwMode::Deck {
            self.hw_mode = HwMode::Coop;
        }
        self.focus = Focus::Oled;
        self.oled_follow = true;
        self.mode = Mode::OledCompose;
    }

    fn select_step(&mut self, idx: usize) {
        let len = self.guide.as_ref().map(|g| g.steps.len()).unwrap_or(0);
        if idx < len {
            if let Some(step_id) = self
                .guide
                .as_ref()
                .and_then(|g| g.steps.get(idx))
                .map(|s| s.id.clone())
            {
                self.unread_agent_steps.remove(&step_id);
            }
            if idx != self.selected_step {
                self.selected_step = idx;
                self.selected_action = 0;
                self.deck_scroll = 0;
            }
            self.ensure_selected_channel_visible();
        }
    }

    pub fn ensure_selected_channel_visible(&mut self) {
        let vis = self.visible_step_indices();
        if vis.is_empty() {
            self.sidebar_scroll = 0;
            return;
        }
        let max_cards = self.channels_visible_cards.max(1);
        let vis_pos = vis
            .iter()
            .position(|&i| i == self.selected_step)
            .unwrap_or(0);
        if (vis_pos as u16) < self.sidebar_scroll {
            self.sidebar_scroll = vis_pos as u16;
        } else if vis_pos >= (self.sidebar_scroll as usize) + max_cards {
            self.sidebar_scroll = vis_pos.saturating_sub(max_cards.saturating_sub(1)) as u16;
        }
        let max_scroll = vis.len().saturating_sub(max_cards) as u16;
        if self.sidebar_scroll > max_scroll {
            self.sidebar_scroll = max_scroll;
        }
    }

    fn move_down(&mut self) {
        match self.focus {
            Focus::Channels => self.move_step_in_visible(1),
            Focus::Deck => {
                let count = self.current_action_items().len();
                if count > 0 && self.selected_action + 1 < count {
                    self.selected_action += 1;
                    self.ensure_selected_action_visible();
                } else {
                    self.scroll_deck(2);
                }
            }
            Focus::Oled => self.scroll_oled(2),
        }
    }

    fn move_up(&mut self) {
        match self.focus {
            Focus::Channels => self.move_step_in_visible(-1),
            Focus::Deck => {
                if self.selected_action > 0 {
                    self.selected_action -= 1;
                    self.ensure_selected_action_visible();
                } else {
                    self.scroll_deck(-2);
                }
            }
            Focus::Oled => self.scroll_oled(-2),
        }
    }

    fn jump_first(&mut self) {
        match self.focus {
            Focus::Channels => {
                if let Some(&first) = self.visible_step_indices().first() {
                    self.select_step(first);
                }
            }
            Focus::Deck => {
                self.selected_action = 0;
                self.deck_scroll = 0;
            }
            Focus::Oled => {
                self.oled_scroll = 0;
                self.oled_follow = self.oled_max_scroll == 0;
            }
        }
    }

    fn jump_last(&mut self) {
        match self.focus {
            Focus::Channels => {
                if let Some(&last) = self.visible_step_indices().last() {
                    self.select_step(last);
                }
            }
            Focus::Deck => {
                let count = self.current_action_items().len();
                if count > 0 {
                    self.selected_action = count - 1;
                }
                self.deck_scroll = self.deck_max_scroll;
            }
            Focus::Oled => {
                self.oled_scroll = self.oled_max_scroll;
                self.oled_follow = true;
            }
        }
    }

    fn move_step_in_visible(&mut self, delta: isize) {
        let vis = self.visible_step_indices();
        if vis.is_empty() {
            return;
        }
        let pos = vis
            .iter()
            .position(|&i| i == self.selected_step)
            .unwrap_or(0) as isize;
        let next_pos = (pos + delta).clamp(0, (vis.len() - 1) as isize) as usize;
        self.select_step(vis[next_pos]);
    }

    fn snap_to_first_visible(&mut self) {
        let vis = self.visible_step_indices();
        if !vis.is_empty() && !vis.contains(&self.selected_step) {
            self.select_step(vis[0]);
        }
    }

    fn half_page(&self) -> i32 {
        let h = match self.focus {
            Focus::Oled => self.oled_viewport_h,
            _ => self.deck_viewport_h,
        };
        (h / 2).max(3) as i32
    }

    fn scroll_active_pane(&mut self, delta: i32) {
        if self.focus == Focus::Oled || self.hw_mode == HwMode::Oled {
            self.scroll_oled(delta);
        } else {
            self.scroll_deck(delta);
        }
    }

    fn scroll_deck(&mut self, delta: i32) {
        let next = (self.deck_scroll as i32 + delta).clamp(0, self.deck_max_scroll as i32);
        self.deck_scroll = next as u16;
    }

    fn scroll_oled(&mut self, delta: i32) {
        let next = (self.oled_scroll as i32 + delta).clamp(0, self.oled_max_scroll as i32) as u16;
        self.oled_scroll = next;
        self.oled_follow = next >= self.oled_max_scroll;
    }

    fn ensure_selected_action_visible(&mut self) {
        let Some(&(start, end)) = self.action_line_ranges.get(self.selected_action) else {
            return;
        };
        let top = self.deck_scroll;
        let bottom = self.deck_scroll.saturating_add(self.deck_viewport_h);
        if start < top {
            self.deck_scroll = start;
        } else if end > bottom && self.deck_viewport_h > 0 {
            self.deck_scroll = end
                .saturating_sub(self.deck_viewport_h)
                .min(self.deck_max_scroll);
        }
    }

    fn clamp_action_index(&mut self) {
        let count = self.current_action_items().len();
        if count == 0 {
            self.selected_action = 0;
        } else if self.selected_action >= count {
            self.selected_action = count - 1;
        }
    }

    fn cycle_theme(&mut self) {
        let next = self.theme_mode.next();
        self.apply_theme(next);
    }

    fn apply_theme(&mut self, mode: ThemeMode) {
        let resolved = if mode == ThemeMode::Auto {
            ThemeMode::resolve(None, None)
        } else {
            mode
        };
        self.theme_mode = resolved;
        self.theme = Theme::from_mode(resolved);
        self.save_ui_config();
        self.set_toast(
            format!("FACEPLATE: {}", resolved.plate_name()),
            ToastKind::Info,
        );
    }

    fn toggle_zen_mode(&mut self) {
        self.zen_mode = !self.zen_mode;
        if self.zen_mode {
            self.focus = if self.hw_mode == HwMode::Oled {
                Focus::Oled
            } else {
                Focus::Deck
            };
            self.set_toast("ZEN MODE — [Z] RESTORES PATCHBAY", ToastKind::Info);
        } else {
            self.set_toast("PATCHBAY RESTORED", ToastKind::Info);
        }
    }

    fn toggle_current_done(&mut self) {
        let Some(ref mut guide) = self.guide else {
            return;
        };
        let Some(step) = guide.steps.get_mut(self.selected_step) else {
            return;
        };
        let prev = step.status;
        self.undo_stack.push((self.selected_step, prev));

        let next_status = if prev == StepStatus::Done {
            StepStatus::Pending
        } else {
            StepStatus::Done
        };
        step.status = next_status;
        let step_num = self.selected_step + 1;
        let step_id = step.id.clone();

        let all_done = guide.all_finished();
        if all_done {
            let next_seq = guide.handoff.as_ref().map(|h| h.sequence + 1).unwrap_or(1);
            guide.handoff = Some(HandoffEvent {
                sequence: next_seq,
                reason: HandoffReason::Completed,
                step_id: Some(step_id.clone()),
                message: Some("All steps completed".to_string()),
                timestamp: utc_now_iso(),
            });
            guide.push_message(
                OledRole::Sys,
                Some(step_id),
                format!("ALL {} CHANNELS COMPLETE", guide.steps.len()),
            );
        }

        self.persist_guide();

        if all_done {
            self.set_toast(
                "ALL CHANNELS COMPLETE — PRESS [S] TO HAND OFF TO CLAUDE",
                ToastKind::Success,
            );
        } else if next_status == StepStatus::Done {
            self.set_toast(format!("CH {:02} COMPLETE", step_num), ToastKind::Success);
        } else {
            self.set_toast(format!("CH {:02} REOPENED", step_num), ToastKind::Info);
        }
    }

    fn toggle_current_skipped(&mut self) {
        let Some(ref mut guide) = self.guide else {
            return;
        };
        let Some(step) = guide.steps.get_mut(self.selected_step) else {
            return;
        };
        let prev = step.status;
        self.undo_stack.push((self.selected_step, prev));

        let next_status = if prev == StepStatus::Skipped {
            StepStatus::Pending
        } else {
            StepStatus::Skipped
        };
        step.status = next_status;
        let step_num = self.selected_step + 1;

        self.persist_guide();

        self.set_toast(
            if next_status == StepStatus::Skipped {
                format!("CH {:02} SKIPPED", step_num)
            } else {
                format!("CH {:02} REOPENED", step_num)
            },
            ToastKind::Info,
        );
    }

    fn undo_last(&mut self) {
        let Some((idx, prev_status)) = self.undo_stack.pop() else {
            self.set_toast("NOTHING TO UNDO", ToastKind::Warn);
            return;
        };
        let Some(ref mut guide) = self.guide else {
            return;
        };
        if let Some(step) = guide.steps.get_mut(idx) {
            step.status = prev_status;
            self.persist_guide();
            self.set_toast(
                format!(
                    "CH {:02} RESTORED TO {}",
                    idx + 1,
                    prev_status.to_string().to_uppercase()
                ),
                ToastKind::Info,
            );
        }
    }

    fn open_note_modal(&mut self, mark_blocked: bool) {
        let Some(step) = self.current_step() else {
            return;
        };
        let existing = step.note.clone().unwrap_or_default();
        let cursor = existing.len();
        self.mode = Mode::EditNote {
            buffer: existing,
            cursor,
            mark_blocked,
        };
    }

    fn save_note_value(&mut self, buffer: String, mark_blocked: bool) {
        let trimmed = buffer.trim().to_string();
        let Some(ref mut guide) = self.guide else {
            return;
        };
        let Some(step) = guide.steps.get_mut(self.selected_step) else {
            return;
        };

        step.note = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.clone())
        };

        if mark_blocked {
            self.undo_stack.push((self.selected_step, step.status));
            step.status = StepStatus::Blocked;
            let next_seq = guide.handoff.as_ref().map(|h| h.sequence + 1).unwrap_or(1);
            let step_id = step.id.clone();
            let reason_text = if trimmed.is_empty() {
                "Step marked blocked".to_string()
            } else {
                trimmed
            };
            guide.handoff = Some(HandoffEvent {
                sequence: next_seq,
                reason: HandoffReason::Blocked,
                step_id: Some(step_id.clone()),
                message: Some(reason_text.clone()),
                timestamp: utc_now_iso(),
            });
            guide.push_message(
                OledRole::User,
                Some(step_id),
                format!(
                    "Blocked on step {:02}: {reason_text}",
                    self.selected_step + 1
                ),
            );
            if self.hw_mode == HwMode::Deck {
                self.hw_mode = HwMode::Coop;
            }
            self.awaiting_agent_since = Some(Instant::now());
            self.oled_follow = true;
            self.persist_guide();
            self.set_toast("BLOCKED LED LIT — CLAUDE ALERTED", ToastKind::Warn);
        } else {
            self.persist_guide();
            self.set_toast("NOTE STORED", ToastKind::Success);
        }
    }

    fn enter_insert_mode(&mut self, explicit_idx: Option<usize>) {
        let Some(step) = self.current_step() else {
            return;
        };
        if step.inputs.is_empty() {
            self.set_toast(
                "NO KEY INPUTS ON THIS CHANNEL — [N] NOTE  [M] MESSAGE CLAUDE",
                ToastKind::Info,
            );
            return;
        }
        let target_idx = explicit_idx.unwrap_or_else(|| {
            if let Some(ActionItem::Input { input_idx, .. }) =
                self.current_action_items().get(self.selected_action)
            {
                return *input_idx;
            }
            step.inputs.iter().position(|i| !i.has_value()).unwrap_or(0)
        });
        if let Some(field) = step.inputs.get(target_idx) {
            let buf = field.value.clone().unwrap_or_default();
            let cursor = buf.len();
            self.mode = Mode::InsertInput {
                input_idx: target_idx,
                buffer: buf,
                cursor,
                reveal: false,
            };
        }
    }

    fn save_input_value(&mut self, input_idx: usize, buffer: String) {
        let Some(ref mut guide) = self.guide else {
            return;
        };
        let Some(step) = guide.steps.get_mut(self.selected_step) else {
            return;
        };
        let Some(field) = step.inputs.get_mut(input_idx) else {
            return;
        };
        let label = field.display_label().to_string();
        field.value = if buffer.is_empty() {
            None
        } else {
            Some(buffer)
        };
        let all_filled = step.inputs.iter().all(|i| i.has_value());
        let target = step
            .target
            .clone()
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| "VALUES".to_string());
        self.persist_guide();
        if all_filled {
            self.set_toast(
                format!("KEYS LOADED — PRESS [S] TO COMMIT {target}"),
                ToastKind::Success,
            );
        } else {
            self.set_toast(
                format!("{} STORED", label.to_uppercase()),
                ToastKind::Success,
            );
        }
    }

    fn activate_selected_item(&mut self) {
        let items = self.current_action_items();
        let Some(item) = items.get(self.selected_action).cloned() else {
            self.toggle_current_done();
            return;
        };
        self.execute_action_item(item);
    }

    fn trigger_numbered_action(&mut self, num: usize) {
        let items = self.current_action_items();
        if let Some((idx, item)) = items.iter().enumerate().find(|(_, it)| it.num() == num) {
            self.selected_action = idx;
            let item = item.clone();
            self.execute_action_item(item);
        }
    }

    fn execute_action_item(&mut self, item: ActionItem) {
        match item {
            ActionItem::Url { label, url, .. } => {
                let name = label.unwrap_or_else(|| "URL".to_string());
                self.trigger_open_url(&name, &url);
            }
            ActionItem::Field { label, value, .. } => self.trigger_copy(&label, &value),
            ActionItem::Input { input_idx, .. } => self.enter_insert_mode(Some(input_idx)),
            ActionItem::CopyBlock {
                block_idx,
                kind,
                label,
                content,
                ..
            } => {
                let name = label.unwrap_or_else(|| kind.label().to_string());
                if kind == CopyKind::Command {
                    self.start_block_run(block_idx, &name, &content);
                } else {
                    self.trigger_copy(&name, &content);
                }
            }
            ActionItem::Verify { .. } => self.run_step_verify(),
        }
    }

    fn run_focused_or_first_command(&mut self) {
        let items = self.current_action_items();
        if let Some(ActionItem::CopyBlock {
            block_idx,
            kind: CopyKind::Command,
            label,
            content,
            ..
        }) = items.get(self.selected_action)
        {
            let lbl = label.clone().unwrap_or_else(|| "Command".to_string());
            let cmd = content.clone();
            self.start_block_run(*block_idx, &lbl, &cmd);
            return;
        }
        for item in items {
            if let ActionItem::CopyBlock {
                block_idx,
                kind: CopyKind::Command,
                label,
                content,
                ..
            } = item
            {
                let lbl = label.unwrap_or_else(|| "Command".to_string());
                self.start_block_run(block_idx, &lbl, &content);
                return;
            }
        }
        if self
            .current_step()
            .and_then(|s| s.verify.as_ref())
            .is_some()
        {
            self.run_step_verify();
            return;
        }
        self.set_toast("NO EXEC ON THIS CHANNEL", ToastKind::Warn);
    }

    fn run_step_verify(&mut self) {
        let Some((step_id, verify_cmd)) = self
            .current_step()
            .and_then(|s| s.verify.clone().map(|v| (s.id.clone(), v)))
        else {
            self.set_toast(
                "NO VERIFY UNIT ON THIS CHANNEL — [X] TO EXEC",
                ToastKind::Info,
            );
            return;
        };
        let cwd = self.guide.as_ref().and_then(|g| g.cwd.clone());
        let target = RunTarget {
            step_id,
            kind: RunKind::Verify,
            command: verify_cmd,
        };
        if self.runner.start(target, cwd, 15).is_some() {
            self.set_toast("VERIFY RUNNING… [ESC] TO CANCEL", ToastKind::Info);
        } else {
            self.set_toast("EXEC BUSY — [ESC] TO CANCEL", ToastKind::Warn);
        }
    }

    fn start_block_run(&mut self, block_idx: usize, label: &str, command: &str) {
        let Some(step_id) = self.current_step().map(|s| s.id.clone()) else {
            return;
        };
        let cwd = self.guide.as_ref().and_then(|g| g.cwd.clone());
        let target = RunTarget {
            step_id,
            kind: RunKind::Block {
                block_idx,
                label: label.to_string(),
            },
            command: command.to_string(),
        };
        if self.runner.start(target, cwd, 15).is_some() {
            self.set_toast(
                format!("EXEC {}… [ESC] TO CANCEL", label.to_uppercase()),
                ToastKind::Info,
            );
        } else {
            self.set_toast("EXEC BUSY — [ESC] TO CANCEL", ToastKind::Warn);
        }
    }

    fn cancel_active_run(&mut self) {
        if self.runner.cancel_active() {
            self.set_toast("CANCELLING EXEC…", ToastKind::Warn);
        } else {
            self.set_toast("NO EXEC RUNNING", ToastKind::Info);
        }
    }

    fn diagnose_current_fault(&mut self) {
        let Some(step) = self.current_step().cloned() else {
            return;
        };
        let failed = latest_failed_output(&step, self.step_outputs.get(&step.id)).cloned();

        let Some(res) = failed else {
            let other_fault = self.guide.as_ref().and_then(|g| {
                g.steps.iter().enumerate().find_map(|(idx, s)| {
                    (idx != self.selected_step
                        && step_fault_code(s, self.step_outputs.get(&s.id)).is_some())
                    .then_some(idx + 1)
                })
            });
            if let Some(other_num) = other_fault {
                self.set_toast(
                    format!(
                        "NO FAULT ON CH {:02} (FAULT LIT ON CH {:02})",
                        self.selected_step + 1,
                        other_num
                    ),
                    ToastKind::Info,
                );
            } else {
                self.set_toast("NO FAULT ON THIS CHANNEL", ToastKind::Info);
            }
            return;
        };

        if self.hw_mode == HwMode::Deck {
            self.hw_mode = HwMode::Coop;
        }
        let snippet = first_output_snippet(&res);
        let msg = if snippet.is_empty() {
            format!(
                "DIAGNOSE CH {:02} ({}) EXIT {}: {}",
                self.selected_step + 1,
                step.title,
                res.exit_code,
                truncate_mid(&res.command, 60)
            )
        } else {
            format!(
                "DIAGNOSE CH {:02} ({}) EXIT {}: {} // {}",
                self.selected_step + 1,
                step.title,
                res.exit_code,
                truncate_mid(&res.command, 60),
                truncate_display(&snippet, 120)
            )
        };
        // Claude gets the full diagnostics; the OLED log shows the terse hardware echo.
        let echo = format!(
            "DIAGNOSE CH {:02} EXIT {}",
            self.selected_step + 1,
            res.exit_code
        );
        self.commit_handoff_with_reason(Some(msg), Some(HandoffReason::Blocked), Some(echo));
        self.set_toast("FAULT DIAGNOSTICS SENT TO CLAUDE", ToastKind::Info);
    }

    fn open_focused_or_first_url(&mut self) {
        let items = self.current_action_items();
        if let Some(ActionItem::Url { label, url, .. }) = items.get(self.selected_action) {
            let lbl = label.clone().unwrap_or_else(|| "URL".to_string());
            let u = url.clone();
            self.trigger_open_url(&lbl, &u);
            return;
        }
        if let Some(step) = self.current_step() {
            if let Some(first) = step.urls.first() {
                let lbl = first.display_label().to_string();
                let u = first.url.clone();
                self.trigger_open_url(&lbl, &u);
                return;
            }
        }
        self.set_toast("NO URL ON THIS CHANNEL", ToastKind::Warn);
    }

    fn copy_focused_or_first_item(&mut self) {
        let items = self.current_action_items();
        if let Some(item) = items.get(self.selected_action).cloned() {
            match item {
                ActionItem::Url { label, url, .. } => {
                    self.trigger_copy(label.as_deref().unwrap_or("URL"), &url);
                    return;
                }
                ActionItem::Field { label, value, .. } => {
                    self.trigger_copy(&label, &value);
                    return;
                }
                ActionItem::CopyBlock {
                    kind,
                    label,
                    content,
                    ..
                } => {
                    self.trigger_copy(label.as_deref().unwrap_or(kind.label()), &content);
                    return;
                }
                ActionItem::Verify { command, .. } => {
                    self.trigger_copy("Verify command", &command);
                    return;
                }
                ActionItem::Input { .. } => {}
            }
        }
        for item in items {
            match item {
                ActionItem::Field { label, value, .. } => {
                    self.trigger_copy(&label, &value);
                    return;
                }
                ActionItem::CopyBlock {
                    kind,
                    label,
                    content,
                    ..
                } => {
                    self.trigger_copy(label.as_deref().unwrap_or(kind.label()), &content);
                    return;
                }
                ActionItem::Url { label, url, .. } => {
                    self.trigger_copy(label.as_deref().unwrap_or("URL"), &url);
                    return;
                }
                ActionItem::Verify { command, .. } => {
                    self.trigger_copy("Verify command", &command);
                    return;
                }
                ActionItem::Input { .. } => {}
            }
        }
        self.set_toast("NOTHING TO COPY ON THIS CHANNEL", ToastKind::Warn);
    }

    fn copy_full_step(&mut self) {
        let Some(step) = self.current_step() else {
            return;
        };
        let text = step.format_plain(self.selected_step);
        self.trigger_copy(&format!("Step {:02}", self.selected_step + 1), &text);
    }

    fn export_guide_markdown(&mut self) {
        let Some(ref guide) = self.guide else {
            self.set_toast("NO ACTIVE GUIDE TO EXPORT", ToastKind::Warn);
            return;
        };
        let md = guide.format_export_markdown();
        self.trigger_copy("Full guide Markdown", &md);
    }

    fn trigger_open_url(&mut self, label: &str, url: &str) {
        let step_id = self.current_step().map(|s| s.id.clone());
        match open_url(url) {
            Ok(()) => {
                if let Some(sid) = step_id {
                    self.opened_urls.insert((sid, url.to_string()));
                }
                self.set_toast(format!("OPENED {}", label.to_uppercase()), ToastKind::Info);
            }
            Err(e) => self.set_toast(format!("{e} — [Y] TO COPY URL"), ToastKind::Error),
        }
    }

    fn trigger_copy(&mut self, label: &str, text: &str) {
        let step_id = self.current_step().map(|s| s.id.clone());
        match copy_to_clipboard(text) {
            Ok(method) => {
                if let Some(sid) = step_id {
                    self.copied_values.insert((sid, text.to_string()));
                }
                self.copied_flash = Some((text.to_string(), Instant::now()));
                let toast = if method == "osc52" {
                    format!("COPIED {} (OSC 52)", label.to_uppercase())
                } else {
                    format!("COPIED {}", label.to_uppercase())
                };
                self.set_toast(toast, ToastKind::Success);
            }
            Err(e) => self.set_toast(e, ToastKind::Error),
        }
    }

    fn request_handoff(&mut self) {
        let Some(ref guide) = self.guide else {
            self.set_toast("NO ACTIVE GUIDE", ToastKind::Warn);
            return;
        };

        let mut preview_lines = Vec::new();
        let mut missing_inputs_count = 0usize;
        let mut targets: Vec<String> = Vec::new();
        for step in &guide.steps {
            let mut step_has_value = false;
            for inp in &step.inputs {
                if let Some(val) = inp.value.as_deref().filter(|v| !v.trim().is_empty()) {
                    let shown = if inp.secret {
                        "••••••••••••".to_string()
                    } else {
                        val.to_string()
                    };
                    preview_lines.push(format!("+ {}={shown}", inp.key));
                    step_has_value = true;
                } else {
                    missing_inputs_count += 1;
                }
            }
            if step_has_value {
                let target = step
                    .target
                    .as_deref()
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .unwrap_or("Claude")
                    .to_string();
                if !targets.contains(&target) {
                    targets.push(target);
                }
            }
        }

        if !preview_lines.is_empty() {
            if self.hw_mode == HwMode::Deck {
                self.hw_mode = HwMode::Coop;
            }
            self.oled_follow = true;
            let step_id = guide.steps.get(self.selected_step).map(|s| s.id.clone());
            let target_label = if targets.len() == 1 {
                targets.remove(0)
            } else {
                "Claude".to_string()
            };
            self.mode = Mode::ConfirmHandoff(PendingHandoff {
                step_id,
                target_label,
                preview_lines,
                missing_inputs_count,
                custom_message: None,
            });
            return;
        }

        self.commit_handoff(None);
    }

    fn commit_handoff(&mut self, custom_message: Option<String>) {
        self.commit_handoff_with_reason(custom_message, None, None);
    }

    /// Records a handoff for Claude. `oled_echo`, when set, replaces the custom message in the
    /// OLED log (Claude still receives the full custom message).
    fn commit_handoff_with_reason(
        &mut self,
        custom_message: Option<String>,
        reason_override: Option<HandoffReason>,
        oled_echo: Option<String>,
    ) {
        let Some(ref mut guide) = self.guide else {
            self.set_toast("NO ACTIVE GUIDE", ToastKind::Warn);
            return;
        };
        let (done, total) = guide.progress();
        let filled_inputs: usize = guide
            .steps
            .iter()
            .flat_map(|s| s.inputs.iter())
            .filter(|i| i.has_value())
            .count();
        let reason = reason_override.unwrap_or_else(|| {
            if custom_message.is_some() {
                HandoffReason::Ping
            } else if guide.all_finished() {
                HandoffReason::Completed
            } else if guide.any_blocked() {
                HandoffReason::Blocked
            } else {
                HandoffReason::Ping
            }
        });
        let next_seq = guide.handoff.as_ref().map(|h| h.sequence + 1).unwrap_or(1);
        let step_id = guide.steps.get(self.selected_step).map(|s| s.id.clone());
        let has_custom = custom_message.is_some();

        let handoff_text = custom_message.clone().unwrap_or_else(|| {
            if filled_inputs > 0 {
                format!("Progress {done}/{total} with {filled_inputs} input(s) sent from TUI")
            } else {
                format!("Progress {done}/{total} sent from TUI")
            }
        });

        guide.handoff = Some(HandoffEvent {
            sequence: next_seq,
            reason,
            step_id: step_id.clone(),
            message: Some(handoff_text),
            timestamp: utc_now_iso(),
        });

        if let Some(msg) = custom_message {
            guide.push_message(OledRole::User, step_id, oled_echo.unwrap_or(msg));
        } else if filled_inputs > 0 {
            let plural = if filled_inputs == 1 { "" } else { "S" };
            let text = match staged_target(guide) {
                Some(target) => format!(
                    "COMMIT OK // SENT {filled_inputs} VALUE{plural} FOR {target} TO CLAUDE"
                ),
                None => format!(
                    "COMMIT OK // SENT {filled_inputs} VALUE{plural} + PROGRESS {done}/{total} TO CLAUDE"
                ),
            };
            guide.push_message(OledRole::Sys, step_id, text);
        } else {
            guide.push_message(
                OledRole::Sys,
                step_id,
                format!("TX OK // PROGRESS {done}/{total} SENT TO CLAUDE"),
            );
        }

        self.awaiting_agent_since = Some(Instant::now());
        self.oled_follow = true;
        self.persist_guide();

        if has_custom {
            self.set_toast("TX OK — MESSAGE SENT TO CLAUDE", ToastKind::Success);
        } else if filled_inputs > 0 {
            self.set_toast("COMMIT OK — VALUES SENT TO CLAUDE", ToastKind::Success);
        } else {
            self.set_toast(
                format!("TX OK — PROGRESS {done}/{total} SENT TO CLAUDE"),
                ToastKind::Success,
            );
        }
    }

    fn open_guide_picker(&mut self) {
        let guides = self.store.list_guides().unwrap_or_default();
        let active_id = self.guide.as_ref().map(|g| g.id.as_str());
        let selected = active_id
            .and_then(|id| guides.iter().position(|g| g.id == id))
            .unwrap_or(0);
        self.mode = Mode::GuidePicker { selected, guides };
    }

    fn cycle_guide(&mut self, delta: isize) {
        let guides = self.store.list_guides().unwrap_or_default();
        if guides.len() <= 1 {
            self.set_toast("NO OTHER GUIDES LOADED", ToastKind::Info);
            return;
        }
        let cur = self
            .guide
            .as_ref()
            .and_then(|g| guides.iter().position(|x| x.id == g.id))
            .unwrap_or(0) as isize;
        let len = guides.len() as isize;
        let next = ((cur + delta).rem_euclid(len)) as usize;
        let chosen = guides[next].clone();
        let _ = self.store.set_current(&chosen.id);
        let title = chosen.title.clone();
        self.switch_to_loaded_guide(chosen);
        self.set_toast(format!("LOADED UNIT: {title}"), ToastKind::Info);
    }

    fn load_demo_guide(&mut self) {
        let mut guide = demo_guide();
        if let Err(e) = self.store.save_new_or_replace(&mut guide) {
            self.set_toast(format!("DEMO SAVE FAILED: {e}"), ToastKind::Error);
            return;
        }
        let _ = self.store.set_current(&guide.id);
        self.switch_to_loaded_guide(guide);
        self.set_toast("DEMO UNIT LOADED", ToastKind::Success);
    }
}

pub fn palette_suggestion(buffer: &str) -> Option<(&'static str, &'static str)> {
    let q = buffer.trim().to_ascii_lowercase();
    if q.is_empty() {
        return None;
    }
    let head = q.split_whitespace().next().unwrap_or("");
    PALETTE_COMMANDS
        .iter()
        .copied()
        .find(|(name, _)| name.starts_with(head))
}

fn hydrate_guide_outputs(guide: &Guide, map: &mut HashMap<String, StepRuntimeOutputs>) {
    for step in &guide.steps {
        hydrate_step_output(step, map);
    }
}

fn hydrate_step_output(step: &Step, map: &mut HashMap<String, StepRuntimeOutputs>) {
    let Some(ref out) = step.last_output else {
        return;
    };
    let rt = map.entry(step.id.clone()).or_default();
    if step.verify.as_deref() == Some(out.command.as_str()) {
        rt.record_verify(out.clone());
    } else if let Some(bi) = step.items.iter().position(|i| i.content == out.command) {
        rt.record_block(bi, out.clone());
    } else {
        rt.latest_run = Some(out.clone());
        rt.latest_is_verify = false;
    }
}

/// The single file target (e.g. `.env.local`) that every step with filled inputs writes to.
fn staged_target(guide: &Guide) -> Option<String> {
    let mut targets: Vec<&str> = Vec::new();
    for step in &guide.steps {
        if step.inputs.iter().any(|i| i.has_value()) {
            let t = step
                .target
                .as_deref()
                .map(str::trim)
                .filter(|t| !t.is_empty())?;
            if !targets.contains(&t) {
                targets.push(t);
            }
        }
    }
    if targets.len() == 1 {
        Some(targets[0].to_string())
    } else {
        None
    }
}

fn first_output_snippet(res: &CommandResult) -> String {
    let line = res
        .stderr
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .or_else(|| res.stdout.lines().map(str::trim).find(|l| !l.is_empty()))
        .unwrap_or("");
    truncate_display(line, 110)
}

fn first_unfinished_step(guide: &Guide) -> Option<usize> {
    guide
        .steps
        .iter()
        .position(|s| s.status == StepStatus::Blocked)
        .or_else(|| {
            guide
                .steps
                .iter()
                .position(|s| s.status == StepStatus::Active)
        })
        .or_else(|| guide.steps.iter().position(|s| !s.status.is_finished()))
}

fn step_matches_query(step: &Step, query: &str) -> bool {
    let contains = |s: &str| s.to_ascii_lowercase().contains(query);
    let opt_contains = |o: &Option<String>| o.as_deref().is_some_and(contains);

    if contains(&step.title)
        || contains(&step.id)
        || opt_contains(&step.action)
        || opt_contains(&step.caution)
        || opt_contains(&step.expect)
        || opt_contains(&step.note)
        || opt_contains(&step.agent_note)
        || opt_contains(&step.verify)
    {
        return true;
    }
    if step.path.iter().any(|p| contains(p)) {
        return true;
    }
    if step
        .fields
        .iter()
        .any(|f| contains(&f.label) || contains(&f.value))
    {
        return true;
    }
    if step
        .items
        .iter()
        .any(|i| contains(&i.content) || opt_contains(&i.label))
    {
        return true;
    }
    if step
        .urls
        .iter()
        .any(|u| contains(&u.url) || opt_contains(&u.label))
    {
        return true;
    }
    if step
        .inputs
        .iter()
        .any(|inp| contains(&inp.key) || opt_contains(&inp.label) || opt_contains(&inp.placeholder))
    {
        return true;
    }
    false
}

pub fn rect_contains(rect: Rect, col: u16, row: u16) -> bool {
    col >= rect.x
        && col < rect.x.saturating_add(rect.width)
        && row >= rect.y
        && row < rect.y.saturating_add(rect.height)
}
