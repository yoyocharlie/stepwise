use crate::model::CopyKind;
use crate::ui::app::{palette_suggestion, App, Focus, HitAction, HwMode, Mode, ToastKind};
use crate::ui::text::{
    draw_box_lip_row, draw_box_top_row, draw_heavy_box_bot_row, draw_heavy_box_top_row,
    draw_heavy_rule_row, fill_rect, register_line_hits, render_input_with_cursor,
    render_scope_wave, truncate_display, LineBuilder,
};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::Paragraph;
use ratatui::Frame;
use unicode_width::UnicodeWidthStr;

struct KeycapSpan {
    x: u16,
    total_w: u16,
    btn_bg: Color,
    border_fg: Color,
    lip_fg: Color,
    solid: bool,
    action: Option<HitAction>,
}

fn draw_keycap_caps(
    buf: &mut ratatui::buffer::Buffer,
    cap: &KeycapSpan,
    top_y: u16,
    lip_y: u16,
    no_color: bool,
) {
    if cap.solid && !no_color {
        fill_rect(buf, Rect::new(cap.x, top_y, cap.total_w, 1), cap.btn_bg);
        draw_heavy_rule_row(buf, cap.x, lip_y, cap.total_w, cap.lip_fg, cap.btn_bg);
    } else {
        draw_box_top_row(buf, cap.x, top_y, cap.total_w, cap.border_fg, cap.btn_bg);
        draw_box_lip_row(buf, cap.x, lip_y, cap.total_w, cap.lip_fg, cap.btn_bg);
    }
}

pub fn render_top_plate(frame: &mut Frame, app: &mut App, area: Rect) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let t = app.theme;
    fill_rect(frame.buffer_mut(), area, t.chassis_dark);

    let full_3d = area.height >= 3;
    let face_y = if full_3d { area.y + 1 } else { area.y };
    let face_row = Rect::new(area.x, face_y, area.width, 1);
    let side_w: u16 = if full_3d { 2 } else { 0 };
    let mut lb = LineBuilder::new();
    let base_bg = Style::default().bg(t.chassis_dark);
    let mut keycaps: Vec<KeycapSpan> = Vec::new();

    // 1-cell leading margin + tactile machined brand stamp
    lb.push(" ", base_bg);
    {
        let x = area.x + lb.col();
        let brand = " ◆ stepwise ";
        let total_w = UnicodeWidthStr::width(brand) as u16;
        if full_3d && t.no_color {
            let wall = Style::default().fg(t.ink).bg(t.accent);
            lb.push("│", wall);
            lb.push("◆ stepwise", t.accent_keycap());
            lb.push("│", wall);
        } else {
            lb.push(brand, t.accent_keycap());
        }
        keycaps.push(KeycapSpan {
            x,
            total_w,
            btn_bg: t.accent,
            border_fg: t.ink,
            lip_fg: t.accent_deep,
            solid: true,
            action: None,
        });
    }
    lb.push(" ", base_bg);

    if let Some(ref guide) = app.guide {
        let (done, total) = guide.progress();
        let all_done = guide.all_finished();
        let compact_sw = area.width < 84;
        let show_theme_chip = area.width >= 104;
        let show_zen_chip = area.width >= 112 || (app.zen_mode && area.width >= 88);
        let show_gauge = area.width >= 72;
        let bar_w: usize = if area.width >= 98 { 8 } else { 5 };

        let sw_labels: [(HwMode, &str); 3] = if compact_sw {
            [
                (HwMode::Deck, " DECK "),
                (HwMode::Coop, " CO-OP "),
                (HwMode::Oled, " OLED "),
            ]
        } else {
            [
                (
                    HwMode::Deck,
                    if app.hw_mode == HwMode::Deck {
                        " ■ DECK "
                    } else {
                        " □ DECK "
                    },
                ),
                (
                    HwMode::Coop,
                    if app.hw_mode == HwMode::Coop {
                        " ■ CO-OP "
                    } else {
                        " □ CO-OP "
                    },
                ),
                (
                    HwMode::Oled,
                    if app.hw_mode == HwMode::Oled {
                        " ■ OLED "
                    } else {
                        " □ OLED "
                    },
                ),
            ]
        };

        let theme_chip = format!(" {} ", app.theme_mode.chip_name());
        let zen_chip = if app.zen_mode { " ◫ Zen " } else { " ◫ " };

        // Each 3-row framed switch occupies `│ + label + │` (or `label` when compact 1-row)
        let mut right_w: u16 = sw_labels
            .iter()
            .map(|(_, s)| UnicodeWidthStr::width(*s) as u16 + side_w)
            .sum::<u16>()
            + 2 // 1-space gap between 3 switch caps
            + 1; // trailing right pad
        if show_theme_chip {
            right_w += 1 + UnicodeWidthStr::width(theme_chip.as_str()) as u16 + side_w;
        }
        if show_zen_chip {
            right_w += 1 + UnicodeWidthStr::width(zen_chip) as u16 + side_w;
        }

        let count_str = format!(" {:02}/{:02}", done, total);
        let done_badge = if all_done { " ● Done" } else { "" };
        let gauge_w = if show_gauge {
            2 + bar_w as u16
                + UnicodeWidthStr::width(count_str.as_str()) as u16
                + UnicodeWidthStr::width(done_badge) as u16
        } else {
            0
        };

        let avail_title = area.width.saturating_sub(lb.col() + right_w + gauge_w + 2);
        if avail_title >= 4 {
            let title = truncate_display(&guide.title, avail_title as usize);
            let title_w = UnicodeWidthStr::width(title.as_str()) as u16;
            let title_rect = Rect::new(area.x + lb.col(), face_y, title_w, 1);
            let title_bg = if app.is_hovered(title_rect) {
                t.pad_hover
            } else {
                t.chassis_dark
            };
            lb.push_hit(
                title,
                Style::default()
                    .fg(t.ink)
                    .bg(title_bg)
                    .add_modifier(Modifier::BOLD),
                HitAction::OpenGuidePicker,
            );
        }

        if show_gauge && lb.col() + gauge_w + right_w <= area.width {
            lb.push("  ", base_bg);
            let filled = (done * bar_w).checked_div(total).unwrap_or(0);
            let empty = bar_w.saturating_sub(filled);
            let bar_fg = if all_done { t.ok_ink } else { t.accent };
            if filled > 0 {
                lb.push(
                    "█".repeat(filled),
                    Style::default().fg(bar_fg).bg(t.chassis_dark),
                );
            }
            if empty > 0 {
                lb.push(
                    "░".repeat(empty),
                    Style::default()
                        .fg(if t.is_light { t.pad_border } else { t.bezel })
                        .bg(t.chassis_dark),
                );
            }
            lb.push(count_str, Style::default().fg(t.ink2).bg(t.chassis_dark));
            if all_done {
                lb.push(
                    done_badge,
                    Style::default()
                        .fg(t.ok_ink)
                        .bg(t.chassis_dark)
                        .add_modifier(Modifier::BOLD),
                );
            }
        }

        let target_right_x = area.width.saturating_sub(right_w);
        lb.push_pad_to(target_right_x, ' ', base_bg);

        for (i, (mode, lbl)) in sw_labels.iter().enumerate() {
            if i > 0 {
                lb.push(" ", base_bg);
            }
            let lbl_w = UnicodeWidthStr::width(*lbl) as u16;
            let total_w = lbl_w + side_w;
            let x = area.x + lb.col();
            let hit_rect = Rect::new(
                x,
                if full_3d { area.y } else { face_y },
                total_w,
                if full_3d { 3 } else { 1 },
            );
            let active = app.hw_mode == *mode;
            let hovered = !active && app.is_hovered(hit_rect);
            let action = HitAction::SetHwMode(*mode);

            if active {
                if full_3d {
                    let side_ch = if t.no_color { "│" } else { " " };
                    let side_s = Style::default().fg(t.accent_fg).bg(t.accent);
                    lb.push_hit(side_ch, side_s, action.clone());
                    lb.push_hit(*lbl, t.accent_keycap(), action.clone());
                    lb.push_hit(side_ch, side_s, action.clone());
                } else {
                    lb.push_hit(*lbl, t.accent_keycap(), action.clone());
                }
                keycaps.push(KeycapSpan {
                    x,
                    total_w,
                    btn_bg: t.accent,
                    border_fg: t.ink,
                    lip_fg: t.accent_deep,
                    solid: true,
                    action: Some(action),
                });
            } else {
                let bg = if hovered { t.pad_hover } else { t.pad };
                let rim = if hovered { t.ink } else { t.pad_border };
                let wall_s = Style::default().fg(rim).bg(bg);
                let txt_s = Style::default()
                    .fg(if hovered { t.ink } else { t.ink2 })
                    .bg(bg)
                    .add_modifier(Modifier::BOLD);
                if full_3d {
                    lb.push_hit("│", wall_s, action.clone());
                    lb.push_hit(*lbl, txt_s, action.clone());
                    lb.push_hit("│", wall_s, action.clone());
                } else {
                    lb.push_hit(*lbl, txt_s, action.clone());
                }
                keycaps.push(KeycapSpan {
                    x,
                    total_w,
                    btn_bg: bg,
                    border_fg: rim,
                    lip_fg: t.pad_shadow,
                    solid: false,
                    action: Some(action),
                });
            }
        }

        if show_theme_chip {
            lb.push(" ", base_bg);
            let lbl_w = UnicodeWidthStr::width(theme_chip.as_str()) as u16;
            let total_w = lbl_w + side_w;
            let x = area.x + lb.col();
            let hit_rect = Rect::new(
                x,
                if full_3d { area.y } else { face_y },
                total_w,
                if full_3d { 3 } else { 1 },
            );
            let hovered = app.is_hovered(hit_rect);
            let bg = if hovered { t.pad_hover } else { t.pad };
            let rim = if hovered { t.ink } else { t.pad_border };
            let wall_s = Style::default().fg(rim).bg(bg);
            let txt_s = Style::default()
                .fg(if hovered { t.ink } else { t.ink2 })
                .bg(bg);
            if full_3d {
                lb.push_hit("│", wall_s, HitAction::CycleTheme);
                lb.push_hit(theme_chip, txt_s, HitAction::CycleTheme);
                lb.push_hit("│", wall_s, HitAction::CycleTheme);
            } else {
                lb.push_hit(theme_chip, txt_s, HitAction::CycleTheme);
            }
            keycaps.push(KeycapSpan {
                x,
                total_w,
                btn_bg: bg,
                border_fg: rim,
                lip_fg: t.pad_shadow,
                solid: false,
                action: Some(HitAction::CycleTheme),
            });
        }

        if show_zen_chip {
            lb.push(" ", base_bg);
            let lbl_w = UnicodeWidthStr::width(zen_chip) as u16;
            let total_w = lbl_w + side_w;
            let x = area.x + lb.col();
            let hit_rect = Rect::new(
                x,
                if full_3d { area.y } else { face_y },
                total_w,
                if full_3d { 3 } else { 1 },
            );
            let hovered = !app.zen_mode && app.is_hovered(hit_rect);
            if app.zen_mode {
                if full_3d {
                    let side_ch = if t.no_color { "│" } else { " " };
                    let side_s = Style::default().fg(t.accent_fg).bg(t.accent);
                    lb.push_hit(side_ch, side_s, HitAction::ToggleZen);
                    lb.push_hit(zen_chip, t.accent_keycap(), HitAction::ToggleZen);
                    lb.push_hit(side_ch, side_s, HitAction::ToggleZen);
                } else {
                    lb.push_hit(zen_chip, t.accent_keycap(), HitAction::ToggleZen);
                }
                keycaps.push(KeycapSpan {
                    x,
                    total_w,
                    btn_bg: t.accent,
                    border_fg: t.ink,
                    lip_fg: t.accent_deep,
                    solid: true,
                    action: Some(HitAction::ToggleZen),
                });
            } else {
                let bg = if hovered { t.pad_hover } else { t.pad };
                let rim = if hovered { t.ink } else { t.pad_border };
                let wall_s = Style::default().fg(rim).bg(bg);
                let txt_s = Style::default()
                    .fg(if hovered { t.ink } else { t.ink2 })
                    .bg(bg);
                if full_3d {
                    lb.push_hit("│", wall_s, HitAction::ToggleZen);
                    lb.push_hit(zen_chip, txt_s, HitAction::ToggleZen);
                    lb.push_hit("│", wall_s, HitAction::ToggleZen);
                } else {
                    lb.push_hit(zen_chip, txt_s, HitAction::ToggleZen);
                }
                keycaps.push(KeycapSpan {
                    x,
                    total_w,
                    btn_bg: bg,
                    border_fg: rim,
                    lip_fg: t.pad_shadow,
                    solid: false,
                    action: Some(HitAction::ToggleZen),
                });
            }
        }
        lb.push_pad_to(area.width, ' ', base_bg);
    } else {
        lb.push("Standby", Style::default().fg(t.muted).bg(t.chassis_dark));
        if area.width >= 50 {
            let chip = format!(" {} ", app.theme_mode.chip_name());
            let total_w = UnicodeWidthStr::width(chip.as_str()) as u16 + side_w;
            let target = area.width.saturating_sub(total_w + 1);
            lb.push_pad_to(target, ' ', base_bg);
            let x = area.x + lb.col();
            let hit_rect = Rect::new(
                x,
                if full_3d { area.y } else { face_y },
                total_w,
                if full_3d { 3 } else { 1 },
            );
            let hovered = app.is_hovered(hit_rect);
            let bg = if hovered { t.pad_hover } else { t.pad };
            let rim = if hovered { t.ink } else { t.pad_border };
            let wall_s = Style::default().fg(rim).bg(bg);
            let txt_s = Style::default()
                .fg(if hovered { t.ink } else { t.ink2 })
                .bg(bg);
            if full_3d {
                lb.push_hit("│", wall_s, HitAction::CycleTheme);
                lb.push_hit(chip, txt_s, HitAction::CycleTheme);
                lb.push_hit("│", wall_s, HitAction::CycleTheme);
            } else {
                lb.push_hit(chip, txt_s, HitAction::CycleTheme);
            }
            keycaps.push(KeycapSpan {
                x,
                total_w,
                btn_bg: bg,
                border_fg: rim,
                lip_fg: t.pad_shadow,
                solid: false,
                action: Some(HitAction::CycleTheme),
            });
        }
        lb.push_pad_to(area.width, ' ', base_bg);
    }

    let vl = lb.finish();
    register_line_hits(
        &mut app.hits,
        face_row.x,
        face_row.y,
        face_row.width,
        &vl.hits,
    );
    frame.render_widget(Paragraph::new(vl.line), face_row);

    // Draw top caps (row 0) and thick extruded bottom lips (row 2) for every top-plate hardware switch
    if full_3d {
        let buf = frame.buffer_mut();
        for cap in &keycaps {
            draw_keycap_caps(buf, cap, area.y, area.y + 2, t.no_color);
            if let Some(ref action) = cap.action {
                app.hits.push(crate::ui::app::HitRegion {
                    rect: Rect::new(cap.x, area.y, cap.total_w, 3),
                    action: action.clone(),
                });
            }
        }
        if area.height >= 4 {
            draw_heavy_rule_row(
                frame.buffer_mut(),
                area.x,
                area.y + 3,
                area.width,
                t.bezel,
                t.chassis_dark,
            );
        }
    } else if area.height >= 2 {
        draw_heavy_rule_row(
            frame.buffer_mut(),
            area.x,
            area.y + 1,
            area.width,
            t.bezel,
            t.chassis_dark,
        );
    }
}

pub fn render_footplate(frame: &mut Frame, app: &mut App, area: Rect) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let t = app.theme;

    // Row 0: bezel seam OR recessed OLED command/search bar
    let row0 = Rect::new(area.x, area.y, area.width, 1);
    match &app.mode {
        Mode::CommandPalette { buffer, cursor } => {
            fill_rect(frame.buffer_mut(), row0, t.oled_bg);
            let mut lb = LineBuilder::new();
            let oled = Style::default().bg(t.oled_bg);
            lb.push(
                " :",
                Style::default()
                    .fg(t.accent_oled)
                    .bg(t.oled_bg)
                    .add_modifier(Modifier::BOLD),
            );
            let hint_str = if let Some((cmd, desc)) = palette_suggestion(buffer) {
                format!(" Tab  {cmd}  {desc} ")
            } else {
                " :help  :mode  :theme  :verify  :q ".to_string()
            };
            let show_hint = area.width >= 56;
            let hint_w = if show_hint {
                (UnicodeWidthStr::width(hint_str.as_str()) as u16).min(area.width / 2)
            } else {
                0
            };
            let field_w = area.width.saturating_sub(lb.col() + hint_w + 2) as usize;
            let (before, after) = render_input_with_cursor(buffer, *cursor, false, field_w.max(6));
            lb.push(before, Style::default().fg(t.oled_ink).bg(t.oled_bg));
            lb.push(
                "█",
                Style::default()
                    .fg(t.accent_oled)
                    .bg(t.oled_bg)
                    .add_modifier(Modifier::BOLD),
            );
            lb.push(after, Style::default().fg(t.oled_ink).bg(t.oled_bg));
            if show_hint && hint_w > 0 {
                let target = area.width.saturating_sub(hint_w);
                lb.push_pad_to(target, ' ', oled);
                lb.push(
                    truncate_display(&hint_str, hint_w as usize),
                    Style::default().fg(t.oled_muted).bg(t.oled_bg),
                );
            }
            lb.push_pad_to(area.width, ' ', oled);
            frame.render_widget(Paragraph::new(lb.finish().line), row0);
        }
        Mode::Search { query } => {
            fill_rect(frame.buffer_mut(), row0, t.oled_bg);
            let matches = app.visible_step_indices().len();
            let count_str = format!(" {matches} match{} ", if matches == 1 { "" } else { "es" });
            let count_w = UnicodeWidthStr::width(count_str.as_str()) as u16;
            let mut lb = LineBuilder::new();
            let oled = Style::default().bg(t.oled_bg);
            lb.push(
                " /",
                Style::default()
                    .fg(t.accent_oled)
                    .bg(t.oled_bg)
                    .add_modifier(Modifier::BOLD),
            );
            let field_w = area.width.saturating_sub(lb.col() + count_w + 2) as usize;
            let (before, after) =
                render_input_with_cursor(query, query.len(), false, field_w.max(4));
            lb.push(before, Style::default().fg(t.oled_ink).bg(t.oled_bg));
            lb.push(
                "█",
                Style::default()
                    .fg(t.accent_oled)
                    .bg(t.oled_bg)
                    .add_modifier(Modifier::BOLD),
            );
            lb.push(after, Style::default().fg(t.oled_ink).bg(t.oled_bg));
            let target = area.width.saturating_sub(count_w);
            lb.push_pad_to(target, ' ', oled);
            lb.push(count_str, Style::default().fg(t.oled_muted).bg(t.oled_bg));
            frame.render_widget(Paragraph::new(lb.finish().line), row0);
        }
        _ => {
            draw_heavy_rule_row(
                frame.buffer_mut(),
                row0.x,
                row0.y,
                row0.width,
                t.bezel,
                t.chassis_dark,
            );
        }
    }

    if area.height < 2 {
        return;
    }

    // Row 1: context-aware lowercase-verb hints + right-aligned toast or status
    let row1 = Rect::new(area.x, area.y + 1, area.width, 1);
    fill_rect(frame.buffer_mut(), row1, t.chassis_dark);
    let base_bg = Style::default().bg(t.chassis_dark);

    let (status_text, status_style) = if let Some((msg, kind)) = app.active_toast() {
        let (prefix, fg) = match kind {
            ToastKind::Success => ("● ", t.ok_ink),
            ToastKind::Warn => ("▲ ", t.warn_ink),
            ToastKind::Error => ("▲ ", t.err_ink),
            ToastKind::Info => ("● ", t.accent),
        };
        (
            format!("{prefix}{msg}"),
            Style::default()
                .fg(fg)
                .bg(t.chassis_dark)
                .add_modifier(Modifier::BOLD),
        )
    } else if app.runner.is_running() {
        (
            "● Running…  Esc cancel".to_string(),
            Style::default()
                .fg(t.accent)
                .bg(t.chassis_dark)
                .add_modifier(Modifier::BOLD),
        )
    } else if app.awaiting_agent_since.is_some() {
        (
            "● Waiting for Claude…".to_string(),
            Style::default().fg(t.ok_ink).bg(t.chassis_dark),
        )
    } else if app.is_recently_synced() {
        (
            "● Synced".to_string(),
            Style::default().fg(t.ok_ink).bg(t.chassis_dark),
        )
    } else {
        (
            "Ready".to_string(),
            Style::default().fg(t.muted).bg(t.chassis_dark),
        )
    };

    let max_status_w = (area.width / 2).max(16) as usize;
    let status_trimmed = truncate_display(&status_text, max_status_w);
    let status_w = UnicodeWidthStr::width(status_trimmed.as_str()) as u16 + 1;

    let hints: Vec<(String, &'static str, Option<HitAction>)> = match &app.mode {
        Mode::InsertInput { .. } => vec![
            ("Tab".into(), "next", None),
            ("Ctrl+r".into(), "reveal", None),
            ("Enter".into(), "save", None),
            ("Esc".into(), "done", None),
        ],
        Mode::OledCompose => vec![
            ("Enter".into(), "send", None),
            ("Up/Down".into(), "scroll", None),
            ("Esc".into(), "keep draft", None),
        ],
        Mode::ConfirmHandoff(_) => vec![
            ("a".into(), "commit", Some(HitAction::ApproveHandoff)),
            ("d".into(), "cancel", Some(HitAction::CancelHandoff)),
            ("i".into(), "edit input", Some(HitAction::EditMissingInput)),
        ],
        Mode::CommandPalette { .. } => vec![
            ("Tab".into(), "complete", None),
            ("Enter".into(), "run", None),
            ("Esc".into(), "cancel", None),
        ],
        Mode::Search { .. } => vec![
            ("Ctrl+n/p".into(), "match", None),
            ("Enter".into(), "select", None),
            ("Esc".into(), "close", None),
        ],
        Mode::GuidePicker { .. } => vec![
            ("j/k".into(), "select", None),
            ("Enter".into(), "open", None),
            ("Esc".into(), "close", None),
        ],
        Mode::EditNote { .. } => vec![
            ("Enter".into(), "save", None),
            ("Esc".into(), "cancel", None),
            ("Ctrl+u".into(), "clear", None),
        ],
        Mode::Help => vec![
            ("j/k".into(), "scroll", None),
            ("Esc".into(), "close", Some(HitAction::CloseModal)),
        ],
        Mode::Normal => {
            if app.guide.is_none() {
                vec![
                    ("d".into(), "load demo", Some(HitAction::LoadDemo)),
                    ("t".into(), "faceplate", Some(HitAction::CycleTheme)),
                    ("?".into(), "controls", Some(HitAction::ToggleHelp)),
                    ("q".into(), "quit", None),
                ]
            } else if app.hw_mode == HwMode::Oled {
                vec![
                    ("m".into(), "message", Some(HitAction::FocusOledCompose)),
                    ("j/k".into(), "scroll", None),
                    (
                        "Tab".into(),
                        "deck",
                        Some(HitAction::SetHwMode(HwMode::Deck)),
                    ),
                    ("S".into(), "send", Some(HitAction::RequestHandoff)),
                    ("?".into(), "help", Some(HitAction::ToggleHelp)),
                ]
            } else {
                let mut h: Vec<(String, &'static str, Option<HitAction>)> = Vec::new();
                if app.current_step_fault().is_some() {
                    h.push(("f".into(), "fix", Some(HitAction::DiagnoseFault)));
                }
                let action_len = app.current_action_items().len();
                if let Some(step) = app.current_step() {
                    if !step.inputs.is_empty() {
                        h.push(("i".into(), "input", None));
                        h.push(("S".into(), "send", Some(HitAction::RequestHandoff)));
                    } else if step.verify.is_some()
                        || step.items.iter().any(|it| it.kind == CopyKind::Command)
                    {
                        h.push(("x".into(), "run", None));
                        if step.verify.is_some() {
                            h.push(("v".into(), "verify", Some(HitAction::RunVerify)));
                        }
                    } else if action_len == 1 {
                        h.push(("1".into(), "pad", None));
                    } else if action_len > 1 {
                        h.push((format!("1-{}", action_len.min(9)), "pad", None));
                    }
                }
                let nav_verb = match app.focus {
                    Focus::Channels => "channel",
                    Focus::Deck => "pad",
                    Focus::Oled => "scroll",
                };
                h.push(("j/k".into(), nav_verb, None));
                h.push(("Space".into(), "done", Some(HitAction::ToggleDone)));
                h.push(("m".into(), "message", Some(HitAction::FocusOledCompose)));
                h.push(("Tab".into(), "mode", None));
                h.push(("?".into(), "help", Some(HitAction::ToggleHelp)));
                h
            }
        }
    };

    let mut lb = LineBuilder::new();
    lb.push(" ", base_bg);
    let hint_budget = area.width.saturating_sub(status_w + 2);
    for (idx, (k, desc, action)) in hints.iter().enumerate() {
        let sep_w = if idx > 0 { 2u16 } else { 0 };
        let pair_w = sep_w
            + UnicodeWidthStr::width(k.as_str()) as u16
            + 1
            + UnicodeWidthStr::width(*desc) as u16;
        if lb.col() + pair_w > hint_budget {
            break;
        }
        if idx > 0 {
            lb.push("  ", base_bg);
        }
        let k_style = Style::default()
            .fg(t.ink)
            .bg(t.chassis_dark)
            .add_modifier(Modifier::BOLD);
        let d_style = Style::default().fg(t.muted).bg(t.chassis_dark);
        if let Some(act) = action {
            lb.push_hit(k.clone(), k_style, act.clone());
            lb.push_hit(" ", base_bg, act.clone());
            lb.push_hit(*desc, d_style, act.clone());
        } else {
            lb.push(k.clone(), k_style);
            lb.push(" ", base_bg);
            lb.push(*desc, d_style);
        }
    }

    let status_x = area.width.saturating_sub(status_w);
    lb.push_pad_to(status_x, ' ', base_bg);
    lb.push(status_trimmed, status_style);
    lb.push_pad_to(area.width, ' ', base_bg);

    let vl = lb.finish();
    register_line_hits(&mut app.hits, row1.x, row1.y, row1.width, &vl.hits);
    frame.render_widget(Paragraph::new(vl.line), row1);
}

pub fn render_empty_standby(frame: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme;
    fill_rect(frame.buffer_mut(), area, t.chassis);
    if area.width < 12 || area.height < 4 {
        return;
    }

    let bay_w = area.width.saturating_sub(2).min(74);
    let max_bay_h = area.height.saturating_sub(4).max(2).min(area.height);
    let bay_h = 8u16.min(max_bay_h);
    let has_btns = area.height >= bay_h + 4;
    let total_block_h = if has_btns { bay_h + 4 } else { bay_h };
    let top_y = area.y + area.height.saturating_sub(total_block_h) / 2;
    let bay_x = area.x + area.width.saturating_sub(bay_w) / 2;
    let bay = Rect::new(bay_x, top_y, bay_w, bay_h);

    // Seamless machined recessed OLED bay (supports compact standby down to bay_h >= 2)
    if bay.height >= 2 {
        let bezel_s = Style::default().fg(t.bezel).bg(t.oled_bg);
        draw_heavy_box_top_row(
            frame.buffer_mut(),
            bay.x,
            bay.y,
            bay.width,
            t.bezel,
            t.oled_bg,
        );
        let inner_h = bay.height.saturating_sub(2);
        let interior_w = bay.width.saturating_sub(2);
        if inner_h > 0 && interior_w >= 8 {
            let inner = Rect::new(bay.x, bay.y + 1, bay.width, inner_h);
            let oled = Style::default().bg(t.oled_bg);
            let mut lines = Vec::new();

            // Row 0: Status row
            {
                let mut lb = LineBuilder::new();
                lb.push("┃", bezel_s);
                lb.push("  ● ", Style::default().fg(t.accent_oled).bg(t.oled_bg));
                lb.push(
                    "Standby",
                    Style::default()
                        .fg(t.oled_ink)
                        .bg(t.oled_bg)
                        .add_modifier(Modifier::BOLD),
                );
                let right = "IDLE  ";
                let right_w = UnicodeWidthStr::width(right) as u16;
                if lb.col() + right_w < bay.width.saturating_sub(1) {
                    lb.push_pad_to(bay.width.saturating_sub(right_w + 1), ' ', oled);
                    lb.push(right, Style::default().fg(t.oled_muted).bg(t.oled_bg));
                }
                lb.push_pad_to(bay.width.saturating_sub(1), ' ', oled);
                lb.push("┃", bezel_s);
                lines.push(lb.finish().line);
            }

            if inner_h >= 5 {
                let mut blank = LineBuilder::new();
                blank.push("┃", bezel_s);
                blank.push_pad_to(bay.width.saturating_sub(1), ' ', oled);
                blank.push("┃", bezel_s);
                lines.push(blank.finish().line);
            }

            // Calm primary copy
            if inner_h >= 2 {
                let msg = truncate_display(
                    "Waiting for instructions from Claude Code.",
                    interior_w.saturating_sub(4) as usize,
                );
                let mut lb = LineBuilder::new();
                lb.push("┃", bezel_s);
                lb.push("  ", oled);
                lb.push(
                    msg,
                    Style::default()
                        .fg(t.oled_ink)
                        .bg(t.oled_bg)
                        .add_modifier(Modifier::BOLD),
                );
                lb.push_pad_to(bay.width.saturating_sub(1), ' ', oled);
                lb.push("┃", bezel_s);
                lines.push(lb.finish().line);
            }

            // Sub-copy highlighting /stepwise and stepwise load --open in led_ok
            if inner_h >= 3 {
                let full_w = interior_w.saturating_sub(4) as usize;
                let mut lb = LineBuilder::new();
                lb.push("┃", bezel_s);
                lb.push("  ", oled);
                if full_w >= 68 {
                    let muted = Style::default().fg(t.oled_muted).bg(t.oled_bg);
                    let hi = Style::default()
                        .fg(t.led_ok)
                        .bg(t.oled_bg)
                        .add_modifier(Modifier::BOLD);
                    lb.push("Run ", muted);
                    lb.push("/stepwise", hi);
                    lb.push(" in Claude Code or pipe JSON into ", muted);
                    lb.push("stepwise load --open", hi);
                    lb.push(".", muted);
                } else {
                    let sub = truncate_display("Run /stepwise or stepwise load --open.", full_w);
                    lb.push(sub, Style::default().fg(t.led_ok).bg(t.oled_bg));
                }
                lb.push_pad_to(bay.width.saturating_sub(1), ' ', oled);
                lb.push("┃", bezel_s);
                lines.push(lb.finish().line);
            }

            if inner_h >= 6 {
                let mut blank = LineBuilder::new();
                blank.push("┃", bezel_s);
                blank.push_pad_to(bay.width.saturating_sub(1), ' ', oled);
                blank.push("┃", bezel_s);
                lines.push(blank.finish().line);
            }

            // Live idle Braille scope directly above bottom bezel
            if inner_h >= 4 {
                let wave_w = interior_w.saturating_sub(4).max(4) as usize;
                let wave = render_scope_wave(app.tick, false, false, wave_w);
                let mut lb = LineBuilder::new();
                lb.push("┃", bezel_s);
                lb.push("  ", oled);
                lb.push(wave, Style::default().fg(t.oled_rule).bg(t.oled_bg));
                lb.push_pad_to(bay.width.saturating_sub(1), ' ', oled);
                lb.push("┃", bezel_s);
                lines.push(lb.finish().line);
            }

            lines.truncate(inner_h as usize);
            frame.render_widget(Paragraph::new(lines), inner);
        }

        draw_heavy_box_bot_row(
            frame.buffer_mut(),
            bay.x,
            bay.y + bay.height - 1,
            bay.width,
            t.bezel,
            t.oled_bg,
        );
    }

    if !has_btns {
        return;
    }

    // 3-row filled-box physical keycaps below OLED bay
    let rim_y = bay.y + bay.height + 1;
    let btn_y = rim_y + 1;
    let lip_y = btn_y + 1;
    if lip_y >= area.y + area.height {
        return;
    }

    let b1 = " d  Load demo guide ";
    let b2 = " t  Faceplate ";
    let b3 = " ?  Controls ";
    let b1_w = UnicodeWidthStr::width(b1) as u16 + 2;
    let b2_w = UnicodeWidthStr::width(b2) as u16 + 2;
    let b3_w = UnicodeWidthStr::width(b3) as u16 + 2;

    let show_b3 = b1_w + 2 + b2_w + 2 + b3_w <= area.width;
    let show_b2 = b1_w + 2 + b2_w <= area.width;
    if b1_w > area.width {
        return;
    }

    let total_w = if show_b3 {
        b1_w + 2 + b2_w + 2 + b3_w
    } else if show_b2 {
        b1_w + 2 + b2_w
    } else {
        b1_w
    };
    let start_x = area.x + area.width.saturating_sub(total_w) / 2;

    let mut lb = LineBuilder::new();
    let ch = Style::default().bg(t.chassis);
    let mut caps: Vec<KeycapSpan> = Vec::new();

    // Primary solid orange physical keycap
    {
        let x = start_x;
        let side_ch = if t.no_color { "│" } else { " " };
        let side_s = Style::default().fg(t.accent_fg).bg(t.accent);
        lb.push_hit(side_ch, side_s, HitAction::LoadDemo);
        lb.push_hit(b1, t.accent_keycap(), HitAction::LoadDemo);
        lb.push_hit(side_ch, side_s, HitAction::LoadDemo);
        caps.push(KeycapSpan {
            x,
            total_w: b1_w,
            btn_bg: t.accent,
            border_fg: t.ink,
            lip_fg: t.accent_deep,
            solid: true,
            action: Some(HitAction::LoadDemo),
        });
    }

    if show_b2 {
        lb.push("  ", ch);
        let x = start_x + b1_w + 2;
        let hit_r = Rect::new(x, rim_y, b2_w, 3);
        let hov = app.is_hovered(hit_r);
        let bg = if hov { t.pad_hover } else { t.pad };
        let rim = if hov { t.ink } else { t.pad_border };
        let wall_s = Style::default().fg(rim).bg(bg);
        lb.push_hit("│", wall_s, HitAction::CycleTheme);
        lb.push_hit(
            b2,
            Style::default()
                .fg(t.ink)
                .bg(bg)
                .add_modifier(Modifier::BOLD),
            HitAction::CycleTheme,
        );
        lb.push_hit("│", wall_s, HitAction::CycleTheme);
        caps.push(KeycapSpan {
            x,
            total_w: b2_w,
            btn_bg: bg,
            border_fg: rim,
            lip_fg: t.pad_shadow,
            solid: false,
            action: Some(HitAction::CycleTheme),
        });
    }

    if show_b3 {
        lb.push("  ", ch);
        let x = start_x + b1_w + 2 + b2_w + 2;
        let hit_r = Rect::new(x, rim_y, b3_w, 3);
        let hov = app.is_hovered(hit_r);
        let bg = if hov { t.pad_hover } else { t.pad };
        let rim = if hov { t.ink } else { t.pad_border };
        let wall_s = Style::default().fg(rim).bg(bg);
        lb.push_hit("│", wall_s, HitAction::ToggleHelp);
        lb.push_hit(
            b3,
            Style::default().fg(if hov { t.ink } else { t.ink2 }).bg(bg),
            HitAction::ToggleHelp,
        );
        lb.push_hit("│", wall_s, HitAction::ToggleHelp);
        caps.push(KeycapSpan {
            x,
            total_w: b3_w,
            btn_bg: bg,
            border_fg: rim,
            lip_fg: t.pad_shadow,
            solid: false,
            action: Some(HitAction::ToggleHelp),
        });
    }

    let vl = lb.finish();
    let btn_row = Rect::new(start_x, btn_y, total_w, 1);
    register_line_hits(&mut app.hits, btn_row.x, btn_row.y, btn_row.width, &vl.hits);
    frame.render_widget(Paragraph::new(vl.line), btn_row);

    let buf = frame.buffer_mut();
    for cap in &caps {
        draw_keycap_caps(buf, cap, rim_y, lip_y, t.no_color);
        if let Some(ref action) = cap.action {
            app.hits.push(crate::ui::app::HitRegion {
                rect: Rect::new(cap.x, rim_y, cap.total_w, 3),
                action: action.clone(),
            });
        }
    }
}
