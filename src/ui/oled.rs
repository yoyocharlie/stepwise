use crate::model::{Guide, OledMessage, OledRole};
use crate::ui::app::{App, HitAction, HitRegion, HwMode, Mode, PendingHandoff};
use crate::ui::text::{
    draw_heavy_rule_row, draw_light_rule_row, fill_rect, register_line_hits,
    render_input_with_cursor, truncate_display, wrap_text, LineBuilder, VirtualLine,
};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState};
use ratatui::Frame;
use std::path::Path;
use unicode_width::UnicodeWidthStr;

/// Builds the non-mutating OLED message stream for display with zero duplicates.
/// Hydrates `guide.summary` once when present and not already represented, plus legacy
/// `agent_note`, failed `last_output`, and `handoff` for guides without `messages`.
pub fn build_view_messages(guide: &Guide) -> Vec<OledMessage> {
    if guide.messages.is_empty() {
        let mut out = Vec::new();
        let mut next_id = 1u64;
        let loaded_text = if let Some(summary) = guide
            .summary
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            format!(
                "Loaded '{}' ({} step{}). {summary}",
                guide.title,
                guide.steps.len(),
                if guide.steps.len() == 1 { "" } else { "s" }
            )
        } else {
            format!(
                "Loaded '{}' ({} step{}).",
                guide.title,
                guide.steps.len(),
                if guide.steps.len() == 1 { "" } else { "s" }
            )
        };
        out.push(OledMessage {
            id: next_id,
            role: OledRole::Sys,
            step_id: None,
            text: loaded_text,
            timestamp: guide.updated_at.clone(),
        });
        next_id += 1;

        for (idx, step) in guide.steps.iter().enumerate() {
            if let Some(note) = step
                .agent_note
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                out.push(OledMessage {
                    id: next_id,
                    role: OledRole::Claude,
                    step_id: Some(step.id.clone()),
                    text: note.to_string(),
                    timestamp: guide.updated_at.clone(),
                });
                next_id += 1;
            }
            if let Some(ref res) = step.last_output {
                if res.exit_code != 0 {
                    out.push(OledMessage {
                        id: next_id,
                        role: OledRole::Fault,
                        step_id: Some(step.id.clone()),
                        text: format!(
                            "Step {:02} exited {}. Press f to ask Claude to fix.",
                            idx + 1,
                            res.exit_code
                        ),
                        timestamp: res.ran_at.clone(),
                    });
                    next_id += 1;
                }
            }
        }
        if let Some(ref handoff) = guide.handoff {
            if let Some(msg) = handoff
                .message
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                out.push(OledMessage {
                    id: next_id,
                    role: OledRole::User,
                    step_id: handoff.step_id.clone(),
                    text: msg.to_string(),
                    timestamp: handoff.timestamp.clone(),
                });
            }
        }
        return out;
    }

    let mut out = guide.messages.clone();
    // Surface guide.summary cleanly on the first sys header when not already present
    if let Some(summary) = guide
        .summary
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let already_shown = out.iter().any(|m| m.text.contains(summary));
        if !already_shown {
            if let Some(first) = out.first_mut().filter(|m| m.role == OledRole::Sys) {
                first.text = format!("{} {summary}", first.text);
            } else {
                out.insert(
                    0,
                    OledMessage {
                        id: 0,
                        role: OledRole::Sys,
                        step_id: None,
                        text: summary.to_string(),
                        timestamp: guide.updated_at.clone(),
                    },
                );
            }
        }
    }

    let mut next_id = out
        .iter()
        .map(|m| m.id)
        .max()
        .unwrap_or(0)
        .saturating_add(1);
    for step in &guide.steps {
        if let Some(note) = step
            .agent_note
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let already_logged = out.iter().any(|m| {
                m.role == OledRole::Claude
                    && m.step_id.as_deref() == Some(step.id.as_str())
                    && m.text.trim() == note
            });
            if !already_logged {
                let is_initial_demo_note = guide.id == "demo-github-oauth"
                    && step.id == "register-app"
                    && out.iter().any(|m| {
                        m.role == OledRole::Claude && m.step_id.as_deref() == Some("register-app")
                    });
                if !is_initial_demo_note {
                    out.push(OledMessage {
                        id: next_id,
                        role: OledRole::Claude,
                        step_id: Some(step.id.clone()),
                        text: note.to_string(),
                        timestamp: guide.updated_at.clone(),
                    });
                    next_id += 1;
                }
            }
        }
    }
    out
}

fn shorten_cwd(cwd: &str) -> String {
    if let Ok(home) = std::env::var("HOME") {
        if !home.is_empty() && cwd.starts_with(&home) {
            let rel = cwd.strip_prefix(&home).unwrap_or("");
            if rel.is_empty() {
                return "~".to_string();
            }
            let pretty = format!("~{rel}");
            if UnicodeWidthStr::width(pretty.as_str()) <= 24 {
                return pretty;
            }
        }
    }
    Path::new(cwd)
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| format!("…/{n}"))
        .unwrap_or_else(|| truncate_display(cwd, 20))
}

pub fn render_oled_ticker(frame: &mut Frame, app: &mut App, area: Rect) {
    if area.width < 10 || area.height == 0 {
        return;
    }
    let t = app.theme;

    if area.height >= 2 {
        draw_heavy_rule_row(
            frame.buffer_mut(),
            area.x,
            area.y,
            area.width,
            t.bezel,
            t.chassis,
        );
    }

    let row_y = if area.height >= 2 { area.y + 1 } else { area.y };
    let row = Rect::new(area.x, row_y, area.width, 1);
    fill_rect(frame.buffer_mut(), row, t.oled_bg);

    let last_msg = app
        .guide
        .as_ref()
        .and_then(|g| build_view_messages(g).into_iter().last());
    let has_fault =
        app.any_step_fault() || last_msg.as_ref().is_some_and(|m| m.role == OledRole::Fault);

    let open_chip = " Tab  Open OLED ▴ ";
    let open_w = UnicodeWidthStr::width(open_chip) as u16;
    let mut lb = LineBuilder::new();
    let oled = Style::default().bg(t.oled_bg);

    lb.push(
        " ● ",
        Style::default()
            .fg(if has_fault { t.led_err } else { t.accent_oled })
            .bg(t.oled_bg),
    );
    lb.push(
        "Claude  ",
        Style::default()
            .fg(t.accent_oled)
            .bg(t.oled_bg)
            .add_modifier(Modifier::BOLD),
    );

    let preview_avail = area.width.saturating_sub(lb.col() + open_w + 1) as usize;
    let preview_text = last_msg
        .as_ref()
        .map(|m| m.text.as_str())
        .unwrap_or("Standby");
    let preview_fg = if last_msg.as_ref().is_some_and(|m| m.role == OledRole::Fault) {
        t.led_err
    } else {
        t.oled_muted
    };
    lb.push(
        truncate_display(preview_text, preview_avail),
        Style::default().fg(preview_fg).bg(t.oled_bg),
    );
    lb.push_pad_to(area.width.saturating_sub(open_w), ' ', oled);
    lb.push(
        open_chip,
        Style::default()
            .fg(t.led_ok)
            .bg(t.oled_bg)
            .add_modifier(Modifier::BOLD),
    );

    frame.render_widget(Paragraph::new(lb.finish().line), row);
    app.hits.push(HitRegion {
        rect: area,
        action: HitAction::SetHwMode(HwMode::Coop),
    });
}

pub fn render_oled_panel(frame: &mut Frame, app: &mut App, area: Rect) {
    if area.width < 12 || area.height < 4 {
        return;
    }
    let t = app.theme;
    fill_rect(frame.buffer_mut(), area, t.oled_bg);

    app.hits.push(HitRegion {
        rect: area,
        action: HitAction::FocusOled,
    });

    // Row 0: crisp heavy horizontal instrument divider when split below Deck
    let has_top_seam = app.hw_mode != HwMode::Oled;
    if has_top_seam {
        draw_heavy_rule_row(
            frame.buffer_mut(),
            area.x,
            area.y,
            area.width,
            t.bezel,
            t.chassis,
        );
    }

    // OLED header strip with power/fault/sync LED + linked channel + optional cwd + mode switch
    let hdr_y = if has_top_seam { area.y + 1 } else { area.y };
    let hdr_rect = Rect::new(area.x, hdr_y, area.width, 1);
    fill_rect(frame.buffer_mut(), hdr_rect, t.oled_panel);
    {
        let toggle_lbl = if app.hw_mode == HwMode::Oled {
            " Shift+Tab  Split "
        } else {
            " Tab  Full OLED "
        };
        let toggle_target = if app.hw_mode == HwMode::Oled {
            HwMode::Coop
        } else {
            HwMode::Oled
        };
        let toggle_w = UnicodeWidthStr::width(toggle_lbl) as u16;

        let led_fg = if app.any_step_fault() {
            t.led_err
        } else if app.awaiting_agent_since.is_some() {
            t.led_ok
        } else {
            t.accent_oled
        };

        let cwd_tag = app
            .guide
            .as_ref()
            .and_then(|g| g.cwd.as_deref())
            .filter(|c| !c.trim().is_empty())
            .map(|c| format!("  {}", shorten_cwd(c)));
        let cwd_w = cwd_tag
            .as_deref()
            .map(|s| UnicodeWidthStr::width(s) as u16)
            .unwrap_or(0);
        let show_cwd = cwd_w > 0 && area.width >= 74;

        let mut lb = LineBuilder::new();
        let panel = Style::default().bg(t.oled_panel);
        lb.push(" ● ", Style::default().fg(led_fg).bg(t.oled_panel));
        lb.push(
            "Claude  ",
            Style::default()
                .fg(t.accent_oled)
                .bg(t.oled_panel)
                .add_modifier(Modifier::BOLD),
        );

        let right_reserve = toggle_w + if show_cwd { cwd_w + 1 } else { 1 };
        let sub_avail = area.width.saturating_sub(lb.col() + right_reserve) as usize;
        if app.awaiting_agent_since.is_some() {
            lb.push(
                truncate_display("Waiting for reply…", sub_avail),
                Style::default().fg(t.led_ok).bg(t.oled_panel),
            );
        } else if let Some(step) = app.current_step() {
            let link = format!("Linked to {:02}  {}", app.selected_step + 1, step.title);
            lb.push(
                truncate_display(&link, sub_avail),
                Style::default().fg(t.oled_muted).bg(t.oled_panel),
            );
        }

        if show_cwd {
            if let Some(tag) = cwd_tag {
                let cwd_x = area.width.saturating_sub(toggle_w + cwd_w + 1);
                if lb.col() < cwd_x {
                    lb.push_pad_to(cwd_x, ' ', panel);
                    lb.push(tag, Style::default().fg(t.oled_muted).bg(t.oled_panel));
                }
            }
        }

        lb.push_pad_to(area.width.saturating_sub(toggle_w), ' ', panel);
        lb.push_hit(
            toggle_lbl,
            Style::default().fg(t.oled_muted).bg(t.oled_panel),
            HitAction::SetHwMode(toggle_target),
        );

        let vl = lb.finish();
        register_line_hits(
            &mut app.hits,
            hdr_rect.x,
            hdr_rect.y,
            hdr_rect.width,
            &vl.hits,
        );
        frame.render_widget(Paragraph::new(vl.line), hdr_rect);
    }

    // Bottom composer row (1 row) + crisp hairline divider directly above when not showing confirm tray
    let composer_y = area.y + area.height - 1;
    let composer_rect = Rect::new(area.x, composer_y, area.width, 1);

    // Optional inline ConfirmHandoff tray directly above composer
    let pending = match &app.mode {
        Mode::ConfirmHandoff(p) => Some(p.clone()),
        _ => None,
    };
    let top_chrome_h: u16 = if has_top_seam { 2 } else { 1 };
    let show_composer_rule = pending.is_none() && area.height >= 10;
    let bot_chrome_h: u16 = if show_composer_rule { 2 } else { 1 };

    let avail_mid_h = area.height.saturating_sub(top_chrome_h + bot_chrome_h);
    let confirm_h = if let Some(ref p) = pending {
        let warn_extra = usize::from(p.missing_inputs_count > 0);
        let wanted = (3 + p.preview_lines.len().min(4) + warn_extra) as u16;
        wanted.min(avail_mid_h)
    } else {
        0
    };

    let log_y = area.y + top_chrome_h;
    let log_h = avail_mid_h.saturating_sub(confirm_h);

    // Render scrollable OLED message log
    if log_h > 0 {
        let log_rect = Rect::new(area.x, log_y, area.width, log_h);
        render_oled_log(frame, app, log_rect);
    }

    // Render ConfirmHandoff tray if active
    if let (Some(p), true) = (pending, confirm_h >= 2) {
        let tray_rect = Rect::new(
            area.x,
            composer_y.saturating_sub(confirm_h),
            area.width,
            confirm_h,
        );
        render_confirm_tray(frame, app, &p, tray_rect);
    }

    if show_composer_rule {
        draw_light_rule_row(
            frame.buffer_mut(),
            area.x,
            composer_y.saturating_sub(1),
            area.width,
            t.oled_rule,
            t.oled_bg,
        );
    }

    // Render inline composer bar
    render_oled_composer(frame, app, composer_rect);
}

fn render_oled_log(frame: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme;
    app.oled_viewport_h = area.height;

    let pad_l = if area.width >= 36 { 2u16 } else { 1u16 };
    let content_x = area.x + pad_l;
    let content_w = area.width.saturating_sub(pad_l + 2);
    if content_w < 8 {
        return;
    }

    let messages = app
        .guide
        .as_ref()
        .map(build_view_messages)
        .unwrap_or_default();

    let mut vlines: Vec<VirtualLine> = Vec::new();
    let oled = Style::default().bg(t.oled_bg);

    if messages.is_empty() {
        let mut lb = LineBuilder::new();
        lb.push(
            truncate_display(
                "No messages yet. Press m to message Claude.",
                content_w as usize,
            ),
            Style::default().fg(t.oled_muted).bg(t.oled_bg),
        );
        lb.push_pad_to(content_w, ' ', oled);
        vlines.push(lb.finish());
    } else {
        for (idx, msg) in messages.iter().enumerate() {
            if idx > 0 {
                let mut blank = LineBuilder::new();
                blank.push_pad_to(content_w, ' ', oled);
                vlines.push(blank.finish());
            }
            match msg.role {
                OledRole::Sys => {
                    let wrapped = wrap_text(&msg.text, content_w.saturating_sub(2) as usize);
                    for (li, line_txt) in wrapped.into_iter().enumerate() {
                        let mut lb = LineBuilder::new();
                        lb.push(
                            if li == 0 { "▸ " } else { "  " },
                            Style::default().fg(t.led_ok).bg(t.oled_bg),
                        );
                        lb.push(line_txt, Style::default().fg(t.led_ok).bg(t.oled_bg));
                        lb.push_pad_to(content_w, ' ', oled);
                        vlines.push(lb.finish());
                    }
                }
                OledRole::Fault => {
                    let bg = t.oled_fault_bg;
                    let wrapped = wrap_text(&msg.text, content_w.saturating_sub(4) as usize);
                    for (li, line_txt) in wrapped.into_iter().enumerate() {
                        let mut lb = LineBuilder::new();
                        lb.push("▎", Style::default().fg(t.led_err).bg(bg));
                        lb.push(
                            if li == 0 { " ! " } else { "   " },
                            Style::default()
                                .fg(t.led_err)
                                .bg(bg)
                                .add_modifier(Modifier::BOLD),
                        );
                        lb.push(line_txt, Style::default().fg(t.oled_ink).bg(bg));
                        lb.push_pad_to(content_w, ' ', Style::default().bg(bg));
                        vlines.push(lb.finish());
                    }
                }
                OledRole::User => {
                    let bg = t.oled_panel;
                    let wrapped = wrap_text(&msg.text, content_w.saturating_sub(4) as usize);
                    for (li, line_txt) in wrapped.into_iter().enumerate() {
                        let mut lb = LineBuilder::new();
                        lb.push("▎", Style::default().fg(t.accent_oled).bg(bg));
                        lb.push(
                            if li == 0 { " > " } else { "   " },
                            Style::default()
                                .fg(t.accent_oled)
                                .bg(bg)
                                .add_modifier(Modifier::BOLD),
                        );
                        lb.push(line_txt, Style::default().fg(t.oled_ink).bg(bg));
                        lb.push_pad_to(content_w, ' ', Style::default().bg(bg));
                        vlines.push(lb.finish());
                    }
                }
                OledRole::Claude => {
                    let prefix = "Claude  ";
                    let prefix_w = UnicodeWidthStr::width(prefix) as u16;
                    let wrapped = wrap_text(
                        &msg.text,
                        content_w.saturating_sub(prefix_w).max(10) as usize,
                    );
                    for (li, line_txt) in wrapped.into_iter().enumerate() {
                        let mut lb = LineBuilder::new();
                        if li == 0 {
                            lb.push(
                                prefix,
                                Style::default()
                                    .fg(t.accent_oled)
                                    .bg(t.oled_bg)
                                    .add_modifier(Modifier::BOLD),
                            );
                        } else {
                            lb.push(" ".repeat(prefix_w as usize), oled);
                        }
                        lb.push(line_txt, Style::default().fg(t.oled_ink).bg(t.oled_bg));
                        lb.push_pad_to(content_w, ' ', oled);
                        vlines.push(lb.finish());
                    }
                }
            }
        }
    }

    let total_lines = vlines.len() as u16;
    let max_scroll = total_lines.saturating_sub(area.height);
    app.oled_max_scroll = max_scroll;
    if app.oled_follow || app.oled_scroll > max_scroll {
        app.oled_scroll = max_scroll;
    }

    let start = app.oled_scroll as usize;
    let visible: Vec<Line<'static>> = vlines
        .iter()
        .skip(start)
        .take(area.height as usize)
        .map(|vl| vl.line.clone())
        .collect();

    let content_area = Rect::new(content_x, area.y, content_w, area.height);
    frame.render_widget(Paragraph::new(visible), content_area);

    if total_lines > area.height {
        let mut sb_state =
            ScrollbarState::new(max_scroll as usize).position(app.oled_scroll as usize);
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(None)
            .end_symbol(None)
            .track_symbol(Some("│"))
            .thumb_symbol("┃")
            .thumb_style(Style::default().fg(t.oled_muted).bg(t.oled_bg))
            .track_style(Style::default().fg(t.oled_rule).bg(t.oled_bg));
        frame.render_stateful_widget(scrollbar, area, &mut sb_state);
    }
}

fn render_confirm_tray(frame: &mut Frame, app: &mut App, pending: &PendingHandoff, area: Rect) {
    let t = app.theme;
    let bg = t.oled_confirm_bg;
    fill_rect(frame.buffer_mut(), area, bg);
    let bg_style = Style::default().bg(bg);

    let mut cur_y = area.y;
    let end_y = area.y + area.height;
    let action_y = end_y.saturating_sub(1);
    let has_missing = pending.missing_inputs_count > 0;

    // Row 0: title + target label
    if cur_y < action_y {
        let mut lb = LineBuilder::new();
        lb.push("▎", Style::default().fg(t.accent_oled).bg(bg));
        lb.push(
            " ▲ Confirm handoff to Claude",
            Style::default()
                .fg(t.accent_oled)
                .bg(bg)
                .add_modifier(Modifier::BOLD),
        );
        let right = format!("{} ", pending.target_label);
        let right_w = UnicodeWidthStr::width(right.as_str()) as u16;
        if lb.col() + right_w + 2 < area.width {
            lb.push_pad_to(area.width.saturating_sub(right_w), ' ', bg_style);
            lb.push(right, Style::default().fg(t.oled_muted).bg(bg));
        }
        lb.push_pad_to(area.width, ' ', bg_style);
        frame.render_widget(
            Paragraph::new(lb.finish().line),
            Rect::new(area.x, cur_y, area.width, 1),
        );
        cur_y += 1;
    }

    // Preview lines (reserving 1 line if warning is needed)
    let warn_reserve = if has_missing { 1u16 } else { 0u16 };
    let max_preview = action_y.saturating_sub(cur_y + warn_reserve) as usize;
    for line_txt in pending.preview_lines.iter().take(max_preview) {
        let mut lb = LineBuilder::new();
        lb.push("▎  ", Style::default().fg(t.accent_oled).bg(bg));
        let avail = area.width.saturating_sub(4) as usize;
        lb.push(
            truncate_display(line_txt, avail),
            Style::default().fg(t.led_ok).bg(bg),
        );
        lb.push_pad_to(area.width, ' ', bg_style);
        frame.render_widget(
            Paragraph::new(lb.finish().line),
            Rect::new(area.x, cur_y, area.width, 1),
        );
        cur_y += 1;
    }

    // Optional non-blocking missing inputs warning line
    if has_missing && cur_y < action_y {
        let warn_msg = format!(
            "! {} empty input{} remaining",
            pending.missing_inputs_count,
            if pending.missing_inputs_count == 1 {
                ""
            } else {
                "s"
            }
        );
        let mut lb = LineBuilder::new();
        lb.push("▎  ", Style::default().fg(t.accent_oled).bg(bg));
        lb.push(
            truncate_display(&warn_msg, area.width.saturating_sub(4) as usize),
            Style::default().fg(t.led_warn).bg(bg),
        );
        lb.push_pad_to(area.width, ' ', bg_style);
        frame.render_widget(
            Paragraph::new(lb.finish().line),
            Rect::new(area.x, cur_y, area.width, 1),
        );
        cur_y += 1;
    }

    // Continuous left accent rail on any spacer rows between preview and actions
    while cur_y < action_y {
        let mut lb = LineBuilder::new();
        lb.push("▎", Style::default().fg(t.accent_oled).bg(bg));
        lb.push_pad_to(area.width, ' ', bg_style);
        frame.render_widget(
            Paragraph::new(lb.finish().line),
            Rect::new(area.x, cur_y, area.width, 1),
        );
        cur_y += 1;
    }

    // Action row at bottom of tray
    let cancel_bg = if t.is_ansi { t.oled_panel } else { t.oled_rule };
    let mut lb = LineBuilder::new();
    lb.push("▎  ", Style::default().fg(t.accent_oled).bg(bg));
    lb.push_hit(" a  Commit ", t.ok_keycap(), HitAction::ApproveHandoff);
    lb.push_hit(
        "▌",
        Style::default().fg(t.ok_shadow).bg(bg),
        HitAction::ApproveHandoff,
    );
    lb.push("  ", bg_style);
    lb.push_hit(
        " d  Cancel ",
        Style::default()
            .fg(t.led_err)
            .bg(cancel_bg)
            .add_modifier(Modifier::BOLD),
        HitAction::CancelHandoff,
    );
    lb.push_hit(
        "▌",
        Style::default().fg(t.oled_bg).bg(bg),
        HitAction::CancelHandoff,
    );
    if has_missing {
        let edit_btn = " i  Edit missing ";
        if lb.col() + 3 + UnicodeWidthStr::width(edit_btn) as u16 <= area.width {
            lb.push("  ", bg_style);
            lb.push_hit(
                edit_btn,
                Style::default()
                    .fg(t.led_warn)
                    .bg(cancel_bg)
                    .add_modifier(Modifier::BOLD),
                HitAction::EditMissingInput,
            );
            lb.push_hit(
                "▌",
                Style::default().fg(t.oled_bg).bg(bg),
                HitAction::EditMissingInput,
            );
        }
    }
    lb.push_pad_to(area.width, ' ', bg_style);
    let vl = lb.finish();
    register_line_hits(&mut app.hits, area.x, action_y, area.width, &vl.hits);
    frame.render_widget(
        Paragraph::new(vl.line),
        Rect::new(area.x, action_y, area.width, 1),
    );
}

fn render_oled_composer(frame: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme;
    fill_rect(frame.buffer_mut(), area, t.oled_panel);
    let panel = Style::default().bg(t.oled_panel);
    let composing = app.mode == Mode::OledCompose;
    let has_text = !app.oled_composer.is_empty();

    let send_btn = " Send ↵ ";
    let send_w = UnicodeWidthStr::width(send_btn) as u16 + 2; // btn + ▌ + trailing pad
    let mut lb = LineBuilder::new();

    let prompt_style = Style::default()
        .fg(t.accent_oled)
        .bg(t.oled_panel)
        .add_modifier(Modifier::BOLD);
    lb.push_hit(" › ", prompt_style, HitAction::FocusOledCompose);

    let field_w = area.width.saturating_sub(lb.col() + send_w + 1) as usize;
    if composing {
        let (before, after) = render_input_with_cursor(
            &app.oled_composer.text,
            app.oled_composer.cursor,
            false,
            field_w.max(4),
        );
        lb.push_hit(
            before,
            Style::default().fg(t.oled_ink).bg(t.oled_panel),
            HitAction::FocusOledCompose,
        );
        lb.push_hit(
            "█",
            Style::default()
                .fg(t.accent_oled)
                .bg(t.oled_panel)
                .add_modifier(Modifier::BOLD),
            HitAction::FocusOledCompose,
        );
        lb.push_hit(
            after,
            Style::default().fg(t.oled_ink).bg(t.oled_panel),
            HitAction::FocusOledCompose,
        );
    } else if has_text {
        let draft = format!("{}  (draft, press m)", app.oled_composer.text);
        lb.push_hit(
            truncate_display(&draft, field_w),
            Style::default().fg(t.oled_muted).bg(t.oled_panel),
            HitAction::FocusOledCompose,
        );
    } else {
        lb.push_hit(
            truncate_display("Message Claude…  (press m)", field_w),
            Style::default().fg(t.oled_muted).bg(t.oled_panel),
            HitAction::FocusOledCompose,
        );
    }

    lb.push_hit_pad_to(
        area.width.saturating_sub(send_w),
        ' ',
        panel,
        HitAction::FocusOledCompose,
    );
    let send_active = has_text || composing;
    let send_style = if send_active {
        t.accent_keycap()
    } else {
        Style::default()
            .fg(t.oled_ink)
            .bg(t.oled_rule)
            .add_modifier(Modifier::BOLD)
    };
    let send_sh = if send_active {
        t.accent_deep
    } else {
        t.oled_bg
    };
    lb.push_hit(send_btn, send_style, HitAction::SubmitOledCompose);
    lb.push_hit(
        "▌",
        Style::default().fg(send_sh).bg(t.oled_panel),
        HitAction::SubmitOledCompose,
    );
    lb.push(" ", panel);

    let vl = lb.finish();
    register_line_hits(&mut app.hits, area.x, area.y, area.width, &vl.hits);
    frame.render_widget(Paragraph::new(vl.line), area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::demo_guide;

    #[test]
    fn build_view_messages_has_zero_duplicates_on_repeated_calls() {
        let guide = demo_guide();
        let m1 = build_view_messages(&guide);
        let m2 = build_view_messages(&guide);
        assert_eq!(m1, m2);
        assert_eq!(m1.len(), 2);
        assert_eq!(m1[0].role, OledRole::Sys);
        assert!(m1[0].text.contains("zero guesswork"));
        assert_eq!(m1[1].role, OledRole::Claude);
    }

    #[test]
    fn build_view_messages_hydrates_legacy_guide_without_mutating() {
        let mut guide: Guide = serde_json::from_str(
            r#"{
                "title": "Legacy",
                "summary": "Short context.",
                "steps": [
                    { "id": "s1", "title": "First", "agent_note": "Use port 3000" }
                ]
            }"#,
        )
        .unwrap();
        guide.normalize();
        assert!(guide.messages.is_empty());

        let msgs = build_view_messages(&guide);
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0].role, OledRole::Sys);
        assert!(msgs[0].text.contains("Short context."));
        assert_eq!(msgs[1].role, OledRole::Claude);
        assert_eq!(msgs[1].text, "Use port 3000");
        assert!(guide.messages.is_empty());
    }
}
