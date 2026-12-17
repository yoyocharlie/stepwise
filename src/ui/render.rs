use crate::ui::app::{App, HwMode, Mode};
use crate::ui::channels::{render_channels_narrow, render_channels_wide};
use crate::ui::chrome::{render_empty_standby, render_footplate, render_top_plate};
use crate::ui::deck::render_deck;
use crate::ui::modals::render_modal;
use crate::ui::oled::{render_oled_panel, render_oled_ticker};
use crate::ui::text::fill_rect;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::Span;
use ratatui::widgets::Paragraph;
use ratatui::Frame;

pub fn render(frame: &mut Frame, app: &mut App) {
    app.hits.clear();
    app.action_line_ranges.clear();

    let area = frame.area();
    let t = app.theme;

    if area.width < 24 || area.height < 10 {
        fill_rect(frame.buffer_mut(), area, t.chassis);
        let msg = Paragraph::new(Span::styled(
            "Terminal too small",
            Style::default().fg(t.ink).bg(t.chassis),
        ));
        frame.render_widget(msg, area);
        return;
    }

    // Full-frame anodized faceplate fill
    fill_rect(frame.buffer_mut(), area, t.chassis);

    let top_h: u16 = if area.height >= 38 {
        4
    } else if area.height >= 28 {
        3
    } else {
        2
    };
    let outer = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(top_h),
            Constraint::Min(4),
            Constraint::Length(2),
        ])
        .split(area);

    render_top_plate(frame, app, outer[0]);

    let body = outer[1];
    if app.guide.is_none() {
        app.channels_rect = Rect::default();
        app.oled_rect = Rect::default();
        app.deck_rect = body;
        render_empty_standby(frame, app, body);
    } else {
        let is_narrow = area.width < 78;
        let is_short = area.height < 24;

        let right_area = if app.zen_mode {
            app.channels_rect = Rect::default();
            body
        } else if !is_narrow {
            let strip_w: u16 = if area.width >= 140 {
                34
            } else if area.width >= 112 {
                30
            } else if area.width >= 92 {
                26
            } else {
                24
            };
            let cols = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Length(strip_w), Constraint::Min(20)])
                .split(body);
            app.channels_rect = cols[0];
            render_channels_wide(frame, app, cols[0]);
            cols[1]
        } else {
            let rows = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Length(3), Constraint::Min(4)])
                .split(body);
            app.channels_rect = rows[0];
            render_channels_narrow(frame, app, rows[0]);
            rows[1]
        };

        let confirm_full_oled =
            matches!(app.mode, Mode::ConfirmHandoff(_)) && right_area.height < 12;

        if confirm_full_oled {
            app.deck_rect = Rect::default();
            app.oled_rect = right_area;
            render_oled_panel(frame, app, right_area);
        } else {
            match app.hw_mode {
                HwMode::Deck => {
                    let split = Layout::default()
                        .direction(Direction::Vertical)
                        .constraints([Constraint::Min(3), Constraint::Length(2)])
                        .split(right_area);
                    app.deck_rect = split[0];
                    app.oled_rect = split[1];
                    render_deck(frame, app, split[0], is_narrow);
                    render_oled_ticker(frame, app, split[1]);
                }
                HwMode::Coop => {
                    let confirm_open = matches!(app.mode, Mode::ConfirmHandoff(_));
                    let mut oled_h = if is_short {
                        ((right_area.height as u32 * 38) / 100).clamp(6, 9) as u16
                    } else {
                        ((right_area.height as u32 * 28) / 100).clamp(8, 13) as u16
                    };
                    if confirm_open {
                        oled_h = oled_h
                            .max(11)
                            .min(right_area.height.saturating_sub(5).max(5));
                    }
                    let max_oled = right_area.height.saturating_sub(4).max(4);
                    oled_h = oled_h.min(max_oled);

                    let split = Layout::default()
                        .direction(Direction::Vertical)
                        .constraints([Constraint::Min(4), Constraint::Length(oled_h)])
                        .split(right_area);
                    app.deck_rect = split[0];
                    app.oled_rect = split[1];
                    render_deck(frame, app, split[0], is_narrow);
                    render_oled_panel(frame, app, split[1]);
                }
                HwMode::Oled => {
                    app.deck_rect = Rect::default();
                    app.oled_rect = right_area;
                    render_oled_panel(frame, app, right_area);
                }
            }
        }
    }

    render_footplate(frame, app, outer[2]);
    render_modal(frame, app, area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::{exec_add_step, exec_reply, exec_update_step};
    use crate::demo::demo_guide;
    use crate::model::{utc_now_iso, CommandResult, OledRole, StepStatus};
    use crate::store::Store;
    use crate::ui::app::{Focus, HitAction, HwMode, Mode};
    use crate::ui::oled::build_view_messages;
    use crate::ui::runner::{step_fault_code, CommandRunner};
    use crate::ui::theme::ThemeMode;
    use crossterm::event::{
        Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
    };
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    fn make_test_app(tag: &str, runner: Option<CommandRunner>) -> (App, PathBuf) {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("stepwise-ui-{tag}-{}-{nanos}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::with_root(dir.clone());
        let mut guide = demo_guide();
        store.save_new_or_replace(&mut guide).unwrap();
        store.set_current(&guide.id).unwrap();
        let app = match runner {
            Some(r) => App::with_runner(store, None, Some(ThemeMode::Chalk), r),
            None => App::new(store, None, Some(ThemeMode::Chalk)),
        };
        (app, dir)
    }

    fn draw_text(app: &mut App, w: u16, h: u16) -> String {
        let backend = TestBackend::new(w, h);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| render(f, app)).unwrap();
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect()
    }

    fn drain_until_idle(app: &mut App) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while app.runner.is_running() && Instant::now() < deadline {
            app.drain_runner_events();
            std::thread::sleep(Duration::from_millis(10));
        }
        app.drain_runner_events();
    }

    #[test]
    fn responsive_matrix_all_faceplates_and_modes_never_panic() {
        let (mut app, dir) = make_test_app("matrix", None);
        let sizes = [(120, 36), (90, 30), (72, 26), (100, 20), (40, 14), (18, 6)];
        let themes = [
            ThemeMode::Chalk,
            ThemeMode::Carbon,
            ThemeMode::Phosphor,
            ThemeMode::Ansi,
        ];
        let modes = [HwMode::Deck, HwMode::Coop, HwMode::Oled];

        for theme in themes {
            app.theme_mode = theme;
            app.theme = crate::ui::theme::Theme::from_mode_with_no_color(theme, false);
            for hw in modes {
                app.hw_mode = hw;
                for (w, h) in sizes {
                    let txt = draw_text(&mut app, w, h);
                    if w >= 24 && h >= 10 {
                        assert!(txt.contains("stepwise"), "missing brand at {w}x{h}");
                    } else {
                        assert!(txt.contains("Terminal too small"));
                    }
                }
            }
        }

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ch01_copy_pads_update_channel_telemetry_meter() {
        let (mut app, dir) = make_test_app("ch01-copy", None);
        let initial = draw_text(&mut app, 120, 36);
        assert!(initial.contains("0/3 copied"));

        // Pads 2, 3, 4 on CH 01 are the three field copy pads
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('2'))));
        let after1 = draw_text(&mut app, 120, 36);
        assert!(after1.contains("1/3 copied"));

        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('3'))));
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('4'))));
        let after3 = draw_text(&mut app, 120, 36);
        assert!(after3.contains("3/3 copied"));

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ch02_secret_input_capture_and_masked_confirm_handoff() {
        let (mut app, dir) = make_test_app("ch02-confirm", None);
        // Move to CH 02
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('j'))));
        assert_eq!(app.selected_step, 1);

        // Enter input mode, paste client ID, Tab to secret, paste secret, toggle Ctrl+r reveal, save
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('i'))));
        app.handle_event(Event::Paste("Ov23liClientId99\n".to_string()));
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Tab)));
        app.handle_event(Event::Paste("ghs_topSecretValue42".to_string()));
        app.handle_event(Event::Key(KeyEvent::new(
            KeyCode::Char('r'),
            KeyModifiers::CONTROL,
        )));
        let revealed_txt = draw_text(&mut app, 120, 36);
        assert!(revealed_txt.contains("ghs_topSecretValue42"));

        // Toggle back to masked and save on Enter
        app.handle_event(Event::Key(KeyEvent::new(
            KeyCode::Char('r'),
            KeyModifiers::CONTROL,
        )));
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Enter)));
        assert_eq!(app.mode, Mode::Normal);

        // Press S -> opens inline ConfirmHandoff with masked secret
        app.hw_mode = HwMode::Deck;
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('S'))));
        assert_eq!(app.hw_mode, HwMode::Coop);
        assert!(matches!(app.mode, Mode::ConfirmHandoff(_)));

        let confirm_screen = draw_text(&mut app, 120, 36);
        assert!(confirm_screen.contains("Confirm handoff to Claude"));
        assert!(confirm_screen.contains("Ov23liClientId99"));
        assert!(!confirm_screen.contains("ghs_topSecretValue42"));
        assert!(confirm_screen.contains("••••••••••••"));

        // Abort with d -> no handoff written yet
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('d'))));
        assert_eq!(app.mode, Mode::Normal);
        assert!(app.guide.as_ref().unwrap().handoff.is_none());

        // Re-open S and commit with a
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('S'))));
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('a'))));
        assert_eq!(app.mode, Mode::Normal);
        let g = app.guide.as_ref().unwrap();
        assert_eq!(g.handoff.as_ref().map(|h| h.sequence), Some(1));
        assert!(g
            .messages
            .iter()
            .all(|m| !m.text.contains("ghs_topSecretValue42")));

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ch03_fault_lifecycle_external_sync_and_step_id_stability() {
        let should_pass = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&should_pass);
        let runner = CommandRunner::with_executor(Arc::new(move |cmd, _, _, _| {
            if flag.load(Ordering::Relaxed) {
                (
                    CommandResult {
                        command: cmd.to_string(),
                        exit_code: 0,
                        stdout: "auth_sessions OK: id, user_id, provider, expires_at".to_string(),
                        stderr: String::new(),
                        duration_ms: 8,
                        ran_at: utc_now_iso(),
                    },
                    false,
                )
            } else {
                (
                    CommandResult {
                        command: cmd.to_string(),
                        exit_code: 1,
                        stdout: String::new(),
                        stderr: "ERROR: relation \"auth_sessions\" does not exist".to_string(),
                        duration_ms: 14,
                        ran_at: utc_now_iso(),
                    },
                    false,
                )
            }
        }));

        let (mut app, dir) = make_test_app("ch03-fault", Some(runner));
        app.hw_mode = HwMode::Deck;
        app.execute_palette_command("3");
        assert_eq!(app.selected_step, 2);

        // Failing verify auto-expands DECK -> CO-OP, lights Fault LED & pushes OLED fault
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('v'))));
        drain_until_idle(&mut app);
        assert_eq!(app.hw_mode, HwMode::Coop);
        assert_eq!(app.current_step_fault(), Some(1));
        assert!(app
            .guide
            .as_ref()
            .unwrap()
            .messages
            .iter()
            .any(|m| m.role == OledRole::Fault));

        let fault_view = draw_text(&mut app, 120, 36);
        assert!(fault_view.contains("FAULT"));
        assert!(fault_view.contains("Ask Claude to fix"));

        // Press f -> sends diagnostic handoff & sets awaiting_agent_since
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('f'))));
        assert!(app.awaiting_agent_since.is_some());
        assert!(app
            .guide
            .as_ref()
            .unwrap()
            .handoff
            .as_ref()
            .and_then(|h| h.message.as_deref())
            .is_some_and(|m| m.contains("Diagnose step 03")));

        // External Claude mutations: reply + update verify + insert a step BEFORE verify-db-schema
        exec_reply(
            &app.store,
            None,
            "verify-db-schema",
            "Run migration then re-verify.",
            false,
        )
        .unwrap();
        exec_update_step(
            &app.store,
            None,
            "verify-db-schema",
            r#"{"verify":"echo auth_sessions_v2_ok"}"#,
            false,
        )
        .unwrap();
        exec_add_step(
            &app.store,
            None,
            r#"{"id":"run-migration","title":"Apply Prisma migration"}"#,
            Some("capture-credentials"),
            false,
        )
        .unwrap();

        // Live external sync picks up updates, clears awaiting_agent_since, clears stale verify fault
        app.poll_external_changes_now();
        assert!(app.awaiting_agent_since.is_none());
        let g = app.guide.as_ref().unwrap();
        let verify_idx = g.find_step_index("verify-db-schema").unwrap();
        assert_eq!(verify_idx, 3); // Shifted from 2 -> 3 by inserted step!
        let view_msgs = build_view_messages(g);
        let reply_count = view_msgs
            .iter()
            .filter(|m| m.text == "Run migration then re-verify.")
            .count();
        assert_eq!(reply_count, 1, "external sync must not duplicate replies");

        // Now run passing verify on verify-db-schema -> clears fault & marks Done!
        should_pass.store(true, Ordering::Relaxed);
        app.selected_step = verify_idx;
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('v'))));
        drain_until_idle(&mut app);

        let step = &app.guide.as_ref().unwrap().steps[verify_idx];
        assert_eq!(step.status, StepStatus::Done);
        assert_eq!(step_fault_code(step, app.step_outputs.get(&step.id)), None);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn oled_composer_preserves_draft_syncs_live_and_transmits_handoff() {
        let (mut app, dir) = make_test_app("oled-compose", None);
        app.hw_mode = HwMode::Deck;

        // m promotes DECK -> CO-OP and opens inline OLED composer
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('m'))));
        assert_eq!(app.hw_mode, HwMode::Coop);
        assert_eq!(app.mode, Mode::OledCompose);
        app.handle_event(Event::Paste("use port 3001".to_string()));
        assert_eq!(app.oled_composer.text, "use port 3001");

        // External Claude reply arrives WHILE user is still composing!
        exec_reply(&app.store, None, "1", "Port 3001 looks good", false).unwrap();
        app.poll_external_changes_now();
        assert_eq!(app.oled_composer.text, "use port 3001");
        assert!(app
            .guide
            .as_ref()
            .unwrap()
            .messages
            .iter()
            .any(|m| m.text == "Port 3001 looks good"));

        // Esc exits composer while preserving draft
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Esc)));
        assert_eq!(app.mode, Mode::Normal);
        assert_eq!(app.oled_composer.text, "use port 3001");

        // Re-enter composer and press Enter -> transmits real handoff
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('m'))));
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Enter)));
        assert_eq!(app.mode, Mode::Normal);
        assert!(app.oled_composer.is_empty());
        let g = app.guide.as_ref().unwrap();
        assert_eq!(
            g.handoff.as_ref().and_then(|h| h.message.as_deref()),
            Some("use port 3001")
        );
        assert!(g
            .messages
            .iter()
            .any(|m| m.role == OledRole::User && m.text == "use port 3001"));

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn stationary_status_toggles_and_mouse_scroll_modal_gating_and_palette() {
        let (mut app, dir) = make_test_app("interactions", None);
        app.selected_step = 1;

        // Space, s, u MUST NOT move selected_step
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char(' '))));
        assert_eq!(app.selected_step, 1);
        assert_eq!(
            app.guide.as_ref().unwrap().steps[1].status,
            StepStatus::Done
        );
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('s'))));
        assert_eq!(app.selected_step, 1);
        assert_eq!(
            app.guide.as_ref().unwrap().steps[1].status,
            StepStatus::Skipped
        );
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('u'))));
        assert_eq!(app.selected_step, 1);
        assert_eq!(
            app.guide.as_ref().unwrap().steps[1].status,
            StepStatus::Done
        );

        // Render wide to populate rects & hits
        let _ = draw_text(&mut app, 120, 30);

        // Independent 3-region scroll wheel: channels scroll changes step
        let ch_col = app.channels_rect.x + 2;
        let ch_row = app.channels_rect.y + 2;
        app.handle_event(Event::Mouse(MouseEvent {
            kind: MouseEventKind::ScrollDown,
            column: ch_col,
            row: ch_row,
            modifiers: KeyModifiers::NONE,
        }));
        assert_eq!(app.selected_step, 2);

        // Modal hit-gating: open Help modal, click corner outside -> closes modal without firing step 1
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('?'))));
        assert_eq!(app.mode, Mode::Help);
        let _ = draw_text(&mut app, 120, 30);
        // Scroll while Help is open does not change selected_step
        app.handle_event(Event::Mouse(MouseEvent {
            kind: MouseEventKind::ScrollDown,
            column: ch_col,
            row: ch_row,
            modifiers: KeyModifiers::NONE,
        }));
        assert_eq!(app.selected_step, 2);
        // Click outside modal at (0, 0) closes Help without firing background hits
        app.handle_event(Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 0,
            row: 0,
            modifiers: KeyModifiers::NONE,
        }));
        assert_eq!(app.mode, Mode::Normal);
        assert_eq!(app.selected_step, 2);

        // One-click exit from InsertInput saves value AND executes clicked hit
        app.selected_step = 1;
        let _ = draw_text(&mut app, 120, 36);
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('i'))));
        app.handle_event(Event::Paste("one-click-id".to_string()));
        let step0_rect = app
            .hits
            .iter()
            .find(|h| matches!(h.action, HitAction::SelectStep(0)))
            .unwrap()
            .rect;
        app.handle_event(Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: step0_rect.x + 1,
            row: step0_rect.y,
            modifiers: KeyModifiers::NONE,
        }));
        assert_eq!(app.mode, Mode::Normal);
        assert_eq!(app.selected_step, 0);
        assert_eq!(
            app.guide.as_ref().unwrap().steps[1].inputs[0]
                .value
                .as_deref(),
            Some("one-click-id")
        );

        // Palette commands
        app.execute_palette_command("3");
        assert_eq!(app.selected_step, 2);
        app.execute_palette_command("theme tokyo");
        assert_eq!(app.theme_mode, ThemeMode::Carbon);
        assert_eq!(app.store.load_config().theme.as_deref(), Some("carbon"));
        app.execute_palette_command("theme chalk");
        assert_eq!(app.theme_mode, ThemeMode::Chalk);
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('l'))));
        assert_eq!(app.focus, Focus::Deck);
        app.execute_palette_command("mode oled");
        assert_eq!(app.hw_mode, HwMode::Oled);
        assert_eq!(app.focus, Focus::Oled);
        assert_eq!(app.store.load_config().hw_mode.as_deref(), Some("oled"));
        app.execute_palette_command("deck");
        assert_eq!(app.hw_mode, HwMode::Deck);
        assert_eq!(app.focus, Focus::Deck);
        app.execute_palette_command("zen");
        assert!(app.zen_mode);
        let _ = draw_text(&mut app, 120, 36);
        app.execute_palette_command("zen");
        assert!(!app.zen_mode);
        app.execute_palette_command("verify");
        drain_until_idle(&mut app);
        assert_eq!(
            app.guide.as_ref().unwrap().steps[2].status,
            StepStatus::Done
        );

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn confirm_handoff_mouse_hit_gating_and_short_terminal_visibility() {
        let (mut app, dir) = make_test_app("confirm-p0", None);
        app.guide.as_mut().unwrap().steps[1].inputs[0].value = Some("cid-123".to_string());
        app.selected_step = 1;

        // Open ConfirmHandoff with 1 filled input + 1 missing input
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('S'))));
        assert!(matches!(app.mode, Mode::ConfirmHandoff(_)));

        // Short terminal (100x14 -> right_area.height = 10 < 12): OLED takes full right_area
        let short_txt = draw_text(&mut app, 100, 14);
        assert!(short_txt.contains("Confirm handoff to Claude"));
        assert!(short_txt.contains("cid-123"));
        assert!(short_txt.contains("1 empty input remaining"));
        assert!(short_txt.contains("a  Commit"));
        assert!(short_txt.contains("d  Cancel"));
        assert!(short_txt.contains("i  Edit missing"));
        assert_eq!(app.deck_rect, Rect::default());

        // Clicking DECK mode switch cancels ConfirmHandoff AND switches to DECK (no focus trap!)
        let deck_btn = app
            .hits
            .iter()
            .find(|h| matches!(h.action, HitAction::SetHwMode(HwMode::Deck)))
            .unwrap()
            .rect;
        app.handle_event(Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: deck_btn.x + 1,
            row: deck_btn.y,
            modifiers: KeyModifiers::NONE,
        }));
        assert_eq!(app.mode, Mode::Normal);
        assert_eq!(app.hw_mode, HwMode::Deck);

        // Re-open ConfirmHandoff and click EditMissingInput -> jumps directly to missing secret slot
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('S'))));
        let _ = draw_text(&mut app, 120, 36);
        let edit_btn = app
            .hits
            .iter()
            .find(|h| matches!(h.action, HitAction::EditMissingInput))
            .unwrap()
            .rect;
        app.handle_event(Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: edit_btn.x + 1,
            row: edit_btn.y,
            modifiers: KeyModifiers::NONE,
        }));
        assert!(matches!(app.mode, Mode::InsertInput { input_idx: 1, .. }));

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn fault_clears_on_finished_and_tracks_latest_run_order() {
        let exit_code = Arc::new(std::sync::atomic::AtomicI32::new(1));
        let flag = Arc::clone(&exit_code);
        let runner = CommandRunner::with_executor(Arc::new(move |cmd, _, _, _| {
            let code = flag.load(Ordering::Relaxed);
            (
                CommandResult {
                    command: cmd.to_string(),
                    exit_code: code,
                    stdout: if code == 0 {
                        "ok".to_string()
                    } else {
                        String::new()
                    },
                    stderr: if code != 0 {
                        "boom".to_string()
                    } else {
                        String::new()
                    },
                    duration_ms: 5,
                    ran_at: utc_now_iso(),
                },
                false,
            )
        }));

        let (mut app, dir) = make_test_app("fault-order", Some(runner));
        app.selected_step = 2;

        // 1. Failing verify lights Fault E1
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('v'))));
        drain_until_idle(&mut app);
        assert_eq!(app.current_step_fault(), Some(1));

        // 2. Marking step Done clears Fault LED immediately; reopening restores it
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char(' '))));
        assert_eq!(app.current_step_fault(), None);
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char(' '))));
        assert_eq!(app.current_step_fault(), Some(1));

        // 3. Marking Skipped also clears Fault LED
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('s'))));
        assert_eq!(app.current_step_fault(), None);
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('s'))));
        assert_eq!(app.current_step_fault(), Some(1));

        // 4. Passing verify marks Done; reopening and running a FAILING command is NOT masked by old passing verify!
        exit_code.store(0, Ordering::Relaxed);
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('v'))));
        drain_until_idle(&mut app);
        assert_eq!(app.current_step_fault(), None);

        // Reopen step and run a failing command (exit 2)
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char(' '))));
        exit_code.store(2, Ordering::Relaxed);
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('x'))));
        drain_until_idle(&mut app);
        assert_eq!(app.current_step_fault(), Some(2));

        // Press f -> diagnoses exit 2 command and emits HandoffReason::Blocked without marking step Blocked
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('f'))));
        let g = app.guide.as_ref().unwrap();
        assert_eq!(
            g.handoff.as_ref().map(|h| h.reason),
            Some(crate::model::HandoffReason::Blocked)
        );
        assert_eq!(g.steps[2].status, StepStatus::Pending);
        assert!(g
            .handoff
            .as_ref()
            .and_then(|h| h.message.as_deref())
            .is_some_and(|m| m.contains("exit 2")));

        // 5. Subsequent passing command clears the fault!
        exit_code.store(0, Ordering::Relaxed);
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('x'))));
        drain_until_idle(&mut app);
        assert_eq!(app.current_step_fault(), None);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn safe_code_well_click_copies_and_search_palette_one_click_exit() {
        let ran = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&ran);
        let runner = CommandRunner::with_executor(Arc::new(move |cmd, _, _, _| {
            flag.store(true, Ordering::Relaxed);
            (
                CommandResult {
                    command: cmd.to_string(),
                    exit_code: 0,
                    stdout: "ran".to_string(),
                    stderr: String::new(),
                    duration_ms: 1,
                    ran_at: utc_now_iso(),
                },
                false,
            )
        }));
        let (mut app, dir) = make_test_app("safe-well", Some(runner));
        app.selected_step = 2;
        let _ = draw_text(&mut app, 120, 36);

        // Find the CopyText hit for the command block's content (the code well itself)
        let cmd_text = app.guide.as_ref().unwrap().steps[2].items[0]
            .content
            .clone();
        let well_hit = app
            .hits
            .iter()
            .find(|h| matches!(&h.action, HitAction::CopyText { text, .. } if *text == cmd_text))
            .expect("expected CopyText hit on command code well")
            .rect;

        // Clicking inside the command code well MUST copy and NEVER execute
        app.handle_event(Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: well_hit.x,
            row: well_hit.y,
            modifiers: KeyModifiers::NONE,
        }));
        assert!(!app.runner.is_running());
        assert!(!ran.load(Ordering::Relaxed));

        // One-click exit from Search and CommandPalette
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('/'))));
        assert!(matches!(app.mode, Mode::Search { .. }));
        let ch0 = app
            .hits
            .iter()
            .find(|h| matches!(h.action, HitAction::SelectStep(0)))
            .unwrap()
            .rect;
        app.handle_event(Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: ch0.x + 1,
            row: ch0.y,
            modifiers: KeyModifiers::NONE,
        }));
        assert_eq!(app.mode, Mode::Normal);
        assert_eq!(app.selected_step, 0);

        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char(':'))));
        assert!(matches!(app.mode, Mode::CommandPalette { .. }));
        let _ = draw_text(&mut app, 120, 36);
        let ch1 = app
            .hits
            .iter()
            .find(|h| matches!(h.action, HitAction::SelectStep(1)))
            .unwrap()
            .rect;
        app.handle_event(Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: ch1.x + 1,
            row: ch1.y,
            modifiers: KeyModifiers::NONE,
        }));
        assert_eq!(app.mode, Mode::Normal);
        assert_eq!(app.selected_step, 1);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn oled_compose_scroll_ctrl_k_standby_tiny_and_zero_step_guide() {
        let (mut app, dir) = make_test_app("compose-standby", None);
        // Seed enough OLED messages to enable scrolling
        {
            let g = app.guide.as_mut().unwrap();
            for i in 0..12 {
                g.push_message(
                    OledRole::Claude,
                    None,
                    format!("Message line {i} from Claude."),
                );
            }
        }
        let _ = draw_text(&mut app, 120, 28);
        assert!(app.oled_max_scroll > 0);

        // Enter OledCompose, test Ctrl+k and Up/Down/PageUp scrolling
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('m'))));
        app.handle_event(Event::Paste("hello world".to_string()));
        // Move cursor left 5 chars ("hello ") then Ctrl+k kills "world"
        for _ in 0..5 {
            app.handle_event(Event::Key(KeyEvent::from(KeyCode::Left)));
        }
        app.handle_event(Event::Key(KeyEvent::new(
            KeyCode::Char('k'),
            KeyModifiers::CONTROL,
        )));
        assert_eq!(app.oled_composer.text, "hello ");

        let before_scroll = app.oled_scroll;
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::PageUp)));
        assert!(app.oled_scroll < before_scroll);
        assert!(!app.oled_follow);
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::PageDown)));
        assert_eq!(app.oled_scroll, before_scroll);
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Esc)));

        // Search Ctrl+u clear + extended field match (verify)
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('/'))));
        app.handle_event(Event::Paste("auth_sessions".to_string()));
        assert_eq!(app.selected_step, 2);
        app.handle_event(Event::Key(KeyEvent::new(
            KeyCode::Char('u'),
            KeyModifiers::CONTROL,
        )));
        assert_eq!(app.visible_step_indices().len(), 4);
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Esc)));

        // awaiting_agent_since 30s auto-expiry
        app.awaiting_agent_since = Some(Instant::now() - Duration::from_secs(31));
        app.on_tick();
        assert!(app.awaiting_agent_since.is_none());

        // 0-step guide safety
        app.guide.as_mut().unwrap().steps.clear();
        let zero_txt = draw_text(&mut app, 100, 28);
        assert!(zero_txt.contains("0/0"));
        assert!(zero_txt.contains("No steps in this guide yet"));

        // Empty standby at narrow/tiny sizes never panics
        app.guide = None;
        for (w, h) in [(24, 10), (30, 12), (40, 14), (72, 22), (110, 32)] {
            let txt = draw_text(&mut app, w, h);
            assert!(txt.contains("Standby"), "missing standby at {w}x{h}");
        }

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn responsive_patchbay_widths_and_widescreen_framed_cards() {
        let (mut app, dir) = make_test_app("responsive-widths", None);
        app.hw_mode = HwMode::Coop;

        for (w, h, expected_strip_w, expect_full_5row) in [
            (180u16, 52u16, 34u16, true),
            (140, 40, 34, true),
            (120, 36, 30, true),
            (112, 36, 30, true),
            (100, 36, 26, true),
            (92, 30, 26, false),
            (84, 36, 24, true),
            (78, 28, 24, false),
        ] {
            let txt = draw_text(&mut app, w, h);
            assert_eq!(
                app.channels_rect.width, expected_strip_w,
                "unexpected patchbay width at {w}x{h}"
            );
            assert!(txt.contains("◆ stepwise"), "missing ◆ stepwise at {w}x{h}");
            if expect_full_5row {
                assert!(txt.contains("CH 01"), "missing physical CH 01 at {w}x{h}");
            }
            assert!(txt.contains('┌'), "missing seamless top box rim at {w}x{h}");
            assert!(
                txt.contains('│'),
                "missing seamless side box wall at {w}x{h}"
            );
            assert!(
                txt.contains('┕'),
                "missing seamless thick bottom lip corner at {w}x{h}"
            );
            assert!(
                txt.contains('━'),
                "missing seamless thick bottom lip bar at {w}x{h}"
            );
            assert!(
                txt.contains('┏'),
                "missing recessed stopwatch heavy bezel at {w}x{h}"
            );
            assert!(
                txt.contains('┗'),
                "missing recessed stopwatch bottom bezel at {w}x{h}"
            );
            for forbidden in ['▁', '▏', '▘', '▗', '▖', '▝'] {
                assert!(
                    !txt.contains(forbidden),
                    "unexpected block/quadrant border glyph {forbidden:?} at {w}x{h}"
                );
            }
        }

        // Narrow horizontal rack below 78 cols
        let _ = draw_text(&mut app, 72, 26);
        assert_eq!(app.channels_rect.width, 72);
        assert_eq!(app.channels_rect.height, 3);

        let _ = std::fs::remove_dir_all(dir);
    }
}
