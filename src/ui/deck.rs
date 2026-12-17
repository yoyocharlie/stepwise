use crate::model::{
    CommandResult, CopyItem, CopyKind, FieldItem, InputField, Step, StepStatus, UrlItem,
};
use crate::ui::app::{App, Focus, HitAction, HitRegion, HwMode, Mode};
use crate::ui::runner::{RunKind, StepRuntimeOutputs};
use crate::ui::text::{
    fill_rect, keycap_lip_line, keycap_top_line, merge_virtual_lines, pad_or_truncate,
    register_line_hits, render_input_with_cursor, truncate_display, truncate_mid, wrap_text,
    LineBuilder, VirtualLine,
};
use crate::ui::theme::Theme;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState};
use ratatui::Frame;
use unicode_width::UnicodeWidthStr;

pub fn render_deck(frame: &mut Frame, app: &mut App, area: Rect, is_narrow: bool) {
    let t = app.theme;
    fill_rect(frame.buffer_mut(), area, t.chassis);

    app.hits.push(HitRegion {
        rect: area,
        action: HitAction::FocusDeck,
    });

    if area.width < 16 || area.height == 0 {
        return;
    }

    let side_pad = if area.width >= 40 { 2u16 } else { 1u16 };
    let content_x = area.x + side_pad;
    let inner_avail_w = area.width.saturating_sub(side_pad * 2);
    let content_w = inner_avail_w.min(138);
    if content_w < 12 {
        return;
    }

    app.deck_viewport_h = area.height;
    let Some(step) = app.current_step().cloned() else {
        render_empty_cartridge(
            frame,
            t,
            Rect::new(content_x, area.y, content_w, area.height),
        );
        app.deck_max_scroll = 0;
        app.deck_scroll = 0;
        return;
    };

    let vlines = build_deck_lines(app, &step, content_w, is_narrow);

    let total_lines = vlines.len() as u16;
    let max_scroll = total_lines.saturating_sub(area.height);
    app.deck_max_scroll = max_scroll;
    if app.deck_scroll > max_scroll {
        app.deck_scroll = max_scroll;
    }

    let start = app.deck_scroll as usize;
    let visible: Vec<Line<'static>> = vlines
        .iter()
        .skip(start)
        .take(area.height as usize)
        .enumerate()
        .map(|(row, vl)| {
            register_line_hits(
                &mut app.hits,
                content_x,
                area.y + row as u16,
                content_w,
                &vl.hits,
            );
            vl.line.clone()
        })
        .collect();

    let content_area = Rect::new(content_x, area.y, content_w, area.height);
    frame.render_widget(Paragraph::new(visible), content_area);

    if total_lines > area.height {
        let mut sb_state =
            ScrollbarState::new(max_scroll as usize).position(app.deck_scroll as usize);
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(None)
            .end_symbol(None)
            .track_symbol(Some("│"))
            .thumb_symbol("┃")
            .thumb_style(Style::default().fg(t.muted).bg(t.chassis))
            .track_style(Style::default().fg(t.bezel).bg(t.chassis));
        frame.render_stateful_widget(scrollbar, area, &mut sb_state);
    }
}

fn render_empty_cartridge(frame: &mut Frame, t: Theme, area: Rect) {
    if area.height == 0 || area.width < 12 {
        return;
    }
    let mut lines = Vec::new();
    let ch = Style::default().bg(t.chassis);
    lines.push(LineBuilder::new().finish().line.patch_style(ch));
    {
        let mut lb = LineBuilder::new();
        lb.push("▎ ", Style::default().fg(t.accent).bg(t.chassis));
        lb.push(
            truncate_display(
                "No steps in this guide yet.",
                area.width.saturating_sub(2) as usize,
            ),
            Style::default()
                .fg(t.ink)
                .bg(t.chassis)
                .add_modifier(Modifier::BOLD),
        );
        lines.push(lb.finish().line);
    }
    {
        let mut lb = LineBuilder::new();
        lb.push("  ", ch);
        lb.push(
            truncate_display(
                "Ask Claude to add steps with stepwise add-step or press m to message Claude.",
                area.width.saturating_sub(2) as usize,
            ),
            Style::default().fg(t.muted).bg(t.chassis),
        );
        lines.push(lb.finish().line);
    }
    lines.truncate(area.height as usize);
    frame.render_widget(Paragraph::new(lines), area);
}

fn blank_chassis(w: u16, t: Theme) -> VirtualLine {
    let mut lb = LineBuilder::new();
    lb.push_pad_to(w, ' ', Style::default().bg(t.chassis));
    lb.finish()
}

fn lip_line(w: u16, fg: Color, bg: Color) -> VirtualLine {
    let mut lb = LineBuilder::new();
    lb.push("▀".repeat(w as usize), Style::default().fg(fg).bg(bg));
    lb.finish()
}

fn kind_display(kind: CopyKind) -> &'static str {
    match kind {
        CopyKind::Command => "Command",
        CopyKind::Query => "Query",
        CopyKind::Code => "Code",
        CopyKind::Text => "Text",
        CopyKind::Env => "Env",
    }
}

fn kind_tag_lower(kind: CopyKind) -> &'static str {
    match kind {
        CopyKind::Command => "command",
        CopyKind::Query => "query",
        CopyKind::Code => "code",
        CopyKind::Text => "text",
        CopyKind::Env => "env",
    }
}

struct FramedCard {
    lines: Vec<VirtualLine>,
    border_fg: Color,
    shadow_fg: Color,
    card_bg: Color,
}

fn push_left_rim(lb: &mut LineBuilder, border_fg: Color, card_bg: Color, hit: Option<HitAction>) {
    let s = Style::default().fg(border_fg).bg(card_bg);
    if let Some(action) = hit {
        lb.push_hit("▏", s, action);
    } else {
        lb.push("▏", s);
    }
}

fn push_right_shadow(
    lb: &mut LineBuilder,
    shadow_fg: Color,
    surround_bg: Color,
    hit: Option<HitAction>,
) {
    let s = Style::default().fg(shadow_fg).bg(surround_bg);
    if let Some(action) = hit {
        lb.push_hit("▌", s, action);
    } else {
        lb.push("▌", s);
    }
}

struct InlineButtonSpec {
    start_col: u16,
    total_w: u16,
    lip_fg: Color,
    shadow_fg: Color,
    action: HitAction,
}

fn build_deck_lines(app: &mut App, step: &Step, width: u16, is_narrow: bool) -> Vec<VirtualLine> {
    let t = app.theme;
    let ch = Style::default().bg(t.chassis);
    let mut out: Vec<VirtualLine> = Vec::new();
    let deck_focused = app.focus == Focus::Deck;
    let action_count = app.current_action_items().len();
    app.action_line_ranges = vec![(0, 0); action_count];

    // 0. All-done celebration strip
    if let Some(ref guide) = app.guide {
        if guide.all_finished() {
            let bg = t.chassis_dark;
            let send_btn = " S  Send to Claude ";
            let send_w = UnicodeWidthStr::width(send_btn) as u16 + 2;
            let summary = format!(
                " All {} steps complete ({})",
                guide.steps.len(),
                app.elapsed_label()
            );
            let mut lb = LineBuilder::new();
            lb.push("▎", Style::default().fg(t.ok_ink).bg(bg));
            let avail = width.saturating_sub(lb.col() + send_w + 2) as usize;
            lb.push(
                truncate_display(&summary, avail),
                Style::default()
                    .fg(t.ok_ink)
                    .bg(bg)
                    .add_modifier(Modifier::BOLD),
            );
            lb.push_pad_to(
                width.saturating_sub(send_w + 1),
                ' ',
                Style::default().bg(bg),
            );
            lb.push_hit(
                "▏",
                Style::default().fg(t.accent).bg(t.accent),
                HitAction::RequestHandoff,
            );
            lb.push_hit(send_btn, t.accent_keycap(), HitAction::RequestHandoff);
            lb.push_hit(
                "▌",
                Style::default().fg(t.accent_deep).bg(bg),
                HitAction::RequestHandoff,
            );
            lb.push(" ", Style::default().bg(bg));
            out.push(lb.finish());
            out.push(lip_line(width, t.ok_ink, t.chassis));
        }
    }

    // 1. Step Header with 3-row physical `Mark done` / `Done` hardware keycap
    {
        let status_lbl = match step.status {
            StepStatus::Done => " ● Done ",
            StepStatus::Blocked => " ▲ Blocked ",
            StepStatus::Skipped => " ○ Skipped ",
            StepStatus::Pending | StepStatus::Active => " ○ Mark done ",
        };
        let (status_rim, status_style, status_lip, status_shadow) = match step.status {
            StepStatus::Done => (t.led_ok, t.ok_keycap(), t.ok_shadow, t.ok_shadow),
            StepStatus::Blocked => (t.led_warn, t.warn_keycap(), t.warn_ink, t.warn_ink),
            StepStatus::Skipped => (
                t.pad_border,
                Style::default().fg(t.muted).bg(t.pad),
                t.pad_shadow,
                t.pad_shadow,
            ),
            StepStatus::Pending | StepStatus::Active => (
                t.pad_border,
                Style::default()
                    .fg(t.ink)
                    .bg(t.pad)
                    .add_modifier(Modifier::BOLD),
                t.pad_shadow,
                t.pad_shadow,
            ),
        };
        let status_body_w = UnicodeWidthStr::width(status_lbl) as u16 + 1; // ▏ + label
        let status_total_w = status_body_w + 1; // + ▌
        let status_x = width.saturating_sub(status_total_w);
        let show_steppers = app.zen_mode || is_narrow;
        let stepper_w: u16 = if show_steppers { 6 } else { 0 };
        let badge = format!(" {:02} ", app.selected_step + 1);
        let badge_w = UnicodeWidthStr::width(badge.as_str()) as u16;

        // Row 0: breathing space + top rim `▁` over the right-aligned status keycap
        {
            let mut top = LineBuilder::new();
            top.push_pad_to(status_x, ' ', ch);
            top.push_hit(
                "▁".repeat(status_body_w as usize),
                Style::default().fg(status_rim).bg(t.chassis),
                HitAction::ToggleDone,
            );
            top.push_pad_to(width, ' ', ch);
            out.push(top.finish());
        }

        let title_budget = width.saturating_sub(badge_w + stepper_w + status_total_w + 4) as usize;
        let wrapped_title = wrap_text(&step.title, title_budget.max(12));
        for (idx, line_txt) in wrapped_title.iter().enumerate() {
            let mut lb = LineBuilder::new();
            if idx == 0 {
                lb.push(badge.clone(), t.inv_badge());
                if show_steppers {
                    lb.push(" ", ch);
                    lb.push_hit(
                        "‹",
                        Style::default().fg(t.ink2).bg(t.pad),
                        HitAction::StepPrev,
                    );
                    lb.push(" ", ch);
                    lb.push_hit(
                        "›",
                        Style::default().fg(t.ink2).bg(t.pad),
                        HitAction::StepNext,
                    );
                }
                lb.push(" ", ch);
            } else {
                lb.push_pad_to(badge_w + stepper_w + 1, ' ', ch);
            }
            lb.push(
                line_txt.clone(),
                Style::default()
                    .fg(t.ink)
                    .bg(t.chassis)
                    .add_modifier(Modifier::BOLD),
            );
            if idx == 0 {
                lb.push_pad_to(status_x, ' ', ch);
                let left_bg = status_style.bg.unwrap_or(t.pad);
                lb.push_hit(
                    "▏",
                    Style::default().fg(status_rim).bg(left_bg),
                    HitAction::ToggleDone,
                );
                lb.push_hit(status_lbl, status_style, HitAction::ToggleDone);
                lb.push_hit(
                    "▌",
                    Style::default().fg(status_shadow).bg(t.chassis),
                    HitAction::ToggleDone,
                );
            } else {
                lb.push_pad_to(width, ' ', ch);
            }
            out.push(lb.finish());
        }

        // Hairline divider on left + 3D extruded keycap lip `▀▀▀▘` under status button on right
        let mut div = LineBuilder::new();
        if wrapped_title.len() == 1 && status_x > 1 {
            div.push(
                "─".repeat((status_x - 1) as usize),
                Style::default().fg(t.bezel).bg(t.chassis),
            );
            div.push(" ", ch);
            div.push_hit(
                "▀".repeat(status_body_w as usize),
                Style::default().fg(status_lip).bg(t.chassis),
                HitAction::ToggleDone,
            );
            div.push_hit(
                "▘",
                Style::default().fg(status_shadow).bg(t.chassis),
                HitAction::ToggleDone,
            );
        } else {
            div.push(
                "─".repeat(width as usize),
                Style::default().fg(t.bezel).bg(t.chassis),
            );
        }
        out.push(div.finish());
    }

    // 2. Action prose (max 78 cols)
    if let Some(ref action) = step.action {
        let prose_w = (width as usize).min(78);
        for line_txt in wrap_text(action, prose_w) {
            let mut lb = LineBuilder::new();
            lb.push(line_txt, Style::default().fg(t.ink2).bg(t.chassis));
            lb.push_pad_to(width, ' ', ch);
            out.push(lb.finish());
        }
    }

    // 3. Path breadcrumb strip
    if !step.path.is_empty() {
        let joined = step.path.join(" › ");
        let prefix = "Path  ";
        let avail = width.saturating_sub(UnicodeWidthStr::width(prefix) as u16 + 2) as usize;
        let mut lb = LineBuilder::new();
        lb.push(prefix, Style::default().fg(t.muted).bg(t.chassis));
        lb.push_hit(
            format!(" {} ", truncate_display(&joined, avail)),
            Style::default().fg(t.ink).bg(t.chassis_dark),
            HitAction::CopyText {
                label: "Path".to_string(),
                text: joined,
            },
        );
        lb.push_pad_to(width, ' ', ch);
        out.push(lb.finish());
    }

    // 4. Recessed caution alert bar (edge-to-edge oled_bg fill with vivid signal-orange warning)
    if let Some(ref caution) = step.caution {
        let wrapped = wrap_text(caution, width.saturating_sub(5).max(8) as usize);
        for (idx, line_txt) in wrapped.into_iter().enumerate() {
            let mut lb = LineBuilder::new();
            lb.push("▎", Style::default().fg(t.accent).bg(t.oled_bg));
            lb.push(
                if idx == 0 { " ▲ " } else { "   " },
                Style::default()
                    .fg(t.accent_oled)
                    .bg(t.oled_bg)
                    .add_modifier(Modifier::BOLD),
            );
            lb.push(
                line_txt,
                Style::default()
                    .fg(t.accent_oled)
                    .bg(t.oled_bg)
                    .add_modifier(Modifier::BOLD),
            );
            lb.push_pad_to(width, ' ', Style::default().bg(t.oled_bg));
            out.push(lb.finish());
        }
    }

    // 5. Agent note strip above pads when in DECK mode (OLED collapsed; in CO-OP the live OLED displays it)
    if app.hw_mode == HwMode::Deck {
        if let Some(ref note) = step.agent_note {
            push_agent_note_strip(&mut out, t, note, width);
        }
    }

    // Track action index matching App::current_action_items() exact order:
    // 1. URLs, 2. Fields, 3. Items (CopyBlocks), 4. Verify, 5. Inputs
    let mut action_idx = 0usize;
    let can_two_col = !is_narrow && width >= 66;
    let left_col_w = if can_two_col { (width - 2) / 2 } else { width };
    let right_col_w = if can_two_col {
        width - 2 - left_col_w
    } else {
        width
    };

    // 6. Tactile URL + Field Pads (symmetrical 2x2 grid when !is_narrow && width >= 66;
    //    auto full-width only for > 64 chars or multi-line)
    if !step.urls.is_empty() || !step.fields.is_empty() {
        enum PadSpec<'a> {
            Url {
                action_idx: usize,
                num: usize,
                item: &'a UrlItem,
                full_width: bool,
            },
            Field {
                action_idx: usize,
                num: usize,
                item: &'a FieldItem,
                full_width: bool,
            },
        }
        impl PadSpec<'_> {
            fn is_full(&self) -> bool {
                match self {
                    PadSpec::Url { full_width, .. } | PadSpec::Field { full_width, .. } => {
                        *full_width
                    }
                }
            }
            fn act_idx(&self) -> usize {
                match self {
                    PadSpec::Url { action_idx, .. } | PadSpec::Field { action_idx, .. } => {
                        *action_idx
                    }
                }
            }
        }

        let mut specs: Vec<PadSpec<'_>> = Vec::new();
        for u in &step.urls {
            let full =
                !can_two_col || u.url.contains('\n') || UnicodeWidthStr::width(u.url.as_str()) > 64;
            specs.push(PadSpec::Url {
                action_idx,
                num: action_idx + 1,
                item: u,
                full_width: full,
            });
            action_idx += 1;
        }
        for f in &step.fields {
            let full = !can_two_col
                || f.value.contains('\n')
                || UnicodeWidthStr::width(f.value.as_str()) > 64;
            specs.push(PadSpec::Field {
                action_idx,
                num: action_idx + 1,
                item: f,
                full_width: full,
            });
            action_idx += 1;
        }

        let render_spec = |spec: &PadSpec<'_>, card_w: u16, app: &App| -> FramedCard {
            match spec {
                PadSpec::Url {
                    action_idx: ai,
                    num,
                    item,
                    ..
                } => build_url_pad(
                    app,
                    &step.id,
                    *num,
                    item,
                    card_w,
                    deck_focused && app.selected_action == *ai,
                ),
                PadSpec::Field {
                    action_idx: ai,
                    num,
                    item,
                    ..
                } => build_field_pad(
                    app,
                    &step.id,
                    *num,
                    item,
                    card_w,
                    deck_focused && app.selected_action == *ai,
                ),
            }
        };

        let mut i = 0;
        while i < specs.len() {
            if !specs[i].is_full() && i + 1 < specs.len() && !specs[i + 1].is_full() {
                let left_card = render_spec(&specs[i], left_col_w, app);
                let right_card = render_spec(&specs[i + 1], right_col_w, app);
                let start_row = out.len() as u16;
                emit_paired_cards(&mut out, left_card, left_col_w, right_card, right_col_w, t);
                let end_row = out.len() as u16;
                record_range(
                    &mut app.action_line_ranges,
                    specs[i].act_idx(),
                    start_row,
                    end_row,
                );
                record_range(
                    &mut app.action_line_ranges,
                    specs[i + 1].act_idx(),
                    start_row,
                    end_row,
                );
                i += 2;
            } else {
                let card = render_spec(&specs[i], width, app);
                let start_row = out.len() as u16;
                out.extend(card.lines);
                let end_row = out.len() as u16;
                record_range(
                    &mut app.action_line_ranges,
                    specs[i].act_idx(),
                    start_row,
                    end_row,
                );
                i += 1;
            }
        }
    }

    // 7. Full-Width Physical Transport Cards (`step.items`)
    let runtime = app.step_outputs.get(&step.id).cloned();
    if !step.items.is_empty() {
        for (bi, item) in step.items.iter().enumerate() {
            let ai = action_idx;
            action_idx += 1;
            let start_row = out.len() as u16;
            let focused_pad = deck_focused && app.selected_action == ai;
            let card = build_transport_card(
                app,
                step,
                bi,
                ai + 1,
                item,
                runtime.as_ref(),
                width,
                focused_pad,
            );
            out.extend(card);
            let end_row = out.len() as u16;
            record_range(&mut app.action_line_ranges, ai, start_row, end_row);
        }
    }

    // 8. Full-Width Physical Verify Unit Card (`step.verify`)
    if let Some(ref verify_cmd) = step.verify {
        let ai = action_idx;
        action_idx += 1;
        let start_row = out.len() as u16;
        let focused_pad = deck_focused && app.selected_action == ai;
        let card = build_verify_card(
            app,
            step,
            ai + 1,
            verify_cmd,
            runtime.as_ref(),
            width,
            focused_pad,
        );
        out.extend(card);
        let end_row = out.len() as u16;
        record_range(&mut app.action_line_ranges, ai, start_row, end_row);
    }

    // 9. Tactile Input Buffer Slots + 3-row Physical Send values keycap (`step.inputs`)
    if !step.inputs.is_empty() {
        let mut i = 0;
        while i < step.inputs.len() {
            let left_ai = action_idx;
            action_idx += 1;
            if can_two_col && i + 1 < step.inputs.len() {
                let right_ai = action_idx;
                action_idx += 1;
                let left_card = build_input_pad(
                    app,
                    i,
                    left_ai + 1,
                    &step.inputs[i],
                    left_col_w,
                    deck_focused && app.selected_action == left_ai,
                );
                let right_card = build_input_pad(
                    app,
                    i + 1,
                    right_ai + 1,
                    &step.inputs[i + 1],
                    right_col_w,
                    deck_focused && app.selected_action == right_ai,
                );
                let start_row = out.len() as u16;
                emit_paired_cards(&mut out, left_card, left_col_w, right_card, right_col_w, t);
                let end_row = out.len() as u16;
                record_range(&mut app.action_line_ranges, left_ai, start_row, end_row);
                record_range(&mut app.action_line_ranges, right_ai, start_row, end_row);
                i += 2;
            } else {
                let card = build_input_pad(
                    app,
                    i,
                    left_ai + 1,
                    &step.inputs[i],
                    width,
                    deck_focused && app.selected_action == left_ai,
                );
                let start_row = out.len() as u16;
                out.extend(card.lines);
                let end_row = out.len() as u16;
                record_range(&mut app.action_line_ranges, left_ai, start_row, end_row);
                i += 1;
            }
        }

        // Full 3-row brutalist 3D Send values keycap
        let all_filled = step.inputs.iter().all(|inp| inp.has_value());
        let btn = " S  Send values to Claude ";
        let body_w = UnicodeWidthStr::width(btn) as u16 + 1; // ▏ + btn
        let (btn_rim, btn_style, btn_lip, btn_sh) = if all_filled {
            (t.accent, t.accent_keycap(), t.accent_deep, t.accent_deep)
        } else {
            (
                t.pad_border,
                Style::default()
                    .fg(t.ink2)
                    .bg(t.pad)
                    .add_modifier(Modifier::BOLD),
                t.pad_shadow,
                t.pad_shadow,
            )
        };

        let mut top = LineBuilder::new();
        top.push_hit(
            "▁".repeat(body_w as usize),
            Style::default().fg(btn_rim).bg(t.chassis),
            HitAction::RequestHandoff,
        );
        top.push_pad_to(width, ' ', ch);
        out.push(top.finish());

        let mut mid = LineBuilder::new();
        let left_bg = btn_style.bg.unwrap_or(t.pad);
        mid.push_hit(
            "▏",
            Style::default().fg(btn_rim).bg(left_bg),
            HitAction::RequestHandoff,
        );
        mid.push_hit(btn, btn_style, HitAction::RequestHandoff);
        mid.push_hit(
            "▌",
            Style::default().fg(btn_sh).bg(t.chassis),
            HitAction::RequestHandoff,
        );
        mid.push_pad_to(width, ' ', ch);
        out.push(mid.finish());

        let mut lip = LineBuilder::new();
        lip.push_hit(
            "▀".repeat(body_w as usize),
            Style::default().fg(btn_lip).bg(t.chassis),
            HitAction::RequestHandoff,
        );
        lip.push_hit(
            "▘",
            Style::default().fg(btn_sh).bg(t.chassis),
            HitAction::RequestHandoff,
        );
        lip.push_pad_to(width, ' ', ch);
        out.push(lip.finish());
    }

    // 10. Fallback Output card if `step.last_output` doesn't match verify or any item
    if let Some(ref last_out) = step.last_output {
        let matched_verify = step.verify.as_deref() == Some(last_out.command.as_str());
        let matched_item = step.items.iter().any(|it| it.content == last_out.command);
        if !matched_verify && !matched_item {
            out.extend(build_fallback_output_card(app, last_out, width));
        }
    }

    // 11. Expected (`step.expect`) & Note / Blocked (`step.note`) accented strips
    if step.expect.is_some() || step.note.is_some() {
        out.push(blank_chassis(width, t));
    }
    if let Some(ref expect) = step.expect {
        let glyph = " ◆ ";
        let label = "Expected  ";
        let prefix_w = (UnicodeWidthStr::width(glyph) + UnicodeWidthStr::width(label)) as u16;
        let wrapped = wrap_text(expect, width.saturating_sub(prefix_w + 2) as usize);
        for (idx, line_txt) in wrapped.into_iter().enumerate() {
            let mut lb = LineBuilder::new();
            lb.push("▎", Style::default().fg(t.ok_ink).bg(t.chassis));
            if idx == 0 {
                lb.push(
                    glyph,
                    Style::default()
                        .fg(t.ok_ink)
                        .bg(t.chassis)
                        .add_modifier(Modifier::BOLD),
                );
                lb.push(
                    label,
                    Style::default()
                        .fg(t.ink)
                        .bg(t.chassis)
                        .add_modifier(Modifier::BOLD),
                );
            } else {
                lb.push(" ".repeat(prefix_w as usize), ch);
            }
            lb.push(line_txt, Style::default().fg(t.ink2).bg(t.chassis));
            lb.push_pad_to(width, ' ', ch);
            out.push(lb.finish());
        }
    }

    if let Some(ref note) = step.note {
        let bg = t.chassis_dark;
        let is_blocked = step.status == StepStatus::Blocked;
        let rail = if is_blocked { t.warn_ink } else { t.accent };
        let prefix = if is_blocked { " Blocked  " } else { " Note  " };
        let prefix_w = UnicodeWidthStr::width(prefix) as u16;
        let hit = if is_blocked {
            HitAction::OpenBlockerNote
        } else {
            HitAction::OpenNote
        };
        let wrapped = wrap_text(note, width.saturating_sub(prefix_w + 2) as usize);
        for (idx, line_txt) in wrapped.into_iter().enumerate() {
            let mut lb = LineBuilder::new();
            lb.push_hit("▎", Style::default().fg(rail).bg(bg), hit.clone());
            if idx == 0 {
                lb.push_hit(
                    prefix,
                    Style::default()
                        .fg(rail)
                        .bg(bg)
                        .add_modifier(Modifier::BOLD),
                    hit.clone(),
                );
            } else {
                lb.push_hit(
                    " ".repeat(prefix_w as usize),
                    Style::default().bg(bg),
                    hit.clone(),
                );
            }
            lb.push_hit(line_txt, Style::default().fg(t.ink).bg(bg), hit.clone());
            lb.push_hit_pad_to(width, ' ', Style::default().bg(bg), hit.clone());
            out.push(lb.finish());
        }
    }

    out
}

fn push_agent_note_strip(out: &mut Vec<VirtualLine>, t: Theme, note: &str, width: u16) {
    let bg = t.chassis_dark;
    let prefix = " Claude  ";
    let prefix_w = UnicodeWidthStr::width(prefix) as u16;
    let wrapped = wrap_text(note, width.saturating_sub(prefix_w + 2) as usize);
    for (idx, line_txt) in wrapped.into_iter().enumerate() {
        let mut lb = LineBuilder::new();
        lb.push("▎", Style::default().fg(t.accent).bg(bg));
        if idx == 0 {
            lb.push(
                prefix,
                Style::default()
                    .fg(t.accent)
                    .bg(bg)
                    .add_modifier(Modifier::BOLD),
            );
        } else {
            lb.push(" ".repeat(prefix_w as usize), Style::default().bg(bg));
        }
        lb.push(line_txt, Style::default().fg(t.ink2).bg(bg));
        lb.push_pad_to(width, ' ', Style::default().bg(bg));
        out.push(lb.finish());
    }
}

fn record_range(ranges: &mut [(u16, u16)], idx: usize, start: u16, end: u16) {
    if let Some(slot) = ranges.get_mut(idx) {
        *slot = (start, end);
    }
}

fn card_filler_line(
    card_w: u16,
    card_lines: &[VirtualLine],
    border_fg: Color,
    shadow_fg: Color,
    card_bg: Color,
    t: Theme,
) -> VirtualLine {
    let hit_opt = card_lines
        .iter()
        .find_map(|vl| vl.hits.first().map(|h| h.action.clone()));
    let mut lb = LineBuilder::new();
    let style = Style::default().bg(card_bg);
    push_left_rim(&mut lb, border_fg, card_bg, hit_opt.clone());
    if let Some(action) = hit_opt.clone() {
        lb.push_hit_pad_to(card_w.saturating_sub(1), ' ', style, action);
    } else {
        lb.push_pad_to(card_w.saturating_sub(1), ' ', style);
    }
    push_right_shadow(&mut lb, shadow_fg, t.chassis, hit_opt);
    lb.finish()
}

/// Aligns two side-by-side physical keycap cards so their bottom `▀▀▀▘` extrusions sit on the
/// exact same row, preserving continuous flush `▏` rims, `▌` right shadows, and hit actions.
fn emit_paired_cards(
    out: &mut Vec<VirtualLine>,
    mut left: FramedCard,
    left_w: u16,
    mut right: FramedCard,
    right_w: u16,
    t: Theme,
) {
    let left_lip = left.lines.pop();
    let right_lip = right.lines.pop();
    let max_body = left.lines.len().max(right.lines.len());

    while left.lines.len() < max_body {
        let filler = card_filler_line(
            left_w,
            &left.lines,
            left.border_fg,
            left.shadow_fg,
            left.card_bg,
            t,
        );
        left.lines.push(filler);
    }
    while right.lines.len() < max_body {
        let filler = card_filler_line(
            right_w,
            &right.lines,
            right.border_fg,
            right.shadow_fg,
            right.card_bg,
            t,
        );
        right.lines.push(filler);
    }

    for (l, r) in left.lines.into_iter().zip(right.lines) {
        out.push(merge_virtual_lines(l, left_w, 2, t.chassis, r));
    }

    if let (Some(ll), Some(rl)) = (left_lip, right_lip) {
        out.push(merge_virtual_lines(ll, left_w, 2, t.chassis, rl));
    }
}

fn build_button_lip_row(
    w: u16,
    border_fg: Color,
    shadow_fg: Color,
    card_bg: Color,
    surround_bg: Color,
    buttons: &[InlineButtonSpec],
) -> VirtualLine {
    let mut lb = LineBuilder::new();
    let pad_s = Style::default().bg(card_bg);
    push_left_rim(&mut lb, border_fg, card_bg, None);
    for btn in buttons {
        if btn.start_col > lb.col() {
            lb.push_pad_to(btn.start_col, ' ', pad_s);
        }
        let body_w = btn.total_w.saturating_sub(1).max(1) as usize;
        lb.push_hit(
            "▀".repeat(body_w),
            Style::default().fg(btn.lip_fg).bg(card_bg),
            btn.action.clone(),
        );
        if btn.total_w >= 2 {
            lb.push_hit(
                "▘",
                Style::default().fg(btn.shadow_fg).bg(card_bg),
                btn.action.clone(),
            );
        }
    }
    lb.push_pad_to(w.saturating_sub(1), ' ', pad_s);
    push_right_shadow(&mut lb, shadow_fg, surround_bg, None);
    lb.finish()
}

fn build_url_pad(
    app: &App,
    step_id: &str,
    num: usize,
    item: &UrlItem,
    w: u16,
    focused: bool,
) -> FramedCard {
    let t = app.theme;
    let card_bg = if focused { t.pad_hover } else { t.pad };
    let pad_s = Style::default().bg(card_bg);
    let opened = app.is_url_opened(step_id, &item.url);
    let flashed = app.is_recently_copied(&item.url);
    let border_fg = if focused {
        t.accent
    } else if opened || flashed {
        if t.is_light {
            t.ok_ink
        } else {
            t.led_ok
        }
    } else {
        t.pad_border
    };
    let lip_fg = if focused {
        t.accent
    } else if opened || flashed {
        if t.is_light {
            t.ok_ink
        } else {
            t.led_ok
        }
    } else {
        t.pad_shadow
    };
    let shadow_fg = if focused {
        t.accent_deep
    } else if opened || flashed {
        t.ok_shadow
    } else {
        t.pad_shadow
    };
    let label = item.display_label().to_string();
    let open_hit = HitAction::OpenUrl {
        label: label.clone(),
        url: item.url.clone(),
    };
    let copy_hit = HitAction::CopyText {
        label: label.clone(),
        text: item.url.clone(),
    };

    let mut rows = Vec::with_capacity(5);

    // Row 0: flush top rim `▁▁▁ `
    rows.push(keycap_top_line(
        w,
        border_fg,
        t.chassis,
        Some(open_hit.clone()),
    ));

    // Row 1: ▏ [1] badge + right tactile Copy chip + Open action ▌
    {
        let copy_lbl = if flashed { " ● Copied " } else { " Copy " };
        let open_lbl = if opened { " ● Opened " } else { " ↗ Open " };
        let copy_w = UnicodeWidthStr::width(copy_lbl) as u16 + 2; // ▏ + lbl + ▌
        let open_w = UnicodeWidthStr::width(open_lbl) as u16;
        let show_copy = w >= copy_w + open_w + 13;
        let right_w = open_w + 1 + if show_copy { copy_w + 1 } else { 0 };

        let mut lb = LineBuilder::new();
        push_left_rim(&mut lb, border_fg, card_bg, Some(open_hit.clone()));
        lb.push_hit(" ", pad_s, open_hit.clone());
        let badge_style = if focused {
            t.accent_keycap()
        } else {
            t.inv_badge()
        };
        lb.push_hit(format!(" {num} "), badge_style, open_hit.clone());
        lb.push_hit_pad_to(w.saturating_sub(1 + right_w), ' ', pad_s, open_hit.clone());
        if show_copy {
            let copy_bg = t.chassis_dark;
            let copy_style = if flashed {
                Style::default()
                    .fg(t.ok_ink)
                    .bg(copy_bg)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(t.ink2).bg(copy_bg)
            };
            lb.push_hit(
                "▏",
                Style::default().fg(t.pad_border).bg(copy_bg),
                copy_hit.clone(),
            );
            lb.push_hit(copy_lbl, copy_style, copy_hit.clone());
            lb.push_hit("▌", Style::default().fg(t.pad_shadow).bg(card_bg), copy_hit);
            lb.push_hit(" ", pad_s, open_hit.clone());
        }
        let open_fg = if opened { t.ok_ink } else { t.accent };
        lb.push_hit(
            open_lbl,
            Style::default()
                .fg(open_fg)
                .bg(card_bg)
                .add_modifier(Modifier::BOLD),
            open_hit.clone(),
        );
        lb.push_hit(" ", pad_s, open_hit.clone());
        push_right_shadow(&mut lb, shadow_fg, t.chassis, Some(open_hit.clone()));
        rows.push(lb.finish());
    }

    // Row 2: ▏ label ▌
    {
        let mut lb = LineBuilder::new();
        push_left_rim(&mut lb, border_fg, card_bg, Some(open_hit.clone()));
        lb.push_hit(" ", pad_s, open_hit.clone());
        lb.push_hit(
            truncate_display(&label, w.saturating_sub(4) as usize),
            Style::default()
                .fg(t.ink)
                .bg(card_bg)
                .add_modifier(Modifier::BOLD),
            open_hit.clone(),
        );
        lb.push_hit_pad_to(w.saturating_sub(1), ' ', pad_s, open_hit.clone());
        push_right_shadow(&mut lb, shadow_fg, t.chassis, Some(open_hit.clone()));
        rows.push(lb.finish());
    }

    // Row 3: ▏ recessed OLED URL slot ▌
    {
        let slot_w = w.saturating_sub(6) as usize;
        let display_url = pad_or_truncate(&truncate_mid(&item.url, slot_w), slot_w);
        let mut lb = LineBuilder::new();
        push_left_rim(&mut lb, border_fg, card_bg, Some(open_hit.clone()));
        lb.push_hit(" ", pad_s, open_hit.clone());
        lb.push_hit(" ", Style::default().bg(t.oled_bg), open_hit.clone());
        lb.push_hit(
            display_url,
            Style::default().fg(t.oled_ink).bg(t.oled_bg),
            open_hit.clone(),
        );
        lb.push_hit(" ", Style::default().bg(t.oled_bg), open_hit.clone());
        lb.push_hit_pad_to(w.saturating_sub(1), ' ', pad_s, open_hit.clone());
        push_right_shadow(&mut lb, shadow_fg, t.chassis, Some(open_hit.clone()));
        rows.push(lb.finish());
    }

    // Row 4: solid 3D extruded keycap skirt + brutalist corner `▀▀▀▘`
    rows.push(keycap_lip_line(
        w,
        lip_fg,
        shadow_fg,
        t.chassis,
        Some(open_hit),
    ));
    FramedCard {
        lines: rows,
        border_fg,
        shadow_fg,
        card_bg,
    }
}

fn build_field_pad(
    app: &App,
    step_id: &str,
    num: usize,
    item: &FieldItem,
    w: u16,
    focused: bool,
) -> FramedCard {
    let t = app.theme;
    let flashed = app.is_recently_copied(&item.value);
    let copied = app.is_value_copied(step_id, &item.value);
    let card_bg = if focused || flashed {
        t.pad_hover
    } else {
        t.pad
    };
    let border_fg = if focused || flashed {
        t.accent
    } else {
        t.pad_border
    };
    let lip_fg = if focused || flashed {
        t.accent
    } else if copied {
        if t.is_light {
            t.ok_ink
        } else {
            t.led_ok
        }
    } else {
        t.pad_shadow
    };
    let shadow_fg = if focused || flashed {
        t.accent_deep
    } else if copied {
        t.ok_shadow
    } else {
        t.pad_shadow
    };
    let pad_s = Style::default().bg(card_bg);
    let hit = HitAction::CopyText {
        label: item.label.clone(),
        text: item.value.clone(),
    };

    let mut rows = Vec::with_capacity(5);

    // Row 0: flush top rim `▁▁▁ `
    rows.push(keycap_top_line(w, border_fg, t.chassis, Some(hit.clone())));

    // Row 1: ▏ [2] badge + copy status ▌
    {
        let mut lb = LineBuilder::new();
        push_left_rim(&mut lb, border_fg, card_bg, Some(hit.clone()));
        lb.push_hit(" ", pad_s, hit.clone());
        let badge_style = if focused || flashed {
            t.accent_keycap()
        } else {
            t.inv_badge()
        };
        lb.push_hit(format!(" {num} "), badge_style, hit.clone());

        let (status, status_fg) = if flashed {
            ("● Copied ", t.accent)
        } else if copied {
            ("● Ready ", t.ok_ink)
        } else {
            ("○ Copy ", t.muted)
        };
        let st_w = UnicodeWidthStr::width(status) as u16;
        lb.push_hit_pad_to(w.saturating_sub(1 + st_w), ' ', pad_s, hit.clone());
        lb.push_hit(
            status,
            Style::default()
                .fg(status_fg)
                .bg(card_bg)
                .add_modifier(Modifier::BOLD),
            hit.clone(),
        );
        push_right_shadow(&mut lb, shadow_fg, t.chassis, Some(hit.clone()));
        rows.push(lb.finish());
    }

    // Row 2: ▏ field label ▌
    {
        let mut lb = LineBuilder::new();
        push_left_rim(&mut lb, border_fg, card_bg, Some(hit.clone()));
        lb.push_hit(" ", pad_s, hit.clone());
        lb.push_hit(
            truncate_display(&item.label, w.saturating_sub(4) as usize),
            Style::default()
                .fg(t.ink)
                .bg(card_bg)
                .add_modifier(Modifier::BOLD),
            hit.clone(),
        );
        lb.push_hit_pad_to(w.saturating_sub(1), ' ', pad_s, hit.clone());
        push_right_shadow(&mut lb, shadow_fg, t.chassis, Some(hit.clone()));
        rows.push(lb.finish());
    }

    // Row 3: ▏ recessed OLED value slot — glowing led_ok once copied ▌
    {
        let slot_w = w.saturating_sub(6) as usize;
        let single_line = item.value.replace('\n', " ");
        let shown = pad_or_truncate(&truncate_mid(&single_line, slot_w), slot_w);
        let val_fg = if copied || flashed {
            t.led_ok
        } else {
            t.oled_ink
        };
        let mut lb = LineBuilder::new();
        push_left_rim(&mut lb, border_fg, card_bg, Some(hit.clone()));
        lb.push_hit(" ", pad_s, hit.clone());
        lb.push_hit(" ", Style::default().bg(t.oled_bg), hit.clone());
        lb.push_hit(
            shown,
            Style::default().fg(val_fg).bg(t.oled_bg),
            hit.clone(),
        );
        lb.push_hit(" ", Style::default().bg(t.oled_bg), hit.clone());
        lb.push_hit_pad_to(w.saturating_sub(1), ' ', pad_s, hit.clone());
        push_right_shadow(&mut lb, shadow_fg, t.chassis, Some(hit.clone()));
        rows.push(lb.finish());
    }

    // Row 4: solid 3D extruded keycap skirt + brutalist corner `▀▀▀▘`
    rows.push(keycap_lip_line(w, lip_fg, shadow_fg, t.chassis, Some(hit)));
    FramedCard {
        lines: rows,
        border_fg,
        shadow_fg,
        card_bg,
    }
}

fn build_input_pad(
    app: &App,
    input_idx: usize,
    num: usize,
    input: &InputField,
    w: u16,
    focused: bool,
) -> FramedCard {
    let t = app.theme;
    let editing_state = match &app.mode {
        Mode::InsertInput {
            input_idx: idx,
            buffer,
            cursor,
            reveal,
        } if *idx == input_idx => Some((buffer.as_str(), *cursor, *reveal)),
        _ => None,
    };
    let editing = editing_state.is_some();
    let filled = input.has_value();
    let card_bg = if editing || focused {
        t.pad_hover
    } else {
        t.pad
    };
    let border_fg = if editing || focused {
        t.accent
    } else {
        t.pad_border
    };
    let lip_fg = if editing || focused {
        t.accent
    } else if filled {
        if t.is_light {
            t.ok_ink
        } else {
            t.led_ok
        }
    } else {
        t.pad_shadow
    };
    let shadow_fg = if editing || focused {
        t.accent_deep
    } else if filled {
        t.ok_shadow
    } else {
        t.pad_shadow
    };
    let pad_s = Style::default().bg(card_bg);
    let hit = HitAction::EditInput(input_idx);

    let mut rows = Vec::with_capacity(if editing { 6 } else { 5 });

    // Row 0: flush top rim `▁▁▁ `
    rows.push(keycap_top_line(w, border_fg, t.chassis, Some(hit.clone())));

    // Row 1: ▏ [1] badge + status ▌
    {
        let mut lb = LineBuilder::new();
        push_left_rim(&mut lb, border_fg, card_bg, Some(hit.clone()));
        lb.push_hit(" ", pad_s, hit.clone());
        let badge_style = if editing || focused {
            t.accent_keycap()
        } else {
            t.inv_badge()
        };
        lb.push_hit(format!(" {num} "), badge_style, hit.clone());

        let (status, status_fg) = if editing {
            ("● REC ", t.accent)
        } else if filled {
            ("● Saved ", t.ok_ink)
        } else {
            ("○ Empty ", t.muted)
        };
        let st_w = UnicodeWidthStr::width(status) as u16;
        lb.push_hit_pad_to(w.saturating_sub(1 + st_w), ' ', pad_s, hit.clone());
        lb.push_hit(
            status,
            Style::default()
                .fg(status_fg)
                .bg(card_bg)
                .add_modifier(Modifier::BOLD),
            hit.clone(),
        );
        push_right_shadow(&mut lb, shadow_fg, t.chassis, Some(hit.clone()));
        rows.push(lb.finish());
    }

    // Row 2: ▏ label + subtle (secret) tag ▌
    {
        let mut lb = LineBuilder::new();
        push_left_rim(&mut lb, border_fg, card_bg, Some(hit.clone()));
        lb.push_hit(" ", pad_s, hit.clone());
        let secret_tag = if input.secret { " (secret)" } else { "" };
        let tag_w = UnicodeWidthStr::width(secret_tag) as u16;
        let lbl_avail = w.saturating_sub(4 + tag_w) as usize;
        lb.push_hit(
            truncate_display(input.display_label(), lbl_avail),
            Style::default()
                .fg(t.ink)
                .bg(card_bg)
                .add_modifier(Modifier::BOLD),
            hit.clone(),
        );
        if input.secret && lb.col() + tag_w < w.saturating_sub(1) {
            lb.push_hit(
                secret_tag,
                Style::default().fg(t.muted).bg(card_bg),
                hit.clone(),
            );
        }
        lb.push_hit_pad_to(w.saturating_sub(1), ' ', pad_s, hit.clone());
        push_right_shadow(&mut lb, shadow_fg, t.chassis, Some(hit.clone()));
        rows.push(lb.finish());
    }

    // Row 3: ▏ recessed OLED input well ▌
    {
        let slot_w = w.saturating_sub(6) as usize;
        let mut lb = LineBuilder::new();
        push_left_rim(&mut lb, border_fg, card_bg, Some(hit.clone()));
        lb.push_hit(" ", pad_s, hit.clone());
        lb.push_hit(" ", Style::default().bg(t.oled_bg), hit.clone());

        if let Some((buf, cursor, reveal)) = editing_state {
            let masked = input.secret && !reveal;
            let (before, after) = render_input_with_cursor(buf, cursor, masked, slot_w.max(4));
            let used = UnicodeWidthStr::width(before.as_str())
                + 1
                + UnicodeWidthStr::width(after.as_str());
            lb.push_hit(
                before,
                Style::default().fg(t.oled_ink).bg(t.oled_bg),
                hit.clone(),
            );
            lb.push_hit(
                "█",
                Style::default()
                    .fg(t.accent_oled)
                    .bg(t.oled_bg)
                    .add_modifier(Modifier::BOLD),
                hit.clone(),
            );
            lb.push_hit(
                after,
                Style::default().fg(t.oled_ink).bg(t.oled_bg),
                hit.clone(),
            );
            if used < slot_w {
                lb.push_hit(
                    " ".repeat(slot_w - used),
                    Style::default().bg(t.oled_bg),
                    hit.clone(),
                );
            }
        } else if let Some(val) = input.value.as_deref().filter(|v| !v.is_empty()) {
            let shown = if input.secret {
                "•".repeat(val.chars().count().clamp(8, 20))
            } else {
                val.to_string()
            };
            lb.push_hit(
                pad_or_truncate(&shown, slot_w),
                Style::default().fg(t.oled_ink).bg(t.oled_bg),
                hit.clone(),
            );
        } else {
            let placeholder = input
                .placeholder
                .as_deref()
                .unwrap_or("Press i to enter value");
            lb.push_hit(
                pad_or_truncate(placeholder, slot_w),
                Style::default().fg(t.oled_muted).bg(t.oled_bg),
                hit.clone(),
            );
        }

        lb.push_hit(" ", Style::default().bg(t.oled_bg), hit.clone());
        lb.push_hit_pad_to(w.saturating_sub(1), ' ', pad_s, hit.clone());
        push_right_shadow(&mut lb, shadow_fg, t.chassis, Some(hit.clone()));
        rows.push(lb.finish());
    }

    // Row 4 (only when editing): inline controls hint
    if let Some((_, _, reveal)) = editing_state {
        let hint = if input.secret {
            if reveal {
                "Ctrl+r mask  Tab next  Enter save"
            } else {
                "Ctrl+r reveal  Tab next  Enter save"
            }
        } else {
            "Tab next  Enter save  Esc done"
        };
        let mut lb = LineBuilder::new();
        push_left_rim(&mut lb, border_fg, card_bg, Some(hit.clone()));
        lb.push_hit(" ", pad_s, hit.clone());
        lb.push_hit(
            truncate_display(hint, w.saturating_sub(4) as usize),
            Style::default().fg(t.muted).bg(card_bg),
            hit.clone(),
        );
        lb.push_hit_pad_to(w.saturating_sub(1), ' ', pad_s, hit.clone());
        push_right_shadow(&mut lb, shadow_fg, t.chassis, Some(hit.clone()));
        rows.push(lb.finish());
    }

    // Bottom 3D extruded keycap skirt + brutalist corner `▀▀▀▘`
    rows.push(keycap_lip_line(w, lip_fg, shadow_fg, t.chassis, Some(hit)));
    FramedCard {
        lines: rows,
        border_fg,
        shadow_fg,
        card_bg,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_transport_card(
    app: &App,
    step: &Step,
    block_idx: usize,
    num: usize,
    item: &CopyItem,
    runtime: Option<&StepRuntimeOutputs>,
    w: u16,
    focused: bool,
) -> Vec<VirtualLine> {
    let t = app.theme;
    let is_cmd = item.kind == CopyKind::Command;
    let label = item
        .label
        .clone()
        .unwrap_or_else(|| kind_display(item.kind).to_string());
    let active_run = app.runner.active().filter(|run| {
        run.target.step_id == step.id
            && matches!(run.target.kind, RunKind::Block { block_idx: bi, .. } if bi == block_idx)
    });
    let is_running = active_run.is_some();
    let out_res = runtime.and_then(|r| r.block_outputs.get(&block_idx));
    let failed = out_res.is_some_and(|r| r.exit_code != 0);
    let passed = out_res.is_some_and(|r| r.exit_code == 0);
    let copied_flash = app.is_recently_copied(&item.content);
    let card_bg = if focused { t.pad_hover } else { t.pad };
    let border_fg = if focused {
        t.accent
    } else if failed {
        t.led_err
    } else if passed {
        if t.is_light {
            t.ok_ink
        } else {
            t.led_ok
        }
    } else {
        t.pad_border
    };
    let lip_fg = if focused {
        t.accent
    } else if failed {
        t.led_err
    } else if passed {
        if t.is_light {
            t.ok_ink
        } else {
            t.led_ok
        }
    } else {
        t.pad_shadow
    };
    let shadow_fg = if focused {
        t.accent_deep
    } else if failed {
        t.err_shadow
    } else if passed {
        t.ok_shadow
    } else {
        t.pad_shadow
    };
    let pad_s = Style::default().bg(card_bg);

    let mut rows = Vec::new();
    let mut header_btns: Vec<InlineButtonSpec> = Vec::new();

    // Row 0: flush top rim `▁▁▁ `
    rows.push(keycap_top_line(w, border_fg, t.chassis, None));

    // Row 1: ▏ [1] label  command          ▏▶ Run ▌  ▏Copy ▌ ▌
    {
        let run_btn = if let Some(run) = active_run {
            format!(" ◌ {:.1}s ", run.started_at.elapsed().as_secs_f32())
        } else {
            " ▶ Run ".to_string()
        };
        let copy_btn = if copied_flash {
            " ● Copied "
        } else {
            " Copy "
        };
        let copy_total_w = UnicodeWidthStr::width(copy_btn) as u16 + 2; // ▏ + lbl + ▌
        let run_total_w = UnicodeWidthStr::width(run_btn.as_str()) as u16 + 2;
        let btns_w = if is_cmd {
            run_total_w + 1 + copy_total_w + 1
        } else {
            copy_total_w + 1
        };

        let mut lb = LineBuilder::new();
        push_left_rim(&mut lb, border_fg, card_bg, None);
        lb.push(" ", pad_s);
        let badge_style = if focused {
            t.accent_keycap()
        } else {
            t.inv_badge()
        };
        lb.push(format!(" {num} "), badge_style);
        lb.push(" ", pad_s);

        let kind_tag = format!("  {}", kind_tag_lower(item.kind));
        let kind_w = UnicodeWidthStr::width(kind_tag.as_str()) as u16;
        let lbl_avail = w.saturating_sub(lb.col() + btns_w + kind_w + 2) as usize;
        lb.push(
            truncate_display(&label, lbl_avail),
            Style::default()
                .fg(t.ink)
                .bg(card_bg)
                .add_modifier(Modifier::BOLD),
        );
        if lb.col() + kind_w + btns_w + 1 < w {
            lb.push(kind_tag, Style::default().fg(t.muted).bg(card_bg));
        }

        lb.push_pad_to(w.saturating_sub(1 + btns_w), ' ', pad_s);
        if is_cmd {
            let start_col = lb.col();
            let run_style = if is_running {
                t.accent_keycap()
            } else {
                t.inv_badge()
            };
            let run_bg = run_style.bg.unwrap_or(t.ink);
            let run_lip = if is_running {
                t.accent_deep
            } else {
                t.pad_shadow
            };
            let run_action = if is_running {
                HitAction::CancelRun
            } else {
                HitAction::RunBlock {
                    block_idx,
                    label: label.clone(),
                    command: item.content.clone(),
                }
            };
            lb.push_hit(
                "▏",
                Style::default()
                    .fg(if is_running { t.accent } else { t.ink })
                    .bg(run_bg),
                run_action.clone(),
            );
            lb.push_hit(run_btn, run_style, run_action.clone());
            lb.push_hit(
                "▌",
                Style::default().fg(run_lip).bg(card_bg),
                run_action.clone(),
            );
            header_btns.push(InlineButtonSpec {
                start_col,
                total_w: run_total_w,
                lip_fg: run_lip,
                shadow_fg: run_lip,
                action: run_action,
            });
            lb.push(" ", pad_s);
        }

        let copy_start = lb.col();
        let copy_bg = t.chassis_dark;
        let copy_style = if copied_flash {
            Style::default()
                .fg(t.ok_ink)
                .bg(copy_bg)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default()
                .fg(t.ink2)
                .bg(copy_bg)
                .add_modifier(Modifier::BOLD)
        };
        let copy_action = HitAction::CopyText {
            label: label.clone(),
            text: item.content.clone(),
        };
        let copy_lip = if copied_flash {
            t.ok_shadow
        } else {
            t.pad_shadow
        };
        lb.push_hit(
            "▏",
            Style::default().fg(t.pad_border).bg(copy_bg),
            copy_action.clone(),
        );
        lb.push_hit(copy_btn, copy_style, copy_action.clone());
        lb.push_hit(
            "▌",
            Style::default().fg(copy_lip).bg(card_bg),
            copy_action.clone(),
        );
        header_btns.push(InlineButtonSpec {
            start_col: copy_start,
            total_w: copy_total_w,
            lip_fg: copy_lip,
            shadow_fg: copy_lip,
            action: copy_action,
        });

        lb.push(" ", pad_s);
        push_right_shadow(&mut lb, shadow_fg, t.chassis, None);
        rows.push(lb.finish());
    }

    // Row 2: extruded 3D keycap lips directly beneath Run / Copy transport buttons + breathing room
    rows.push(build_button_lip_row(
        w,
        border_fg,
        shadow_fg,
        card_bg,
        t.chassis,
        &header_btns,
    ));

    // Recessed OLED code/command well — SAFE CLICK: always CopyText, never executes!
    let well_inner_w = w.saturating_sub(6).max(8) as usize;
    let wrapped = wrap_text(
        &item.content,
        well_inner_w
            .saturating_sub(if is_cmd { 2 } else { 0 })
            .max(6),
    );
    let max_code_lines = 6usize;
    let extra_lines = wrapped.len().saturating_sub(max_code_lines);
    let well_hit = HitAction::CopyText {
        label: label.clone(),
        text: item.content.clone(),
    };
    for (idx, line_txt) in wrapped.into_iter().take(max_code_lines).enumerate() {
        let mut lb = LineBuilder::new();
        push_left_rim(&mut lb, border_fg, card_bg, None);
        lb.push(" ", pad_s);
        lb.push_hit(" ", Style::default().bg(t.oled_bg), well_hit.clone());
        if is_cmd {
            lb.push_hit(
                if idx == 0 { "$ " } else { "  " },
                Style::default()
                    .fg(t.accent_oled)
                    .bg(t.oled_bg)
                    .add_modifier(Modifier::BOLD),
                well_hit.clone(),
            );
        }
        lb.push_hit(
            line_txt,
            Style::default().fg(t.oled_ink).bg(t.oled_bg),
            well_hit.clone(),
        );
        lb.push_hit_pad_to(
            w.saturating_sub(2),
            ' ',
            Style::default().bg(t.oled_bg),
            well_hit.clone(),
        );
        lb.push(" ", pad_s);
        push_right_shadow(&mut lb, shadow_fg, t.chassis, None);
        rows.push(lb.finish());
    }
    if extra_lines > 0 {
        let mut lb = LineBuilder::new();
        push_left_rim(&mut lb, border_fg, card_bg, None);
        lb.push(" ", pad_s);
        lb.push_hit(
            format!(
                " … +{extra_lines} more line{}",
                if extra_lines == 1 { "" } else { "s" }
            ),
            Style::default().fg(t.oled_muted).bg(t.oled_bg),
            well_hit.clone(),
        );
        lb.push_hit_pad_to(
            w.saturating_sub(2),
            ' ',
            Style::default().bg(t.oled_bg),
            well_hit,
        );
        lb.push(" ", pad_s);
        push_right_shadow(&mut lb, shadow_fg, t.chassis, None);
        rows.push(lb.finish());
    }

    // Per-block inline output sub-well inside the same hardware frame
    if let Some(res) = out_res {
        rows.extend(build_inline_output_well(
            app,
            res,
            w,
            border_fg,
            shadow_fg,
            card_bg,
            t.oled_panel,
            8,
        ));
    }

    // Bottom 3D extruded keycap skirt + brutalist corner `▀▀▀▘`
    rows.push(keycap_lip_line(w, lip_fg, shadow_fg, t.chassis, None));
    rows
}

fn build_verify_card(
    app: &App,
    step: &Step,
    num: usize,
    verify_cmd: &str,
    runtime: Option<&StepRuntimeOutputs>,
    w: u16,
    focused: bool,
) -> Vec<VirtualLine> {
    let t = app.theme;
    let active_run = app
        .runner
        .active()
        .filter(|run| run.target.step_id == step.id && matches!(run.target.kind, RunKind::Verify));
    let is_running = active_run.is_some();
    let out_res = runtime.and_then(|r| r.verify_output.as_ref());
    let failed = out_res.is_some_and(|r| r.exit_code != 0) && !step.status.is_finished();
    let passed = out_res.is_some_and(|r| r.exit_code == 0);
    let blink_on = (app.tick / 4).is_multiple_of(2);

    let card_bg = if focused { t.pad_hover } else { t.pad };
    let border_fg = if failed {
        t.led_err
    } else if passed {
        if t.is_light {
            t.ok_ink
        } else {
            t.led_ok
        }
    } else if focused {
        t.accent
    } else {
        t.pad_border
    };
    let lip_fg = if failed {
        t.led_err
    } else if passed {
        if t.is_light {
            t.ok_ink
        } else {
            t.led_ok
        }
    } else if focused {
        t.accent
    } else {
        t.pad_shadow
    };
    let shadow_fg = if failed {
        t.err_shadow
    } else if passed {
        t.ok_shadow
    } else if focused {
        t.accent_deep
    } else {
        t.pad_shadow
    };
    let pad_s = Style::default().bg(card_bg);

    let mut rows = Vec::new();
    let mut header_btns: Vec<InlineButtonSpec> = Vec::new();

    // Row 0: flush top rim `▁▁▁ `
    rows.push(keycap_top_line(w, border_fg, t.chassis, None));

    // Row 1: ▏ [2] Verify  ● FAULT   ▏ f  Ask Claude to fix ▌ ▏ v  Verify ▌ ▌
    {
        let fix_btn = " f  Ask Claude to fix ";
        let ver_btn = if let Some(run) = active_run {
            format!(" ◌ {:.1}s ", run.started_at.elapsed().as_secs_f32())
        } else {
            " v  Verify ".to_string()
        };
        let fix_total_w = UnicodeWidthStr::width(fix_btn) as u16 + 2;
        let ver_total_w = UnicodeWidthStr::width(ver_btn.as_str()) as u16 + 2;
        let fix_w = if failed { fix_total_w + 1 } else { 0 };
        let btns_w = fix_w + ver_total_w + 1;

        let mut lb = LineBuilder::new();
        push_left_rim(&mut lb, border_fg, card_bg, None);
        lb.push(" ", pad_s);
        let badge_style = if focused {
            t.accent_keycap()
        } else {
            t.inv_badge()
        };
        lb.push(format!(" {num} "), badge_style);
        lb.push(
            " Verify ",
            Style::default()
                .fg(if failed { t.err_ink } else { t.ink })
                .bg(card_bg)
                .add_modifier(Modifier::BOLD),
        );

        if is_running {
            lb.push(
                " ◌ Checking",
                Style::default()
                    .fg(t.accent)
                    .bg(card_bg)
                    .add_modifier(Modifier::BOLD),
            );
        } else if failed {
            let fg = if blink_on { t.err_ink } else { t.muted };
            lb.push(
                " ● FAULT",
                Style::default()
                    .fg(fg)
                    .bg(card_bg)
                    .add_modifier(Modifier::BOLD),
            );
        } else if passed {
            lb.push(
                " ● PASS",
                Style::default()
                    .fg(t.ok_ink)
                    .bg(card_bg)
                    .add_modifier(Modifier::BOLD),
            );
        }

        lb.push_pad_to(w.saturating_sub(1 + btns_w), ' ', pad_s);
        if failed && lb.col() + btns_w < w {
            let fix_start = lb.col();
            lb.push_hit(
                "▏",
                Style::default().fg(t.accent).bg(t.accent),
                HitAction::DiagnoseFault,
            );
            lb.push_hit(fix_btn, t.accent_keycap(), HitAction::DiagnoseFault);
            lb.push_hit(
                "▌",
                Style::default().fg(t.accent_deep).bg(card_bg),
                HitAction::DiagnoseFault,
            );
            header_btns.push(InlineButtonSpec {
                start_col: fix_start,
                total_w: fix_total_w,
                lip_fg: t.accent_deep,
                shadow_fg: t.accent_deep,
                action: HitAction::DiagnoseFault,
            });
            lb.push(" ", pad_s);
        }
        let ver_start = lb.col();
        let ver_style = if is_running {
            t.accent_keycap()
        } else {
            t.inv_badge()
        };
        let ver_bg = ver_style.bg.unwrap_or(t.ink);
        let ver_lip = if is_running {
            t.accent_deep
        } else {
            t.pad_shadow
        };
        let ver_hit = if is_running {
            HitAction::CancelRun
        } else {
            HitAction::RunVerify
        };
        lb.push_hit(
            "▏",
            Style::default()
                .fg(if is_running { t.accent } else { t.ink })
                .bg(ver_bg),
            ver_hit.clone(),
        );
        lb.push_hit(ver_btn, ver_style, ver_hit.clone());
        lb.push_hit(
            "▌",
            Style::default().fg(ver_lip).bg(card_bg),
            ver_hit.clone(),
        );
        header_btns.push(InlineButtonSpec {
            start_col: ver_start,
            total_w: ver_total_w,
            lip_fg: ver_lip,
            shadow_fg: ver_lip,
            action: ver_hit,
        });

        lb.push(" ", pad_s);
        push_right_shadow(&mut lb, shadow_fg, t.chassis, None);
        rows.push(lb.finish());
    }

    // Row 2: extruded 3D keycap lips directly beneath Fix / Verify transport buttons
    rows.push(build_button_lip_row(
        w,
        border_fg,
        shadow_fg,
        card_bg,
        t.chassis,
        &header_btns,
    ));

    // Recessed readout well inside `▏  ...  ▌`
    if let Some(res) = out_res {
        let well_bg = if failed { t.oled_fault_bg } else { t.oled_bg };
        rows.extend(build_inline_output_well(
            app, res, w, border_fg, shadow_fg, card_bg, well_bg, 8,
        ));
    } else {
        let well_inner_w = w.saturating_sub(8).max(8) as usize;
        let wrapped = wrap_text(verify_cmd, well_inner_w);
        let max_lines = 4usize;
        let extra = wrapped.len().saturating_sub(max_lines);
        let well_hit = HitAction::CopyText {
            label: "Verify command".to_string(),
            text: verify_cmd.to_string(),
        };
        for (idx, line_txt) in wrapped.into_iter().take(max_lines).enumerate() {
            let mut lb = LineBuilder::new();
            push_left_rim(&mut lb, border_fg, card_bg, None);
            lb.push(" ", pad_s);
            lb.push_hit(
                if idx == 0 { " $ " } else { "   " },
                Style::default().fg(t.oled_muted).bg(t.oled_bg),
                well_hit.clone(),
            );
            lb.push_hit(
                line_txt,
                Style::default().fg(t.oled_ink).bg(t.oled_bg),
                well_hit.clone(),
            );
            lb.push_hit_pad_to(
                w.saturating_sub(2),
                ' ',
                Style::default().bg(t.oled_bg),
                well_hit.clone(),
            );
            lb.push(" ", pad_s);
            push_right_shadow(&mut lb, shadow_fg, t.chassis, None);
            rows.push(lb.finish());
        }
        if extra > 0 {
            let mut lb = LineBuilder::new();
            push_left_rim(&mut lb, border_fg, card_bg, None);
            lb.push(" ", pad_s);
            lb.push_hit(
                format!(" … +{extra} more line{}", if extra == 1 { "" } else { "s" }),
                Style::default().fg(t.oled_muted).bg(t.oled_bg),
                well_hit.clone(),
            );
            lb.push_hit_pad_to(
                w.saturating_sub(2),
                ' ',
                Style::default().bg(t.oled_bg),
                well_hit,
            );
            lb.push(" ", pad_s);
            push_right_shadow(&mut lb, shadow_fg, t.chassis, None);
            rows.push(lb.finish());
        }
    }

    // Bottom 3D extruded keycap skirt + brutalist corner `▀▀▀▘`
    rows.push(keycap_lip_line(w, lip_fg, shadow_fg, t.chassis, None));
    rows
}

#[allow(clippy::too_many_arguments)]
fn build_inline_output_well(
    app: &App,
    res: &CommandResult,
    card_w: u16,
    border_fg: Color,
    shadow_fg: Color,
    card_bg: Color,
    well_bg: Color,
    max_lines: usize,
) -> Vec<VirtualLine> {
    let t = app.theme;
    let failed = res.exit_code != 0;
    let rail_fg = if failed { t.led_err } else { t.led_ok };
    let pad_s = Style::default().bg(card_bg);
    let well_s = Style::default().bg(well_bg);

    let combined = match (res.stdout.trim().is_empty(), res.stderr.trim().is_empty()) {
        (false, false) => format!("{}\n{}", res.stdout.trim(), res.stderr.trim()),
        (false, true) => res.stdout.trim().to_string(),
        (true, false) => res.stderr.trim().to_string(),
        (true, true) => format!("Exit {} ({}ms)", res.exit_code, res.duration_ms),
    };
    let copied_flash = app.is_recently_copied(&combined);

    let mut rows = Vec::new();

    // Header row inside output sub-well
    {
        let copy_chip = if copied_flash {
            " ● Copied "
        } else {
            " Copy "
        };
        let copy_w = UnicodeWidthStr::width(copy_chip) as u16 + 1; // chip + ▌
        let summary = format!(" Exit {}  {}ms", res.exit_code, res.duration_ms);
        let mut lb = LineBuilder::new();
        push_left_rim(&mut lb, border_fg, card_bg, None);
        lb.push(" ", pad_s);
        lb.push("▎", Style::default().fg(rail_fg).bg(well_bg));
        lb.push(
            summary,
            Style::default()
                .fg(rail_fg)
                .bg(well_bg)
                .add_modifier(Modifier::BOLD),
        );
        lb.push_pad_to(card_w.saturating_sub(copy_w + 3), ' ', well_s);
        let chip_style = if copied_flash {
            Style::default()
                .fg(t.led_ok)
                .bg(t.oled_rule)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default()
                .fg(t.oled_ink)
                .bg(t.oled_rule)
                .add_modifier(Modifier::BOLD)
        };
        let copy_act = HitAction::CopyText {
            label: "Output".to_string(),
            text: combined,
        };
        lb.push_hit(copy_chip, chip_style, copy_act.clone());
        lb.push_hit("▌", Style::default().fg(t.oled_bg).bg(well_bg), copy_act);
        lb.push(" ", well_s);
        lb.push(" ", pad_s);
        push_right_shadow(&mut lb, shadow_fg, t.chassis, None);
        rows.push(lb.finish());
    }

    let inner_w = card_w.saturating_sub(8).max(8) as usize;
    let mut all_out_lines: Vec<(String, Color)> = Vec::new();

    for (text, fg) in [
        (
            res.stdout.as_str(),
            if failed { t.oled_ink } else { t.led_ok },
        ),
        (res.stderr.as_str(), t.oled_ink),
    ] {
        if text.trim().is_empty() {
            continue;
        }
        for raw_line in text.lines() {
            for wrapped in wrap_text(raw_line, inner_w) {
                all_out_lines.push((wrapped, fg));
            }
        }
    }

    let extra = all_out_lines.len().saturating_sub(max_lines);
    for (wrapped, fg) in all_out_lines.into_iter().take(max_lines) {
        let mut lb = LineBuilder::new();
        push_left_rim(&mut lb, border_fg, card_bg, None);
        lb.push(" ", pad_s);
        lb.push("▎ ", Style::default().fg(rail_fg).bg(well_bg));
        lb.push(wrapped, Style::default().fg(fg).bg(well_bg));
        lb.push_pad_to(card_w.saturating_sub(2), ' ', well_s);
        lb.push(" ", pad_s);
        push_right_shadow(&mut lb, shadow_fg, t.chassis, None);
        rows.push(lb.finish());
    }

    if extra > 0 {
        let mut lb = LineBuilder::new();
        push_left_rim(&mut lb, border_fg, card_bg, None);
        lb.push(" ", pad_s);
        lb.push("▎ ", Style::default().fg(rail_fg).bg(well_bg));
        lb.push(
            format!("… +{extra} more line{}", if extra == 1 { "" } else { "s" }),
            Style::default().fg(t.oled_muted).bg(well_bg),
        );
        lb.push_pad_to(card_w.saturating_sub(2), ' ', well_s);
        lb.push(" ", pad_s);
        push_right_shadow(&mut lb, shadow_fg, t.chassis, None);
        rows.push(lb.finish());
    }

    rows
}

fn build_fallback_output_card(app: &App, res: &CommandResult, w: u16) -> Vec<VirtualLine> {
    let t = app.theme;
    let failed = res.exit_code != 0;
    let card_bg = t.pad;
    let border_fg = if failed {
        t.led_err
    } else if t.is_light {
        t.ok_ink
    } else {
        t.led_ok
    };
    let shadow_fg = if failed { t.err_shadow } else { t.ok_shadow };
    let pad_s = Style::default().bg(card_bg);
    let mut rows = Vec::new();

    rows.push(keycap_top_line(w, border_fg, t.chassis, None));

    let mut hdr = LineBuilder::new();
    push_left_rim(&mut hdr, border_fg, card_bg, None);
    hdr.push(" ", pad_s);
    hdr.push(
        "Output  ",
        Style::default()
            .fg(if failed { t.err_ink } else { t.ink })
            .bg(card_bg)
            .add_modifier(Modifier::BOLD),
    );
    let cmd_avail = w.saturating_sub(hdr.col() + 3) as usize;
    hdr.push(
        truncate_display(&res.command, cmd_avail),
        Style::default().fg(t.muted).bg(card_bg),
    );
    hdr.push_pad_to(w.saturating_sub(1), ' ', pad_s);
    push_right_shadow(&mut hdr, shadow_fg, t.chassis, None);
    rows.push(hdr.finish());

    let well_bg = if failed { t.oled_fault_bg } else { t.oled_bg };
    rows.extend(build_inline_output_well(
        app, res, w, border_fg, shadow_fg, card_bg, well_bg, 6,
    ));
    rows.push(keycap_lip_line(w, border_fg, shadow_fg, t.chassis, None));
    rows
}
