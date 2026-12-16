use crate::demo::demo_guide;
use crate::model::{utc_now_iso, CopyKind, Guide, HandoffEvent, HandoffReason, Step, StepStatus};
use crate::platform::{copy_to_clipboard, open_url, run_shell_command};
use crate::store::{Store, UiConfig};
use crate::ui::theme::{Theme, ThemeMode};
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::Rect;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Steps,
    Detail,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Normal,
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
    SendMessage {
        buffer: String,
        cursor: usize,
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
    CopyBlock {
        num: usize,
        kind: CopyKind,
        label: Option<String>,
        content: String,
    },
    Input {
        num: usize,
        input_idx: usize,
        key: String,
        label: String,
    },
}

impl ActionItem {
    pub fn num(&self) -> usize {
        match self {
            ActionItem::Url { num, .. }
            | ActionItem::Field { num, .. }
            | ActionItem::CopyBlock { num, .. }
            | ActionItem::Input { num, .. } => *num,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HitAction {
    SelectStep(usize),
    FocusSteps,
    FocusDetail,
    OpenUrl(String),
    CopyText {
        label: String,
        text: String,
    },
    RunCommand {
        label: String,
        command: String,
        is_verify: bool,
    },
    EditInput(usize),
    ToggleDone,
    ToggleSkip,
    OpenBlockerNote,
    OpenNote,
    OpenQuickMessage,
    SendHandoff,
    CycleTheme,
    ToggleZen,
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
        col >= self.rect.x
            && col < self.rect.x.saturating_add(self.rect.width)
            && row >= self.rect.y
            && row < self.rect.y.saturating_add(self.rect.height)
    }
}

pub const PALETTE_COMMANDS: &[(&str, &str)] = &[
    ("done", "Toggle current step done"),
    ("skip", "Toggle current step skipped"),
    ("block", "Mark step blocked (:block <reason>)"),
    ("note", "Set step note (:note <text>)"),
    ("send", "Send progress/message to Claude (:send [msg])"),
    ("run", "Run focused or first shell command"),
    ("verify", "Run step verify check"),
    ("open", "Open focused or first URL"),
    ("copy", "Copy focused item"),
    ("export", "Copy full guide as Markdown"),
    (
        "theme",
        "Switch theme (:theme tokyo|catppuccin|rose|nord|mono|ansi)",
    ),
    ("zen", "Toggle sidebar Zen focus mode"),
    ("undo", "Undo last status change"),
    ("guides", "Open guide switcher"),
    ("demo", "Load interactive demo guide"),
    ("help", "Show keyboard & mouse reference"),
    ("quit", "Quit stepwise"),
];

pub struct App {
    pub store: Store,
    pub theme_mode: ThemeMode,
    pub theme: Theme,
    pub zen_mode: bool,
    pub guide: Option<Guide>,
    pub loaded_revision: u64,
    pub loaded_stamp: Option<(u128, u64)>,
    pub selected_step: usize,
    pub selected_action: usize,
    pub focus: Focus,
    pub mode: Mode,
    pub detail_scroll: u16,
    pub detail_max_scroll: u16,
    pub detail_viewport_h: u16,
    pub sidebar_scroll: u16,
    pub pending_g: bool,
    pub undo_stack: Vec<(usize, StepStatus)>,
    pub toast: Option<(String, ToastKind, Instant)>,
    pub copied_flash: Option<(String, Instant)>,
    pub last_sync_at: Option<Instant>,
    pub unread_agent_steps: HashSet<String>,
    pub hover_pos: Option<(u16, u16)>,
    pub started_at: Instant,
    pub tick: u64,
    pub hits: Vec<HitRegion>,
    pub sidebar_rect: Rect,
    pub detail_rect: Rect,
    pub action_line_ranges: Vec<(u16, u16)>,
    pub should_quit: bool,
}

impl App {
    pub fn new(store: Store, explicit_id: Option<&str>, cli_theme: Option<ThemeMode>) -> Self {
        let cfg = store.load_config();
        let theme_mode = ThemeMode::resolve(cli_theme, cfg.theme.as_deref());
        let theme = Theme::from_mode(theme_mode);

        let cwd = std::env::current_dir()
            .ok()
            .map(|p| p.to_string_lossy().to_string());
        let guide = store
            .resolve_active_guide(explicit_id, cwd.as_deref())
            .ok()
            .flatten();

        let (loaded_revision, loaded_stamp, selected_step) = if let Some(ref g) = guide {
            let stamp = store.file_stamp(&g.id);
            let initial_step = first_unfinished_step(g).unwrap_or(0);
            (g.revision, stamp, initial_step)
        } else {
            (0, None, 0)
        };

        Self {
            store,
            theme_mode,
            theme,
            zen_mode: false,
            guide,
            loaded_revision,
            loaded_stamp,
            selected_step,
            selected_action: 0,
            focus: Focus::Steps,
            mode: Mode::Normal,
            detail_scroll: 0,
            detail_max_scroll: 0,
            detail_viewport_h: 10,
            sidebar_scroll: 0,
            pending_g: false,
            undo_stack: Vec::new(),
            toast: None,
            copied_flash: None,
            last_sync_at: None,
            unread_agent_steps: HashSet::new(),
            hover_pos: None,
            started_at: Instant::now(),
            tick: 0,
            hits: Vec::new(),
            sidebar_rect: Rect::default(),
            detail_rect: Rect::default(),
            action_line_ranges: Vec::new(),
            should_quit: false,
        }
    }

    pub fn on_tick(&mut self) {
        self.tick = self.tick.wrapping_add(1);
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

    pub fn is_hovered(&self, rect: Rect) -> bool {
        let Some((col, row)) = self.hover_pos else {
            return false;
        };
        rect_contains(rect, col, row)
    }

    pub fn elapsed_label(&self) -> String {
        let secs = self.started_at.elapsed().as_secs();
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
        for item in &step.items {
            items.push(ActionItem::CopyBlock {
                num,
                kind: item.kind,
                label: item.label.clone(),
                content: item.content.clone(),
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

    pub fn poll_external_changes(&mut self) {
        if matches!(
            self.mode,
            Mode::InsertInput { .. }
                | Mode::EditNote { .. }
                | Mode::SendMessage { .. }
                | Mode::CommandPalette { .. }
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
                    self.set_toast(format!("✦ Loaded: {title}"), ToastKind::Info);
                    return;
                }
            }
        }

        let Some(ref id) = active_id else {
            if let Ok(Some(new_guide)) = self.store.resolve_active_guide(None, None) {
                let title = new_guide.title.clone();
                self.switch_to_loaded_guide(new_guide);
                self.last_sync_at = Some(Instant::now());
                self.set_toast(format!("✦ Loaded: {title}"), ToastKind::Info);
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
                                }
                                Some(prev) => {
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
                            format!("◆ Claude replied on Step {step_num}"),
                            ToastKind::Info,
                        );
                    } else if added_count > 0 {
                        self.set_toast(
                            format!("✦ Claude added {added_count} step(s)"),
                            ToastKind::Info,
                        );
                    } else {
                        self.set_toast("✦ Updated by agent", ToastKind::Info);
                    }
                }
            }
        }
    }

    fn switch_to_loaded_guide(&mut self, guide: Guide) {
        self.loaded_revision = guide.revision;
        self.loaded_stamp = self.store.file_stamp(&guide.id);
        self.selected_step = first_unfinished_step(&guide).unwrap_or(0);
        self.selected_action = 0;
        self.detail_scroll = 0;
        self.undo_stack.clear();
        self.unread_agent_steps.clear();
        self.started_at = Instant::now();
        self.guide = Some(guide);
    }

    fn persist_guide(&mut self) {
        if let Some(ref mut guide) = self.guide {
            match self.store.save_guide(guide) {
                Ok(()) => {
                    self.loaded_revision = guide.revision;
                    self.loaded_stamp = self.store.file_stamp(&guide.id);
                }
                Err(e) => {
                    self.set_toast(format!("Save failed: {e}"), ToastKind::Error);
                }
            }
        }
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
            self.should_quit = true;
            return;
        }

        match self.mode.clone() {
            Mode::Normal => self.handle_normal_key(key),
            Mode::InsertInput { .. } => self.handle_insert_key(key),
            Mode::EditNote { .. } => self.handle_note_key(key),
            Mode::SendMessage { .. } => self.handle_send_message_key(key),
            Mode::CommandPalette { .. } => self.handle_palette_key(key),
            Mode::Search { .. } => self.handle_search_key(key),
            Mode::GuidePicker { .. } => self.handle_picker_key(key),
            Mode::Help => {
                if matches!(
                    key.code,
                    KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q') | KeyCode::Enter
                ) {
                    self.mode = Mode::Normal;
                }
            }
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
                    self.scroll_detail(self.half_page());
                    return;
                }
                KeyCode::Char('u') => {
                    self.scroll_detail(-self.half_page());
                    return;
                }
                KeyCode::Char('p') => {
                    self.open_guide_picker();
                    return;
                }
                _ => {}
            }
        }

        match key.code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Char('?') => self.mode = Mode::Help,
            KeyCode::Char('g') => self.pending_g = true,
            KeyCode::Char('G') => self.jump_last(),
            KeyCode::Char('j') | KeyCode::Down => self.move_down(),
            KeyCode::Char('k') | KeyCode::Up => self.move_up(),
            KeyCode::Char('h') | KeyCode::Left => {
                if !self.zen_mode {
                    self.focus = Focus::Steps;
                }
            }
            KeyCode::Char('l') | KeyCode::Right => {
                self.focus = Focus::Detail;
                self.clamp_action_index();
            }
            KeyCode::Tab => {
                if !self.zen_mode {
                    self.focus = match self.focus {
                        Focus::Steps => Focus::Detail,
                        Focus::Detail => Focus::Steps,
                    };
                    self.clamp_action_index();
                }
            }
            KeyCode::Char('J') | KeyCode::PageDown => self.scroll_detail(4),
            KeyCode::Char('K') | KeyCode::PageUp => self.scroll_detail(-4),
            KeyCode::Char(' ') => self.toggle_current_done(),
            KeyCode::Enter => match self.focus {
                Focus::Steps => self.toggle_current_done(),
                Focus::Detail => self.activate_selected_item(),
            },
            KeyCode::Char('s') => self.toggle_current_skipped(),
            KeyCode::Char('b') => self.open_note_modal(true),
            KeyCode::Char('n') => self.open_note_modal(false),
            KeyCode::Char('m') => self.open_quick_message_modal(),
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
            KeyCode::Char('i') => self.enter_insert_mode(None),
            KeyCode::Char('S') => self.send_handoff(None),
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

    fn handle_insert_key(&mut self, key: KeyEvent) {
        let Mode::InsertInput {
            input_idx,
            mut buffer,
            mut cursor,
            mut reveal,
        } = self.mode.clone()
        else {
            return;
        };

        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl {
            match key.code {
                KeyCode::Char('r') => {
                    reveal = !reveal;
                    self.mode = Mode::InsertInput {
                        input_idx,
                        buffer,
                        cursor,
                        reveal,
                    };
                    return;
                }
                KeyCode::Char('a') => {
                    self.mode = Mode::InsertInput {
                        input_idx,
                        buffer,
                        cursor: 0,
                        reveal,
                    };
                    return;
                }
                KeyCode::Char('e') => {
                    let len = buffer.len();
                    self.mode = Mode::InsertInput {
                        input_idx,
                        buffer,
                        cursor: len,
                        reveal,
                    };
                    return;
                }
                KeyCode::Char('u') => {
                    buffer.drain(..cursor);
                    self.mode = Mode::InsertInput {
                        input_idx,
                        buffer,
                        cursor: 0,
                        reveal,
                    };
                    return;
                }
                KeyCode::Char('w') => {
                    let new_cursor = delete_prev_word(&mut buffer, cursor);
                    self.mode = Mode::InsertInput {
                        input_idx,
                        buffer,
                        cursor: new_cursor,
                        reveal,
                    };
                    return;
                }
                _ => {}
            }
        }

        match key.code {
            KeyCode::Esc | KeyCode::Enter => {
                self.save_input_value(input_idx, buffer);
                self.mode = Mode::Normal;
            }
            KeyCode::Tab => {
                self.save_input_value(input_idx, buffer);
                let total_inputs = self.current_step().map(|s| s.inputs.len()).unwrap_or(0);
                if total_inputs > 1 {
                    let next = (input_idx + 1) % total_inputs;
                    self.mode = Mode::Normal;
                    self.enter_insert_mode(Some(next));
                } else {
                    self.mode = Mode::Normal;
                }
            }
            KeyCode::Left => {
                cursor = prev_char_boundary(&buffer, cursor);
                self.mode = Mode::InsertInput {
                    input_idx,
                    buffer,
                    cursor,
                    reveal,
                };
            }
            KeyCode::Right => {
                cursor = next_char_boundary(&buffer, cursor);
                self.mode = Mode::InsertInput {
                    input_idx,
                    buffer,
                    cursor,
                    reveal,
                };
            }
            KeyCode::Home => {
                self.mode = Mode::InsertInput {
                    input_idx,
                    buffer,
                    cursor: 0,
                    reveal,
                };
            }
            KeyCode::End => {
                let len = buffer.len();
                self.mode = Mode::InsertInput {
                    input_idx,
                    buffer,
                    cursor: len,
                    reveal,
                };
            }
            KeyCode::Backspace => {
                if cursor > 0 {
                    let prev = prev_char_boundary(&buffer, cursor);
                    buffer.drain(prev..cursor);
                    cursor = prev;
                }
                self.mode = Mode::InsertInput {
                    input_idx,
                    buffer,
                    cursor,
                    reveal,
                };
            }
            KeyCode::Delete => {
                if cursor < buffer.len() {
                    let next = next_char_boundary(&buffer, cursor);
                    buffer.drain(cursor..next);
                }
                self.mode = Mode::InsertInput {
                    input_idx,
                    buffer,
                    cursor,
                    reveal,
                };
            }
            KeyCode::Char(c) if !ctrl => {
                buffer.insert(cursor, c);
                cursor += c.len_utf8();
                self.mode = Mode::InsertInput {
                    input_idx,
                    buffer,
                    cursor,
                    reveal,
                };
            }
            _ => {}
        }
    }

    fn handle_note_key(&mut self, key: KeyEvent) {
        let Mode::EditNote {
            mut buffer,
            mut cursor,
            mark_blocked,
        } = self.mode.clone()
        else {
            return;
        };

        if apply_line_edit_key(&mut buffer, &mut cursor, key) {
            self.mode = Mode::EditNote {
                buffer,
                cursor,
                mark_blocked,
            };
            return;
        }

        match key.code {
            KeyCode::Esc => self.mode = Mode::Normal,
            KeyCode::Enter => {
                self.save_note_value(buffer, mark_blocked);
                self.mode = Mode::Normal;
            }
            _ => {}
        }
    }

    fn handle_send_message_key(&mut self, key: KeyEvent) {
        let Mode::SendMessage {
            mut buffer,
            mut cursor,
        } = self.mode.clone()
        else {
            return;
        };

        if apply_line_edit_key(&mut buffer, &mut cursor, key) {
            self.mode = Mode::SendMessage { buffer, cursor };
            return;
        }

        match key.code {
            KeyCode::Esc => self.mode = Mode::Normal,
            KeyCode::Enter => {
                let msg = buffer.trim().to_string();
                self.mode = Mode::Normal;
                if msg.is_empty() {
                    self.send_handoff(None);
                } else {
                    self.send_handoff(Some(msg));
                }
            }
            _ => {}
        }
    }

    fn handle_palette_key(&mut self, key: KeyEvent) {
        let Mode::CommandPalette {
            mut buffer,
            mut cursor,
        } = self.mode.clone()
        else {
            return;
        };

        if key.code == KeyCode::Tab {
            if let Some((cmd, _)) = palette_suggestion(&buffer) {
                let completed = cmd.to_string();
                let len = completed.len();
                self.mode = Mode::CommandPalette {
                    buffer: completed,
                    cursor: len,
                };
            }
            return;
        }

        if apply_line_edit_key(&mut buffer, &mut cursor, key) {
            self.mode = Mode::CommandPalette { buffer, cursor };
            return;
        }

        match key.code {
            KeyCode::Esc => self.mode = Mode::Normal,
            KeyCode::Enter => {
                let cmd = buffer.trim().to_string();
                self.mode = Mode::Normal;
                if !cmd.is_empty() {
                    self.execute_palette_command(&cmd);
                }
            }
            _ => {}
        }
    }

    pub fn execute_palette_command(&mut self, raw: &str) {
        let trimmed = raw.trim().trim_start_matches(':');
        if trimmed.is_empty() {
            return;
        }

        // Pure Vim `:3` jumps directly to step 3!
        if let Ok(one_based) = trimmed.parse::<usize>() {
            let total = self.guide.as_ref().map(|g| g.steps.len()).unwrap_or(0);
            if one_based >= 1 && one_based <= total {
                self.select_step(one_based - 1);
                self.set_toast(format!("Jumped to step {one_based}"), ToastKind::Info);
            } else {
                self.set_toast(
                    format!("Step {one_based} out of range (1..={total})"),
                    ToastKind::Warn,
                );
            }
            return;
        }

        let mut parts = trimmed.splitn(2, char::is_whitespace);
        let cmd = parts.next().unwrap_or("").to_ascii_lowercase();
        let arg = parts.next().map(str::trim).unwrap_or("");

        match cmd.as_str() {
            "q" | "quit" | "wq" | "x" => self.should_quit = true,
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
                    self.send_handoff(None);
                } else {
                    self.send_handoff(Some(arg.to_string()));
                }
            }
            "run" => self.run_focused_or_first_command(),
            "verify" | "check" => self.run_step_verify(),
            "open" | "o" => self.open_focused_or_first_url(),
            "copy" | "y" => self.copy_focused_or_first_item(),
            "export" => self.export_guide_markdown(),
            "theme" => {
                if arg.is_empty() {
                    self.cycle_theme();
                } else if let Some(mode) = ThemeMode::from_name(arg) {
                    self.apply_theme(mode);
                } else {
                    self.set_toast(
                        "Themes: tokyo, catppuccin, rose, nord, mono, ansi",
                        ToastKind::Warn,
                    );
                }
            }
            "zen" | "z" => self.toggle_zen_mode(),
            "guides" | "picker" | "p" => self.open_guide_picker(),
            "demo" => self.load_demo_guide(),
            "help" | "h" => self.mode = Mode::Help,
            _ => {
                self.set_toast(
                    format!("Unknown command :{cmd} (try :help, :theme, :send, :run, :zen)"),
                    ToastKind::Warn,
                );
            }
        }
    }

    fn handle_search_key(&mut self, key: KeyEvent) {
        let Mode::Search { mut query } = self.mode.clone() else {
            return;
        };

        match key.code {
            KeyCode::Esc | KeyCode::Enter => self.mode = Mode::Normal,
            KeyCode::Down => self.move_step_in_visible(1),
            KeyCode::Up => self.move_step_in_visible(-1),
            KeyCode::Backspace => {
                query.pop();
                self.mode = Mode::Search { query };
                self.snap_to_first_visible();
            }
            KeyCode::Char(c) => {
                query.push(c);
                self.mode = Mode::Search { query };
                self.snap_to_first_visible();
            }
            _ => {}
        }
    }

    fn handle_picker_key(&mut self, key: KeyEvent) {
        let Mode::GuidePicker {
            mut selected,
            guides,
        } = self.mode.clone()
        else {
            return;
        };

        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => self.mode = Mode::Normal,
            KeyCode::Char('j') | KeyCode::Down => {
                if !guides.is_empty() {
                    selected = (selected + 1).min(guides.len() - 1);
                }
                self.mode = Mode::GuidePicker { selected, guides };
            }
            KeyCode::Char('k') | KeyCode::Up => {
                selected = selected.saturating_sub(1);
                self.mode = Mode::GuidePicker { selected, guides };
            }
            KeyCode::Enter => {
                if let Some(chosen) = guides.get(selected).cloned() {
                    let _ = self.store.set_current(&chosen.id);
                    let title = chosen.title.clone();
                    self.switch_to_loaded_guide(chosen);
                    self.set_toast(format!("Switched to: {title}"), ToastKind::Info);
                }
                self.mode = Mode::Normal;
            }
            _ => {}
        }
    }

    fn handle_paste(&mut self, text: String) {
        let clean = text.trim_matches(['\r', '\n']).replace(['\r', '\n'], " ");
        match &mut self.mode {
            Mode::InsertInput { buffer, cursor, .. }
            | Mode::EditNote { buffer, cursor, .. }
            | Mode::SendMessage { buffer, cursor }
            | Mode::CommandPalette { buffer, cursor } => {
                buffer.insert_str(*cursor, &clean);
                *cursor += clean.len();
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
                for hit in self.hits.iter().rev() {
                    if hit.contains(col, row) {
                        let action = hit.action.clone();
                        self.dispatch_hit(action);
                        return;
                    }
                }
            }
            MouseEventKind::ScrollDown => {
                if rect_contains(self.sidebar_rect, col, row) {
                    self.move_step_in_visible(1);
                } else {
                    self.scroll_detail(3);
                }
            }
            MouseEventKind::ScrollUp => {
                if rect_contains(self.sidebar_rect, col, row) {
                    self.move_step_in_visible(-1);
                } else {
                    self.scroll_detail(-3);
                }
            }
            _ => {}
        }
    }

    pub fn dispatch_hit(&mut self, action: HitAction) {
        match action {
            HitAction::SelectStep(idx) => {
                self.select_step(idx);
                self.focus = Focus::Steps;
            }
            HitAction::FocusSteps => self.focus = Focus::Steps,
            HitAction::FocusDetail => self.focus = Focus::Detail,
            HitAction::OpenUrl(url) => self.trigger_open_url(&url),
            HitAction::CopyText { label, text } => self.trigger_copy(&label, &text),
            HitAction::RunCommand {
                label,
                command,
                is_verify,
            } => self.execute_step_command(&label, &command, is_verify),
            HitAction::EditInput(idx) => self.enter_insert_mode(Some(idx)),
            HitAction::ToggleDone => self.toggle_current_done(),
            HitAction::ToggleSkip => self.toggle_current_skipped(),
            HitAction::OpenBlockerNote => self.open_note_modal(true),
            HitAction::OpenNote => self.open_note_modal(false),
            HitAction::OpenQuickMessage => self.open_quick_message_modal(),
            HitAction::SendHandoff => self.send_handoff(None),
            HitAction::CycleTheme => self.cycle_theme(),
            HitAction::ToggleZen => self.toggle_zen_mode(),
            HitAction::ToggleHelp => {
                self.mode = if self.mode == Mode::Help {
                    Mode::Normal
                } else {
                    Mode::Help
                };
            }
            HitAction::OpenGuidePicker => self.open_guide_picker(),
            HitAction::SelectPickerGuide(idx) => {
                if let Mode::GuidePicker { guides, .. } = &self.mode {
                    if let Some(chosen) = guides.get(idx).cloned() {
                        let _ = self.store.set_current(&chosen.id);
                        let title = chosen.title.clone();
                        self.switch_to_loaded_guide(chosen);
                        self.set_toast(format!("Switched to: {title}"), ToastKind::Info);
                    }
                }
                self.mode = Mode::Normal;
            }
            HitAction::CloseModal => self.mode = Mode::Normal,
            HitAction::LoadDemo => self.load_demo_guide(),
        }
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
                self.detail_scroll = 0;
            }
        }
    }

    fn move_down(&mut self) {
        match self.focus {
            Focus::Steps => self.move_step_in_visible(1),
            Focus::Detail => {
                let count = self.current_action_items().len();
                if count > 0 && self.selected_action + 1 < count {
                    self.selected_action += 1;
                    self.ensure_selected_action_visible();
                } else {
                    self.scroll_detail(2);
                }
            }
        }
    }

    fn move_up(&mut self) {
        match self.focus {
            Focus::Steps => self.move_step_in_visible(-1),
            Focus::Detail => {
                if self.selected_action > 0 {
                    self.selected_action -= 1;
                    self.ensure_selected_action_visible();
                } else {
                    self.scroll_detail(-2);
                }
            }
        }
    }

    fn jump_first(&mut self) {
        match self.focus {
            Focus::Steps => {
                if let Some(&first) = self.visible_step_indices().first() {
                    self.select_step(first);
                }
            }
            Focus::Detail => {
                self.selected_action = 0;
                self.detail_scroll = 0;
            }
        }
    }

    fn jump_last(&mut self) {
        match self.focus {
            Focus::Steps => {
                if let Some(&last) = self.visible_step_indices().last() {
                    self.select_step(last);
                }
            }
            Focus::Detail => {
                let count = self.current_action_items().len();
                if count > 0 {
                    self.selected_action = count - 1;
                }
                self.detail_scroll = self.detail_max_scroll;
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
        (self.detail_viewport_h / 2).max(3) as i32
    }

    fn scroll_detail(&mut self, delta: i32) {
        let next = (self.detail_scroll as i32 + delta).clamp(0, self.detail_max_scroll as i32);
        self.detail_scroll = next as u16;
    }

    fn ensure_selected_action_visible(&mut self) {
        let Some(&(start, end)) = self.action_line_ranges.get(self.selected_action) else {
            return;
        };
        let top = self.detail_scroll;
        let bottom = self.detail_scroll.saturating_add(self.detail_viewport_h);
        if start < top {
            self.detail_scroll = start;
        } else if end > bottom && self.detail_viewport_h > 0 {
            self.detail_scroll = end
                .saturating_sub(self.detail_viewport_h)
                .min(self.detail_max_scroll);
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
        let _ = self.store.save_config(&UiConfig {
            theme: Some(resolved.key().to_string()),
        });
        self.set_toast(
            format!("◐ Theme: {}", resolved.display_name()),
            ToastKind::Info,
        );
    }

    fn toggle_zen_mode(&mut self) {
        self.zen_mode = !self.zen_mode;
        if self.zen_mode {
            self.focus = Focus::Detail;
            self.set_toast(
                "◫ Zen mode on (press z to restore sidebar)",
                ToastKind::Info,
            );
        } else {
            self.set_toast("◫ Sidebar restored", ToastKind::Info);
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

        let all_done = guide.all_finished();
        if all_done {
            let next_seq = guide.handoff.as_ref().map(|h| h.sequence + 1).unwrap_or(1);
            guide.handoff = Some(HandoffEvent {
                sequence: next_seq,
                reason: HandoffReason::Completed,
                step_id: Some(guide.steps[self.selected_step].id.clone()),
                message: Some("All steps completed".to_string()),
                timestamp: utc_now_iso(),
            });
        }

        self.persist_guide();

        if all_done {
            self.set_toast(
                "✦ All steps complete! Press S to hand off to Claude",
                ToastKind::Success,
            );
        } else if next_status == StepStatus::Done {
            self.set_toast(format!("✓ Step {step_num} marked done"), ToastKind::Success);
        } else {
            self.set_toast(format!("○ Step {step_num} reopened"), ToastKind::Info);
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
                format!("⊘ Step {step_num} skipped")
            } else {
                format!("○ Step {step_num} reopened")
            },
            ToastKind::Info,
        );
    }

    fn undo_last(&mut self) {
        let Some((idx, prev_status)) = self.undo_stack.pop() else {
            self.set_toast("Nothing to undo", ToastKind::Warn);
            return;
        };
        let Some(ref mut guide) = self.guide else {
            return;
        };
        if let Some(step) = guide.steps.get_mut(idx) {
            step.status = prev_status;
            self.persist_guide();
            self.set_toast(
                format!("Restored step {} → {}", idx + 1, prev_status),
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

    fn open_quick_message_modal(&mut self) {
        if self.guide.is_none() {
            self.set_toast("No active guide", ToastKind::Warn);
            return;
        }
        self.mode = Mode::SendMessage {
            buffer: String::new(),
            cursor: 0,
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
            guide.handoff = Some(HandoffEvent {
                sequence: next_seq,
                reason: HandoffReason::Blocked,
                step_id: Some(step_id),
                message: if trimmed.is_empty() {
                    Some("Step marked blocked".to_string())
                } else {
                    Some(trimmed)
                },
                timestamp: utc_now_iso(),
            });
            self.persist_guide();
            self.set_toast("! Marked blocked & alerted Claude", ToastKind::Warn);
        } else {
            self.persist_guide();
            self.set_toast("✓ Note saved", ToastKind::Success);
        }
    }

    fn enter_insert_mode(&mut self, explicit_idx: Option<usize>) {
        let Some(step) = self.current_step() else {
            return;
        };
        if step.inputs.is_empty() {
            self.set_toast(
                "No input fields in this step (press n for a note or m to message Claude)",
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
        self.persist_guide();
        self.set_toast(format!("✓ Saved {label}"), ToastKind::Success);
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
            ActionItem::Url { url, .. } => self.trigger_open_url(&url),
            ActionItem::Field { label, value, .. } => self.trigger_copy(&label, &value),
            ActionItem::CopyBlock {
                kind,
                label,
                content,
                ..
            } => {
                let name = label.unwrap_or_else(|| kind.label().to_string());
                self.trigger_copy(&name, &content);
            }
            ActionItem::Input { input_idx, .. } => self.enter_insert_mode(Some(input_idx)),
        }
    }

    fn run_focused_or_first_command(&mut self) {
        let items = self.current_action_items();
        if let Some(ActionItem::CopyBlock {
            kind: CopyKind::Command,
            label,
            content,
            ..
        }) = items.get(self.selected_action)
        {
            let lbl = label.clone().unwrap_or_else(|| "Command".to_string());
            let cmd = content.clone();
            self.execute_step_command(&lbl, &cmd, false);
            return;
        }
        for item in items {
            if let ActionItem::CopyBlock {
                kind: CopyKind::Command,
                label,
                content,
                ..
            } = item
            {
                let lbl = label.unwrap_or_else(|| "Command".to_string());
                self.execute_step_command(&lbl, &content, false);
                return;
            }
        }
        if let Some(verify) = self.current_step().and_then(|s| s.verify.clone()) {
            self.execute_step_command("Verify", &verify, true);
            return;
        }
        self.set_toast("No runnable command in this step", ToastKind::Warn);
    }

    fn run_step_verify(&mut self) {
        let Some(verify) = self.current_step().and_then(|s| s.verify.clone()) else {
            self.set_toast(
                "No verify check on this step (press x to run a command)",
                ToastKind::Info,
            );
            return;
        };
        self.execute_step_command("Verify", &verify, true);
    }

    fn execute_step_command(&mut self, label: &str, cmd: &str, is_verify: bool) {
        let cwd = self.guide.as_ref().and_then(|g| g.cwd.clone());
        let result = run_shell_command(cmd, cwd.as_deref(), 15);
        let code = result.exit_code;
        let ms = result.duration_ms;

        let mut marked_done = false;
        if let Some(ref mut guide) = self.guide {
            if let Some(step) = guide.steps.get_mut(self.selected_step) {
                step.last_output = Some(result);
                if is_verify && code == 0 && step.status != StepStatus::Done {
                    self.undo_stack.push((self.selected_step, step.status));
                    step.status = StepStatus::Done;
                    marked_done = true;
                }
            }
            if marked_done && guide.all_finished() {
                let next_seq = guide.handoff.as_ref().map(|h| h.sequence + 1).unwrap_or(1);
                guide.handoff = Some(HandoffEvent {
                    sequence: next_seq,
                    reason: HandoffReason::Completed,
                    step_id: Some(guide.steps[self.selected_step].id.clone()),
                    message: Some("All steps verified & completed".to_string()),
                    timestamp: utc_now_iso(),
                });
            }
        }
        self.persist_guide();

        if code == 0 {
            if marked_done {
                self.set_toast(
                    format!("✓ Verified ({ms}ms) — step marked done!"),
                    ToastKind::Success,
                );
            } else {
                self.set_toast(
                    format!("✓ {label} exited 0 ({ms}ms) — output saved for Claude"),
                    ToastKind::Success,
                );
            }
        } else {
            self.set_toast(
                format!("! {label} exited {code} ({ms}ms) — press S to send output to Claude"),
                ToastKind::Warn,
            );
        }
    }

    fn open_focused_or_first_url(&mut self) {
        let items = self.current_action_items();
        if let Some(ActionItem::Url { url, .. }) = items.get(self.selected_action) {
            let u = url.clone();
            self.trigger_open_url(&u);
            return;
        }
        if let Some(step) = self.current_step() {
            if let Some(first) = step.urls.first() {
                let u = first.url.clone();
                self.trigger_open_url(&u);
                return;
            }
        }
        self.set_toast("No URL in this step", ToastKind::Warn);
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
                ActionItem::Input { .. } => {}
            }
        }
        for item in items {
            match item {
                ActionItem::CopyBlock {
                    kind,
                    label,
                    content,
                    ..
                } => {
                    self.trigger_copy(label.as_deref().unwrap_or(kind.label()), &content);
                    return;
                }
                ActionItem::Field { label, value, .. } => {
                    self.trigger_copy(&label, &value);
                    return;
                }
                ActionItem::Url { label, url, .. } => {
                    self.trigger_copy(label.as_deref().unwrap_or("URL"), &url);
                    return;
                }
                ActionItem::Input { .. } => {}
            }
        }
        self.set_toast("Nothing to copy in this step", ToastKind::Warn);
    }

    fn copy_full_step(&mut self) {
        let Some(step) = self.current_step() else {
            return;
        };
        let text = step.format_plain(self.selected_step);
        self.trigger_copy(&format!("Step {}", self.selected_step + 1), &text);
    }

    fn export_guide_markdown(&mut self) {
        let Some(ref guide) = self.guide else {
            self.set_toast("No active guide to export", ToastKind::Warn);
            return;
        };
        let md = guide.format_export_markdown();
        self.trigger_copy("Full guide Markdown", &md);
    }

    fn trigger_open_url(&mut self, url: &str) {
        match open_url(url) {
            Ok(()) => self.set_toast(
                format!("↗ Opened {}", truncate_mid(url, 42)),
                ToastKind::Info,
            ),
            Err(e) => self.set_toast(e, ToastKind::Error),
        }
    }

    fn trigger_copy(&mut self, label: &str, text: &str) {
        match copy_to_clipboard(text) {
            Ok(method) => {
                self.copied_flash = Some((text.to_string(), Instant::now()));
                self.set_toast(format!("✓ Copied {label} ({method})"), ToastKind::Success);
            }
            Err(e) => self.set_toast(e, ToastKind::Error),
        }
    }

    fn send_handoff(&mut self, custom_message: Option<String>) {
        let Some(ref mut guide) = self.guide else {
            self.set_toast("No active guide", ToastKind::Warn);
            return;
        };
        let (done, total) = guide.progress();
        let reason = if custom_message.is_some() {
            HandoffReason::Ping
        } else if guide.all_finished() {
            HandoffReason::Completed
        } else if guide.any_blocked() {
            HandoffReason::Blocked
        } else {
            HandoffReason::Ping
        };
        let next_seq = guide.handoff.as_ref().map(|h| h.sequence + 1).unwrap_or(1);
        let step_id = guide.steps.get(self.selected_step).map(|s| s.id.clone());
        let has_custom = custom_message.is_some();
        guide.handoff = Some(HandoffEvent {
            sequence: next_seq,
            reason,
            step_id,
            message: Some(
                custom_message.unwrap_or_else(|| format!("Progress {done}/{total} sent from TUI")),
            ),
            timestamp: utc_now_iso(),
        });
        self.persist_guide();
        if has_custom {
            self.set_toast("↗ Message sent to Claude", ToastKind::Success);
        } else {
            self.set_toast(
                format!("↗ Sent progress to Claude ({done}/{total})"),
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
            self.set_toast("No other guides loaded", ToastKind::Info);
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
        self.set_toast(format!("Switched to: {title}"), ToastKind::Info);
    }

    fn load_demo_guide(&mut self) {
        let mut guide = demo_guide();
        if let Err(e) = self.store.save_new_or_replace(&mut guide) {
            self.set_toast(format!("Failed to save demo: {e}"), ToastKind::Error);
            return;
        }
        let _ = self.store.set_current(&guide.id);
        self.switch_to_loaded_guide(guide);
        self.set_toast("✦ Loaded interactive demo", ToastKind::Success);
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

fn apply_line_edit_key(buffer: &mut String, cursor: &mut usize, key: KeyEvent) -> bool {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    if ctrl {
        match key.code {
            KeyCode::Char('a') => {
                *cursor = 0;
                return true;
            }
            KeyCode::Char('e') => {
                *cursor = buffer.len();
                return true;
            }
            KeyCode::Char('u') => {
                buffer.drain(..*cursor);
                *cursor = 0;
                return true;
            }
            KeyCode::Char('w') => {
                *cursor = delete_prev_word(buffer, *cursor);
                return true;
            }
            _ => return false,
        }
    }

    match key.code {
        KeyCode::Left => {
            *cursor = prev_char_boundary(buffer, *cursor);
            true
        }
        KeyCode::Right => {
            *cursor = next_char_boundary(buffer, *cursor);
            true
        }
        KeyCode::Home => {
            *cursor = 0;
            true
        }
        KeyCode::End => {
            *cursor = buffer.len();
            true
        }
        KeyCode::Backspace => {
            if *cursor > 0 {
                let prev = prev_char_boundary(buffer, *cursor);
                buffer.drain(prev..*cursor);
                *cursor = prev;
            }
            true
        }
        KeyCode::Delete => {
            if *cursor < buffer.len() {
                let next = next_char_boundary(buffer, *cursor);
                buffer.drain(*cursor..next);
            }
            true
        }
        KeyCode::Char(c) => {
            buffer.insert(*cursor, c);
            *cursor += c.len_utf8();
            true
        }
        _ => false,
    }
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
    if step.title.to_ascii_lowercase().contains(query)
        || step.id.to_ascii_lowercase().contains(query)
    {
        return true;
    }
    if step
        .action
        .as_deref()
        .is_some_and(|a| a.to_ascii_lowercase().contains(query))
    {
        return true;
    }
    if step.fields.iter().any(|f| {
        f.label.to_ascii_lowercase().contains(query) || f.value.to_ascii_lowercase().contains(query)
    }) {
        return true;
    }
    if step
        .items
        .iter()
        .any(|i| i.content.to_ascii_lowercase().contains(query))
    {
        return true;
    }
    if step
        .urls
        .iter()
        .any(|u| u.url.to_ascii_lowercase().contains(query))
    {
        return true;
    }
    false
}

fn rect_contains(rect: Rect, col: u16, row: u16) -> bool {
    col >= rect.x
        && col < rect.x.saturating_add(rect.width)
        && row >= rect.y
        && row < rect.y.saturating_add(rect.height)
}

fn prev_char_boundary(s: &str, idx: usize) -> usize {
    if idx == 0 {
        return 0;
    }
    let mut i = idx.min(s.len()) - 1;
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn next_char_boundary(s: &str, idx: usize) -> usize {
    if idx >= s.len() {
        return s.len();
    }
    let mut i = idx + 1;
    while i < s.len() && !s.is_char_boundary(i) {
        i += 1;
    }
    i
}

fn delete_prev_word(s: &mut String, cursor: usize) -> usize {
    let mut start = cursor.min(s.len());
    while start > 0 {
        let prev = prev_char_boundary(s, start);
        if s[prev..start].chars().all(char::is_whitespace) {
            start = prev;
        } else {
            break;
        }
    }
    while start > 0 {
        let prev = prev_char_boundary(s, start);
        if !s[prev..start].chars().all(char::is_whitespace) {
            start = prev;
        } else {
            break;
        }
    }
    s.drain(start..cursor);
    start
}

fn truncate_mid(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars || max_chars < 6 {
        return s.to_string();
    }
    let head = max_chars / 2;
    let tail = max_chars - head - 1;
    let prefix: String = s.chars().take(head).collect();
    let suffix: String = s.chars().skip(count - tail).collect();
    format!("{prefix}…{suffix}")
}
