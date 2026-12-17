use crate::ui::app::{palette_suggestion, App, HitAction, HitRegion, HwMode, Mode, ToastKind};
use crate::ui::hw::{bg, bold, draw_chip, fg_bg, hrun, put_str, text_w, PadFrame, TOP_HAIRLINE};
use crate::ui::text::{
    fill_rect, register_line_hits, render_input_with_cursor, render_scope_wave, truncate_display,
    LineBuilder,
};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

/// Gauge cells: two per step (prototype parity), scaled down for long guides.
fn gauge_cells(done: usize, total: usize) -> (usize, usize) {
    if total == 0 {
        return (0, 8);
    }
    let cells = if total <= 8 { total * 2 } else { 16 };
    let filled = (done * cells) / total;
    (filled.min(cells), cells)
}

/// Top machined faceplate: `◢ STEPWISE`, guide title, step gauge, and the DECK / CO-OP / OLED
/// hardware switch plus faceplate chip. Three rows when there is room so every chip carries
/// hairline borders above and below.
pub fn render_top_plate(frame: &mut Frame, app: &mut App, area: Rect) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let t = app.theme;
    fill_rect(frame.buffer_mut(), area, t.chassis_dark);

    let framed = area.height >= 3;
    let y = if framed { area.y + 1 } else { area.y };
    let right_edge = area.x + area.width;
    let pad_x: u16 = if area.width >= 60 { 2 } else { 1 };
    let mut x = area.x + pad_x;

    // Brand stamp
    let logo = if area.width >= 44 {
        " ◢ STEPWISE "
    } else {
        " ◢ "
    };
    x = put_str(
        frame.buffer_mut(),
        x,
        y,
        logo,
        t.accent_keycap(),
        right_edge,
    );

    // ---- right cluster: mode switch + faceplate chip ----
    let compact = area.width < 84;
    let modes = [
        (HwMode::Deck, "DECK"),
        (HwMode::Coop, "CO-OP"),
        (HwMode::Oled, "OLED"),
    ];
    let has_guide = app.guide.is_some();
    let mode_labels: Vec<(HwMode, String)> = if has_guide {
        modes
            .iter()
            .map(|(m, l)| {
                let on = app.hw_mode == *m;
                let label = if compact {
                    l.to_string()
                } else if on {
                    format!("■ {l}")
                } else {
                    format!("□ {l}")
                };
                (*m, label)
            })
            .collect()
    } else {
        Vec::new()
    };
    let plate = app.theme_mode.plate_name();
    let modes_w: u16 = mode_labels.iter().map(|(_, l)| text_w(l) + 2).sum::<u16>()
        + (mode_labels.len().saturating_sub(1) as u16);
    let theme_w = text_w(plate) + 2;
    let show_theme = if has_guide {
        area.width >= 100
    } else {
        area.width >= 40
    };
    let right_w = modes_w
        + if show_theme {
            theme_w + if modes_w > 0 { 2 } else { 0 }
        } else {
            0
        };
    let right_x = right_edge.saturating_sub(pad_x + right_w);

    // ---- left: title + gauge ----
    if let Some(ref guide) = app.guide {
        let (done, total) = guide.progress();
        let (filled, cells) = gauge_cells(done, total);
        let gauge = format!(
            "{}{} {:02}/{:02}",
            "█".repeat(filled),
            "░".repeat(cells - filled),
            done,
            total
        );
        let gauge_w = text_w(&gauge);
        let left_start = x + 2;
        let avail = right_x.saturating_sub(left_start + 2);
        let show_gauge = avail >= gauge_w + 2 + 12;
        let title_avail = if show_gauge {
            avail.saturating_sub(gauge_w + 2)
        } else {
            avail
        };
        if title_avail >= 4 {
            let title = truncate_display(&guide.title.to_uppercase(), title_avail as usize);
            let tw = text_w(&title);
            let title_rect = Rect::new(left_start, y, tw, 1);
            let hovered = app.is_hovered(title_rect);
            let style = if hovered {
                bold(t.accent, t.chassis_dark)
            } else {
                bold(t.ink, t.chassis_dark)
            };
            put_str(frame.buffer_mut(), left_start, y, &title, style, right_edge);
            app.hits.push(HitRegion {
                rect: title_rect,
                action: HitAction::OpenGuidePicker,
            });
            if show_gauge {
                put_str(
                    frame.buffer_mut(),
                    left_start + tw + 2,
                    y,
                    &gauge,
                    fg_bg(t.muted, t.chassis_dark),
                    right_x,
                );
            }
        }
    } else if right_x > x + 18 {
        put_str(
            frame.buffer_mut(),
            x + 2,
            y,
            "NO GUIDE LOADED",
            bold(t.muted, t.chassis_dark),
            right_x,
        );
    }

    // ---- draw right cluster ----
    if right_x <= x {
        return;
    }
    let mut cx = right_x;
    let hit_y = if framed { area.y } else { y };
    let hit_h = if framed { 3.min(area.height) } else { 1 };
    for (i, (mode, label)) in mode_labels.iter().enumerate() {
        if i > 0 {
            cx += 1;
        }
        let w = text_w(label) + 2;
        let rect = Rect::new(cx, hit_y, w, hit_h);
        let on = app.hw_mode == *mode;
        let hovered = !on && app.is_hovered(rect);
        let (fill, border, style) = if on {
            let style = if t.no_color {
                Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD)
            } else {
                bold(t.accent_fg, t.accent)
            };
            (t.accent, t.accent, style)
        } else if hovered {
            (t.pad_hover, t.ink2, bold(t.ink, t.pad_hover))
        } else {
            (t.pad, t.pad_border, bold(t.ink2, t.pad))
        };
        draw_chip(
            frame.buffer_mut(),
            cx,
            y,
            label,
            style,
            fill,
            border,
            t.chassis_dark,
            framed,
        );
        app.hits.push(HitRegion {
            rect,
            action: HitAction::SetHwMode(*mode),
        });
        cx += w;
    }
    if show_theme {
        if modes_w > 0 {
            cx += 2;
        }
        let rect = Rect::new(cx, hit_y, theme_w, hit_h);
        let hovered = app.is_hovered(rect);
        let (fill, border, style) = if hovered {
            (t.pad_hover, t.ink2, fg_bg(t.ink, t.pad_hover))
        } else {
            (t.pad, t.pad_border, fg_bg(t.muted, t.pad))
        };
        draw_chip(
            frame.buffer_mut(),
            cx,
            y,
            plate,
            style,
            fill,
            border,
            t.chassis_dark,
            framed,
        );
        app.hits.push(HitRegion {
            rect,
            action: HitAction::CycleTheme,
        });
    }
}

fn toast_style(app: &App, kind: ToastKind) -> Style {
    let t = app.theme;
    let fg = match kind {
        ToastKind::Error => t.led_err,
        ToastKind::Success => t.led_ok,
        ToastKind::Warn | ToastKind::Info => t.accent,
    };
    bold(fg, t.chassis_dark)
}

type Hint = (String, &'static str, Option<HitAction>);

fn hint(key: &str, verb: &'static str, action: Option<HitAction>) -> Hint {
    (key.to_string(), verb, action)
}

fn context_hints(app: &App) -> Vec<Hint> {
    match &app.mode {
        Mode::InsertInput { .. } => vec![
            hint("ENTER", "STORE", None),
            hint("TAB", "NEXT", None),
            hint("CTRL+R", "REVEAL", None),
            hint("ESC", "DONE", None),
        ],
        Mode::OledCompose => vec![
            hint("ENTER", "TRANSMIT", Some(HitAction::SubmitOledCompose)),
            hint("↑/↓", "SCROLL", None),
            hint("ESC", "KEEP DRAFT", None),
        ],
        Mode::ConfirmHandoff(p) => {
            let mut h = vec![
                hint("A", "COMMIT", Some(HitAction::ApproveHandoff)),
                hint("D", "ABORT", Some(HitAction::CancelHandoff)),
            ];
            if p.missing_inputs_count > 0 {
                h.push(hint("I", "EDIT MISSING", Some(HitAction::EditMissingInput)));
            }
            h
        }
        Mode::CommandPalette { .. } => vec![
            hint("TAB", "COMPLETE", None),
            hint("ENTER", "RUN", None),
            hint("ESC", "CANCEL", None),
        ],
        Mode::Search { .. } => vec![
            hint("CTRL+N/P", "MATCH", None),
            hint("ENTER", "SELECT", None),
            hint("ESC", "CLOSE", None),
        ],
        Mode::GuidePicker { .. } => vec![
            hint("J/K", "SELECT", None),
            hint("ENTER", "OPEN", None),
            hint("ESC", "CLOSE", Some(HitAction::CloseModal)),
        ],
        Mode::EditNote { .. } => vec![
            hint("ENTER", "SAVE", None),
            hint("ESC", "CANCEL", None),
            hint("CTRL+U", "CLEAR", None),
        ],
        Mode::Help => vec![
            hint("J/K", "SCROLL", None),
            hint("ESC", "CLOSE", Some(HitAction::CloseModal)),
        ],
        Mode::Normal => {
            if app.guide.is_none() {
                return vec![
                    hint("D", "LOAD DEMO", Some(HitAction::LoadDemo)),
                    hint("T", "FACEPLATE", Some(HitAction::CycleTheme)),
                    hint("?", "CONTROLS", Some(HitAction::ToggleHelp)),
                    hint("Q", "QUIT", None),
                ];
            }
            if app.hw_mode == HwMode::Oled {
                return vec![
                    hint("M", "MESSAGE", Some(HitAction::FocusOledCompose)),
                    hint("J/K", "SCROLL", None),
                    hint("S", "STAGE", Some(HitAction::RequestHandoff)),
                    hint("TAB", "MODE", Some(HitAction::SetHwMode(HwMode::Deck))),
                    hint("?", "HELP", Some(HitAction::ToggleHelp)),
                ];
            }
            let n = app.current_action_items().len();
            let mut h = vec![hint("J/K", "CHANNEL", None)];
            if n == 1 {
                h.push(hint("1", "PAD", None));
            } else if n > 1 {
                h.push((format!("1-{}", n.min(9)), "PAD", None));
            }
            h.push(hint("I", "INPUT", None));
            h.push(hint("X", "EXEC", None));
            h.push(hint("V", "VERIFY", Some(HitAction::RunVerify)));
            h.push(hint("TAB", "MODE", None));
            if app.current_step_fault().is_some() {
                h.push(hint("F", "AUTO-PATCH", Some(HitAction::DiagnoseFault)));
            }
            if app.current_step().is_some_and(|s| !s.inputs.is_empty()) {
                h.push(hint("S", "STAGE", Some(HitAction::RequestHandoff)));
            }
            h.push(hint("?", "HELP", Some(HitAction::ToggleHelp)));
            h
        }
    }
}

/// Bottom machined bar: bezel hairline + `[KEY] VERB` hints and the live status readout.
pub fn render_footplate(frame: &mut Frame, app: &mut App, area: Rect) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let t = app.theme;
    fill_rect(frame.buffer_mut(), area, t.chassis_dark);
    let row_y = if area.height >= 2 {
        hrun(
            frame.buffer_mut(),
            area.x,
            area.y,
            area.width,
            TOP_HAIRLINE,
            fg_bg(t.bezel, t.chassis_dark),
        );
        area.y + 1
    } else {
        area.y
    };
    let row = Rect::new(area.x, row_y, area.width, 1);
    let pad_x: u16 = if area.width >= 60 { 2 } else { 1 };

    // Recessed OLED command / search well
    match &app.mode {
        Mode::CommandPalette { buffer, cursor } => {
            let mut lb = LineBuilder::new();
            lb.push(" ".repeat(pad_x as usize), bg(t.chassis_dark));
            let well_w = area.width.saturating_sub(pad_x * 2);
            let start = lb.col();
            lb.push(" : ", bold(t.accent, t.oled_bg));
            let hint_str = if let Some((cmd, desc)) = palette_suggestion(buffer) {
                format!("[TAB] {}  {} ", cmd.to_uppercase(), desc.to_uppercase())
            } else {
                ":HELP  :MODE  :THEME  :VERIFY  :Q ".to_string()
            };
            let hint_w = if well_w >= 56 {
                text_w(&hint_str).min(well_w / 2)
            } else {
                0
            };
            let field_w = well_w.saturating_sub(3 + hint_w + 2) as usize;
            let (before, after) = render_input_with_cursor(buffer, *cursor, false, field_w.max(6));
            lb.push(before, fg_bg(t.oled_ink, t.oled_bg));
            lb.push("█", bold(t.accent, t.oled_bg));
            lb.push(after, fg_bg(t.oled_ink, t.oled_bg));
            let well_end = start + well_w;
            if hint_w > 0 {
                lb.push_pad_to(well_end.saturating_sub(hint_w), ' ', bg(t.oled_bg));
                lb.push(
                    truncate_display(&hint_str, hint_w as usize),
                    fg_bg(t.oled_muted, t.oled_bg),
                );
            }
            lb.push_pad_to(well_end, ' ', bg(t.oled_bg));
            lb.push_pad_to(area.width, ' ', bg(t.chassis_dark));
            frame.render_widget(Paragraph::new(lb.finish().line), row);
            return;
        }
        Mode::Search { query } => {
            let matches = app.visible_step_indices().len();
            let count_str = format!("{matches} MATCH{} ", if matches == 1 { "" } else { "ES" });
            let mut lb = LineBuilder::new();
            lb.push(" ".repeat(pad_x as usize), bg(t.chassis_dark));
            let well_w = area.width.saturating_sub(pad_x * 2);
            let start = lb.col();
            lb.push(" / ", bold(t.accent, t.oled_bg));
            let count_w = text_w(&count_str);
            let field_w = well_w.saturating_sub(3 + count_w + 2) as usize;
            let (before, after) =
                render_input_with_cursor(query, query.len(), false, field_w.max(4));
            lb.push(before, fg_bg(t.oled_ink, t.oled_bg));
            lb.push("█", bold(t.accent, t.oled_bg));
            lb.push(after, fg_bg(t.oled_ink, t.oled_bg));
            let well_end = start + well_w;
            lb.push_pad_to(well_end.saturating_sub(count_w), ' ', bg(t.oled_bg));
            lb.push(count_str, fg_bg(t.oled_muted, t.oled_bg));
            lb.push_pad_to(well_end, ' ', bg(t.oled_bg));
            lb.push_pad_to(area.width, ' ', bg(t.chassis_dark));
            frame.render_widget(Paragraph::new(lb.finish().line), row);
            return;
        }
        _ => {}
    }

    // Right status readout
    let (status_text, status_style) = if let Some((msg, kind)) = app.active_toast() {
        (msg.to_string(), toast_style(app, kind))
    } else if app.runner.is_running() {
        (
            "◌ EXEC…  [ESC] CANCEL".to_string(),
            bold(t.accent, t.chassis_dark),
        )
    } else if app.awaiting_agent_since.is_some() {
        (
            "● AI TX — WAITING FOR CLAUDE…".to_string(),
            bold(t.led_ok, t.chassis_dark),
        )
    } else if app.is_recently_synced() {
        ("● SYNCED".to_string(), bold(t.led_ok, t.chassis_dark))
    } else {
        ("READY".to_string(), bold(t.muted, t.chassis_dark))
    };
    let max_status_w = (area.width / 2).max(12) as usize;
    let status = truncate_display(&status_text, max_status_w);
    let status_w = text_w(&status);

    let mut lb = LineBuilder::new();
    let base = bg(t.chassis_dark);
    lb.push(" ".repeat(pad_x as usize), base);
    let budget = area.width.saturating_sub(status_w + pad_x + 3);
    let key_style = fg_bg(t.muted, t.chassis_dark);
    for (idx, (key, verb, action)) in context_hints(app).into_iter().enumerate() {
        let label = format!("[{key}] {verb}");
        let sep = if idx > 0 { "   " } else { "" };
        if lb.col() + text_w(sep) + text_w(&label) > budget {
            break;
        }
        lb.push(sep, base);
        match action {
            Some(act) => lb.push_hit(label, key_style, act),
            None => {
                lb.push(label, key_style);
            }
        }
    }
    lb.push_pad_to(area.width.saturating_sub(status_w + pad_x), ' ', base);
    lb.push(status, status_style);
    lb.push_pad_to(area.width, ' ', base);
    let vl = lb.finish();
    register_line_hits(&mut app.hits, row.x, row.y, row.width, &vl.hits);
    frame.render_widget(Paragraph::new(vl.line), row);
}

/// Standby faceplate shown when no guide is loaded: a recessed OLED window plus three keys.
pub fn render_empty_standby(frame: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme;
    fill_rect(frame.buffer_mut(), area, t.chassis);
    if area.width < 16 || area.height < 4 {
        return;
    }
    // Bezel hairline under the top plate.
    hrun(
        frame.buffer_mut(),
        area.x,
        area.y,
        area.width,
        TOP_HAIRLINE,
        fg_bg(t.bezel, t.chassis),
    );

    let panel_w = area.width.saturating_sub(6).min(76);
    let inner_w = panel_w.saturating_sub(2);
    let frame_spec = PadFrame {
        fill: t.oled_bg,
        border: t.bezel,
        shadow: t.bezel,
        outside: t.chassis,
        hit: None,
    };
    let text_x = 2u16;
    let content_w = inner_w.saturating_sub(text_x * 2);
    let mut rows = vec![frame_spec.top(inner_w)];
    rows.push(frame_spec.row(inner_w, |lb| {
        lb.push(" ".repeat(text_x as usize), bg(t.oled_bg));
        lb.push("● STANDBY", bold(t.accent, t.oled_bg));
        let right = "IDLE";
        lb.push_pad_to(
            1 + text_x + content_w.saturating_sub(text_w(right)),
            ' ',
            bg(t.oled_bg),
        );
        lb.push(right, fg_bg(t.oled_muted, t.oled_bg));
    }));
    rows.push(frame_spec.blank(inner_w));
    rows.push(frame_spec.row(inner_w, |lb| {
        lb.push(" ".repeat(text_x as usize), bg(t.oled_bg));
        lb.push(
            truncate_display(
                "WAITING FOR INSTRUCTIONS FROM CLAUDE CODE.",
                content_w as usize,
            ),
            bold(t.oled_ink, t.oled_bg),
        );
    }));
    rows.push(frame_spec.row(inner_w, |lb| {
        lb.push(" ".repeat(text_x as usize), bg(t.oled_bg));
        if content_w >= 66 {
            let muted = fg_bg(t.oled_muted, t.oled_bg);
            let hi = bold(t.led_ok, t.oled_bg);
            lb.push("Run ", muted);
            lb.push("/stepwise", hi);
            lb.push(" in Claude Code or pipe JSON into ", muted);
            lb.push("stepwise load --open", hi);
        } else {
            lb.push(
                truncate_display("Run /stepwise or stepwise load --open", content_w as usize),
                fg_bg(t.led_ok, t.oled_bg),
            );
        }
    }));
    rows.push(frame_spec.blank(inner_w));
    rows.push(frame_spec.row(inner_w, |lb| {
        lb.push(" ".repeat(text_x as usize), bg(t.oled_bg));
        lb.push(
            render_scope_wave(app.tick, false, false, content_w.min(48) as usize),
            fg_bg(t.oled_rule, t.oled_bg),
        );
    }));
    rows.push(frame_spec.bottom_hairline(inner_w));

    let keys_h: u16 = 3;
    let avail_h = area.height.saturating_sub(1);
    let show_keys = avail_h >= rows.len() as u16 + 1 + keys_h;
    if rows.len() as u16 > avail_h {
        rows.truncate(avail_h as usize);
    }
    let block_h = rows.len() as u16 + if show_keys { 1 + keys_h } else { 0 };
    let top_y = area.y + 1 + avail_h.saturating_sub(block_h) / 2;
    let panel_x = area.x + area.width.saturating_sub(panel_w) / 2;
    for (i, vl) in rows.into_iter().enumerate() {
        frame.render_widget(
            Paragraph::new(vl.line),
            Rect::new(panel_x, top_y + i as u16, panel_w, 1),
        );
    }

    if !show_keys {
        return;
    }
    let keys: [(&str, HitAction, bool); 3] = [
        ("[D] LOAD DEMO GUIDE", HitAction::LoadDemo, true),
        ("[T] FACEPLATE", HitAction::CycleTheme, false),
        ("[?] CONTROLS", HitAction::ToggleHelp, false),
    ];
    let mut shown: Vec<(&str, HitAction, bool)> = Vec::new();
    let mut total_w = 0u16;
    for k in keys {
        let w = text_w(k.0) + 2 + if shown.is_empty() { 0 } else { 2 };
        if total_w + w > area.width.saturating_sub(4) {
            break;
        }
        total_w += w;
        shown.push(k);
    }
    let key_y = top_y + block_h - 2;
    let mut kx = area.x + area.width.saturating_sub(total_w) / 2;
    for (i, (label, action, primary)) in shown.into_iter().enumerate() {
        if i > 0 {
            kx += 2;
        }
        let w = text_w(label) + 2;
        let rect = Rect::new(kx, key_y - 1, w, 3);
        let hovered = app.is_hovered(rect);
        let (fill, border, style) = if primary {
            (t.accent, t.accent, bold(t.accent_fg, t.accent))
        } else if hovered {
            (t.pad_hover, t.ink2, bold(t.ink, t.pad_hover))
        } else {
            (t.pad, t.pad_border, bold(t.ink2, t.pad))
        };
        draw_chip(
            frame.buffer_mut(),
            kx,
            key_y,
            label,
            style,
            fill,
            border,
            t.chassis,
            true,
        );
        app.hits.push(HitRegion { rect, action });
        kx += w;
    }
}
