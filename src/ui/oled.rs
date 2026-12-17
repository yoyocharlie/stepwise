use crate::model::{Guide, OledMessage, OledRole};
use crate::ui::app::{App, HitAction, HitRegion, HwMode, Mode, PendingHandoff};
use crate::ui::hw::{bg, bold, fg_bg, hrun, mix, put_str, text_w, TOP_HAIRLINE};
use crate::ui::text::{
    fill_rect, register_line_hits, render_input_with_cursor, truncate_display, wrap_text,
    LineBuilder, VirtualLine,
};
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::widgets::{Scrollbar, ScrollbarOrientation, ScrollbarState};
use ratatui::Frame;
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

/// Wraps `text` so that its first line leaves room for a `lead_w`-wide inline prefix and the
/// following lines flow back to the left edge (like inline text after a bold label).
fn wrap_with_lead(text: &str, lead_w: usize, max_width: usize) -> Vec<String> {
    if lead_w == 0 || lead_w + 4 >= max_width {
        let mut lines = vec![String::new()];
        lines.extend(wrap_text(text, max_width));
        return lines;
    }
    let marker: String = "x".repeat(lead_w - 1);
    let mut lines = wrap_text(&format!("{marker} {text}"), max_width);
    if let Some(first) = lines.first_mut() {
        *first = first.get(lead_w..).unwrap_or("").to_string();
    }
    lines
}

fn last_message(app: &App) -> Option<OledMessage> {
    app.guide
        .as_ref()
        .and_then(|g| build_view_messages(g).into_iter().last())
}

/// DECK mode: the OLED collapses to a one-row ticker showing the latest transmission.
pub fn render_oled_ticker(frame: &mut Frame, app: &mut App, area: Rect) {
    if area.width < 10 || area.height == 0 {
        return;
    }
    let t = app.theme;
    fill_rect(frame.buffer_mut(), area, t.oled_bg);
    let y = area.y + area.height.saturating_sub(1) / 2;
    let right_edge = area.x + area.width;

    let last = last_message(app);
    let open = "[TAB] OPEN OLED ▴";
    let open_w = text_w(open);
    let buf = frame.buffer_mut();
    let mut x = put_str(
        buf,
        area.x + 2,
        y,
        "OLED // CLAUDE",
        bold(t.accent_oled, t.oled_bg),
        right_edge,
    );
    x += 2;
    let open_x = right_edge.saturating_sub(open_w + 2);
    if open_x > x + 4 {
        let (text, fg) = match &last {
            Some(m) if m.role == OledRole::Fault => (m.text.clone(), t.led_err),
            Some(m) => (m.text.clone(), t.oled_muted),
            None => ("STANDBY".to_string(), t.oled_muted),
        };
        let avail = open_x.saturating_sub(x + 2) as usize;
        let one_line = text.replace('\n', " ");
        put_str(
            buf,
            x,
            y,
            &truncate_display(&one_line, avail),
            fg_bg(fg, t.oled_bg),
            open_x,
        );
        put_str(buf, open_x, y, open, bold(t.led_ok, t.oled_bg), right_edge);
    }

    app.hits.push(HitRegion {
        rect: area,
        action: HitAction::SetHwMode(HwMode::Coop),
    });
}

pub fn render_oled_panel(frame: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme;
    fill_rect(frame.buffer_mut(), area, t.oled_bg);
    if area.width < 12 || area.height < 3 {
        return;
    }

    app.hits.push(HitRegion {
        rect: area,
        action: HitAction::FocusOled,
    });

    let mut y = area.y;
    let bottom = area.y + area.height;

    // When the deck is hidden the OLED meets the top plate directly: carry its bezel seam.
    let seam = app.deck_rect.height == 0 && area.height >= 8;
    if seam {
        hrun(
            frame.buffer_mut(),
            area.x,
            y,
            area.width,
            TOP_HAIRLINE,
            fg_bg(t.bezel, t.oled_panel),
        );
        y += 1;
    }

    // Header strip
    render_oled_header(frame, app, Rect::new(area.x, y, area.width, 1));
    y += 1;

    // Hairline under the header (top padding of the log)
    if bottom.saturating_sub(y) >= 5 {
        hrun(
            frame.buffer_mut(),
            area.x,
            y,
            area.width,
            TOP_HAIRLINE,
            fg_bg(t.oled_rule, t.oled_bg),
        );
        y += 1;
    }

    // Composer at the bottom
    let remaining = bottom.saturating_sub(y);
    let composer_h: u16 = if remaining >= 6 { 2 } else { 1 };
    let composer = Rect::new(area.x, bottom - composer_h, area.width, composer_h);

    // Confirm tray above the composer
    let pending = match &app.mode {
        Mode::ConfirmHandoff(p) => Some(p.clone()),
        _ => None,
    };
    let mid_h = bottom.saturating_sub(composer_h).saturating_sub(y);
    let tray_h = pending
        .as_ref()
        .map(|p| tray_height(p).min(mid_h))
        .unwrap_or(0);
    let log = Rect::new(area.x, y, area.width, mid_h.saturating_sub(tray_h));
    if log.height > 0 {
        render_oled_log(frame, app, log);
    } else {
        app.oled_viewport_h = 0;
    }
    if let Some(p) = pending {
        if tray_h >= 3 {
            let tray = Rect::new(area.x, log.y + log.height, area.width, tray_h);
            render_confirm_tray(frame, app, &p, tray);
        }
    }

    render_oled_composer(frame, app, composer);
}

fn render_oled_header(frame: &mut Frame, app: &mut App, row: Rect) {
    let t = app.theme;
    fill_rect(frame.buffer_mut(), row, t.oled_panel);
    let right_edge = row.x + row.width;
    let (toggle, target) = if app.hw_mode == HwMode::Oled {
        ("[⇧TAB] SPLIT", HwMode::Coop)
    } else {
        ("[TAB] FULL OLED", HwMode::Oled)
    };
    let toggle_w = text_w(toggle);
    let toggle_x = right_edge.saturating_sub(toggle_w + 2);

    let fault = app.any_step_fault();
    let awaiting = app.awaiting_agent_since.is_some();
    let blink_on = (app.tick / 4).is_multiple_of(2);
    let led_fg = if fault {
        if blink_on {
            t.led_err
        } else {
            mix(t.led_err, t.oled_panel, 0.25)
        }
    } else if awaiting {
        t.led_ok
    } else {
        t.accent_oled
    };

    let buf = frame.buffer_mut();
    let mut x = put_str(
        buf,
        row.x + 2,
        row.y,
        "●",
        fg_bg(led_fg, t.oled_panel),
        toggle_x,
    );
    x = put_str(
        buf,
        x + 1,
        row.y,
        "OLED CO-PILOT",
        bold(t.accent_oled, t.oled_panel),
        toggle_x,
    );
    let (sub, sub_fg) = if awaiting {
        ("CLAUDE CODE // AWAITING REPLY…".to_string(), t.led_ok)
    } else {
        (
            format!("CLAUDE CODE // LINKED TO CH {:02}", app.selected_step + 1),
            t.oled_muted,
        )
    };
    let avail = toggle_x.saturating_sub(x + 4) as usize;
    if avail >= 8 {
        put_str(
            buf,
            x + 2,
            row.y,
            &truncate_display(&sub, avail),
            fg_bg(sub_fg, t.oled_panel),
            toggle_x,
        );
    }
    if toggle_x > row.x + 20 {
        put_str(
            buf,
            toggle_x,
            row.y,
            toggle,
            fg_bg(t.oled_muted, t.oled_panel),
            right_edge,
        );
        app.hits.push(HitRegion {
            rect: Rect::new(toggle_x, row.y, toggle_w, 1),
            action: HitAction::SetHwMode(target),
        });
    }
}

/// Builds one full-width log row: `pad` cells of left padding, `f` content, padded with `fill`.
fn log_row(
    w: u16,
    pad: u16,
    base: Color,
    fill: Color,
    f: impl FnOnce(&mut LineBuilder),
) -> VirtualLine {
    let mut lb = LineBuilder::new();
    lb.push(" ".repeat(pad as usize), bg(base));
    f(&mut lb);
    lb.push_pad_to(w.saturating_sub(pad), ' ', bg(fill));
    lb.push_pad_to(w, ' ', bg(base));
    lb.finish()
}

fn render_oled_log(frame: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme;
    app.oled_viewport_h = area.height;
    let pad: u16 = if area.width >= 36 { 2 } else { 1 };
    let inner = area.width.saturating_sub(pad * 2);
    if inner < 8 {
        return;
    }
    let base = t.oled_bg;

    let messages = app
        .guide
        .as_ref()
        .map(build_view_messages)
        .unwrap_or_default();

    let mut vlines: Vec<VirtualLine> = Vec::new();
    if messages.is_empty() {
        vlines.push(log_row(area.width, pad, base, base, |lb| {
            lb.push(
                truncate_display(
                    "NO TRANSMISSIONS YET. PRESS M TO MESSAGE CLAUDE.",
                    inner as usize,
                ),
                fg_bg(t.oled_muted, base),
            );
        }));
    }
    for (idx, msg) in messages.iter().enumerate() {
        if idx > 0 {
            vlines.push(log_row(area.width, pad, base, base, |_| {}));
        }
        match msg.role {
            OledRole::Sys => {
                for (li, line) in wrap_text(&msg.text, inner.saturating_sub(2) as usize)
                    .into_iter()
                    .enumerate()
                {
                    vlines.push(log_row(area.width, pad, base, base, |lb| {
                        lb.push(if li == 0 { "▸ " } else { "  " }, fg_bg(t.led_ok, base));
                        lb.push(line, fg_bg(t.led_ok, base));
                    }));
                }
            }
            OledRole::Fault => {
                let strip = t.oled_fault_bg;
                for (li, line) in wrap_text(&msg.text, inner.saturating_sub(4) as usize)
                    .into_iter()
                    .enumerate()
                {
                    vlines.push(log_row(area.width, pad, base, strip, |lb| {
                        lb.push("▍", fg_bg(t.led_err, strip));
                        lb.push(if li == 0 { " ! " } else { "   " }, bold(t.led_err, strip));
                        lb.push(line, bold(t.led_err, strip));
                    }));
                }
            }
            OledRole::User => {
                let strip = t.oled_panel;
                for (li, line) in wrap_text(&msg.text, inner.saturating_sub(4) as usize)
                    .into_iter()
                    .enumerate()
                {
                    vlines.push(log_row(area.width, pad, base, strip, |lb| {
                        lb.push("▍", fg_bg(t.accent_oled, strip));
                        lb.push(
                            if li == 0 { " > " } else { "   " },
                            fg_bg(t.oled_ink, strip),
                        );
                        lb.push(line, fg_bg(t.oled_ink, strip));
                    }));
                }
            }
            OledRole::Claude => {
                let lead = "CLAUDE // ";
                let lead_w = text_w(lead) as usize;
                for (li, line) in wrap_with_lead(&msg.text, lead_w, inner as usize)
                    .into_iter()
                    .enumerate()
                {
                    vlines.push(log_row(area.width, pad, base, base, |lb| {
                        if li == 0 {
                            lb.push(lead, bold(t.accent_oled, base));
                        }
                        lb.push(line, fg_bg(t.oled_ink, base));
                    }));
                }
            }
        }
    }

    let total = vlines.len() as u16;
    let max_scroll = total.saturating_sub(area.height);
    app.oled_max_scroll = max_scroll;
    if app.oled_follow || app.oled_scroll > max_scroll {
        app.oled_scroll = max_scroll;
    }
    let start = app.oled_scroll as usize;
    for (row, vl) in vlines
        .iter()
        .skip(start)
        .take(area.height as usize)
        .enumerate()
    {
        let y = area.y + row as u16;
        frame.buffer_mut().set_line(area.x, y, &vl.line, area.width);
        register_line_hits(&mut app.hits, area.x, y, area.width, &vl.hits);
    }

    if total > area.height {
        let bar = Rect::new(area.x + area.width - 1, area.y, 1, area.height);
        let mut sb_state =
            ScrollbarState::new(max_scroll as usize).position(app.oled_scroll as usize);
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(None)
            .end_symbol(None)
            .track_symbol(Some("▕"))
            .thumb_symbol("▐")
            .thumb_style(fg_bg(t.oled_muted, base))
            .track_style(fg_bg(t.oled_rule, base));
        frame.render_stateful_widget(scrollbar, bar, &mut sb_state);
    }
}

fn tray_height(p: &PendingHandoff) -> u16 {
    // seam + title + preview + warning + spacer + keys (the composer rule closes the tray)
    let preview = p.preview_lines.len().min(6) as u16;
    let warn = u16::from(p.missing_inputs_count > 0);
    1 + 1 + preview + warn + 1 + 1
}

fn render_confirm_tray(frame: &mut Frame, app: &mut App, pending: &PendingHandoff, area: Rect) {
    let t = app.theme;
    let tray = t.oled_confirm_bg;
    fill_rect(frame.buffer_mut(), area, tray);
    let right_edge = area.x + area.width;
    let x0 = area.x + 2;
    let bottom = area.y + area.height;
    let has_missing = pending.missing_inputs_count > 0;

    // Accent hairline across the top of the tray.
    hrun(
        frame.buffer_mut(),
        area.x,
        area.y,
        area.width,
        TOP_HAIRLINE,
        fg_bg(t.accent_oled, tray),
    );

    // Keys row closes the tray; the composer's rule row below provides the padding.
    let keys_y = bottom - 1;
    let mut y = area.y + 1;

    let title = if pending.target_label.eq_ignore_ascii_case("claude") {
        "▲ CONFIRM HANDOFF TO CLAUDE".to_string()
    } else {
        format!("▲ CONFIRM WRITE TO {}", pending.target_label)
    };
    if y < keys_y {
        put_str(
            frame.buffer_mut(),
            x0,
            y,
            &truncate_display(&title, area.width.saturating_sub(4) as usize),
            bold(t.accent_oled, tray),
            right_edge,
        );
        y += 1;
    }

    let warn_reserve = u16::from(has_missing);
    let spacer_reserve = u16::from(area.height >= tray_height(pending));
    let max_preview = keys_y.saturating_sub(y + warn_reserve + spacer_reserve) as usize;
    for line in pending.preview_lines.iter().take(max_preview) {
        put_str(
            frame.buffer_mut(),
            x0,
            y,
            &truncate_display(line, area.width.saturating_sub(4) as usize),
            fg_bg(t.led_ok, tray),
            right_edge,
        );
        y += 1;
    }
    if has_missing && y < keys_y {
        let n = pending.missing_inputs_count;
        let warn = format!(
            "! {n} EMPTY INPUT{} REMAINING",
            if n == 1 { "" } else { "S" }
        );
        put_str(
            frame.buffer_mut(),
            x0,
            y,
            &truncate_display(&warn, area.width.saturating_sub(4) as usize),
            bold(t.led_warn, tray),
            right_edge,
        );
    }

    // Keys
    let commit = " [A] COMMIT ";
    let abort = " [D] ABORT ";
    let edit = " [I] EDIT MISSING ";
    let key_bg = if t.is_ansi { t.oled_panel } else { t.oled_rule };
    let mut x = x0;
    let mut keys: Vec<(u16, u16, HitAction)> = Vec::new();
    {
        let buf = frame.buffer_mut();
        let end = put_str(buf, x, keys_y, commit, t.ok_keycap(), right_edge);
        keys.push((x, end - x, HitAction::ApproveHandoff));
        x = end + 2;
        let end = put_str(buf, x, keys_y, abort, bold(t.led_err, key_bg), right_edge);
        keys.push((x, end.saturating_sub(x), HitAction::CancelHandoff));
        x = end + 2;
        if has_missing && x + text_w(edit) <= right_edge {
            let end = put_str(buf, x, keys_y, edit, bold(t.led_warn, key_bg), right_edge);
            keys.push((x, end.saturating_sub(x), HitAction::EditMissingInput));
        }
    }
    for (kx, kw, action) in keys {
        if kw > 0 {
            app.hits.push(HitRegion {
                rect: Rect::new(kx, keys_y, kw, 1),
                action,
            });
        }
    }
}

fn render_oled_composer(frame: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme;
    let panel = t.oled_panel;
    fill_rect(frame.buffer_mut(), area, panel);
    if area.height == 0 {
        return;
    }
    if area.height >= 2 {
        hrun(
            frame.buffer_mut(),
            area.x,
            area.y,
            area.width,
            TOP_HAIRLINE,
            fg_bg(t.oled_rule, panel),
        );
    }
    let row = Rect::new(area.x, area.y + area.height - 1, area.width, 1);
    let composing = app.mode == Mode::OledCompose;
    let has_text = !app.oled_composer.is_empty();

    let tx = " TX ↵ ";
    let tx_w = text_w(tx);
    let tx_x = (row.x + row.width).saturating_sub(tx_w + 2);
    let field_x = row.x + 4;
    let field_w = tx_x.saturating_sub(field_x + 2) as usize;

    let mut lb = LineBuilder::new();
    lb.push_hit("  ", bg(panel), HitAction::FocusOledCompose);
    lb.push_hit(">", bold(t.accent_oled, panel), HitAction::FocusOledCompose);
    lb.push_hit(" ", bg(panel), HitAction::FocusOledCompose);
    if composing {
        let (before, after) = render_input_with_cursor(
            &app.oled_composer.text,
            app.oled_composer.cursor,
            false,
            field_w.max(4),
        );
        let blink_on = (app.tick / 4).is_multiple_of(2);
        let caret = if blink_on {
            t.accent_oled
        } else {
            mix(t.accent_oled, panel, 0.15)
        };
        lb.push_hit(
            before,
            fg_bg(t.oled_ink, panel),
            HitAction::FocusOledCompose,
        );
        lb.push_hit("█", fg_bg(caret, panel), HitAction::FocusOledCompose);
        lb.push_hit(after, fg_bg(t.oled_ink, panel), HitAction::FocusOledCompose);
    } else if has_text {
        let draft = format!("{}  (DRAFT — PRESS M)", app.oled_composer.text);
        lb.push_hit(
            truncate_display(&draft, field_w),
            fg_bg(t.oled_muted, panel),
            HitAction::FocusOledCompose,
        );
    } else {
        let hint_fg = mix(t.oled_ink, panel, 0.45);
        lb.push_hit(
            truncate_display("TRANSMIT TO CLAUDE…  (press m)", field_w),
            fg_bg(hint_fg, panel),
            HitAction::FocusOledCompose,
        );
    }
    lb.push_hit_pad_to(tx_x - row.x, ' ', bg(panel), HitAction::FocusOledCompose);
    lb.push_hit(tx, t.accent_keycap(), HitAction::SubmitOledCompose);
    lb.push_pad_to(row.width, ' ', bg(panel));
    let vl = lb.finish();
    register_line_hits(&mut app.hits, row.x, row.y, row.width, &vl.hits);
    frame
        .buffer_mut()
        .set_line(row.x, row.y, &vl.line, row.width);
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
        assert!(m1[0].text.starts_with("LINK OK"));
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
