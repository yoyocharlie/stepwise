use crate::ui::app::{App, HitAction, HitRegion, Mode};
use crate::ui::text::{
    fill_rect, pad_or_truncate, register_line_hits, render_input_with_cursor, truncate_display,
    LineBuilder,
};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState,
};
use ratatui::Frame;

pub fn render_modal(frame: &mut Frame, app: &mut App, area: Rect) {
    match &app.mode {
        Mode::Help => render_help_modal(frame, app, area),
        Mode::EditNote { .. } => render_note_modal(frame, app, area),
        Mode::GuidePicker { .. } => render_picker_modal(frame, app, area),
        _ => {}
    }
}

fn centered_rect(area: Rect, max_w: u16, max_h: u16) -> Rect {
    let w = max_w
        .min(area.width.saturating_sub(4))
        .max(22)
        .min(area.width);
    let h = max_h
        .min(area.height.saturating_sub(2))
        .max(6)
        .min(area.height);
    let x = area.x + area.width.saturating_sub(w) / 2;
    let y = area.y + area.height.saturating_sub(h) / 2;
    Rect::new(x, y, w, h)
}

#[allow(clippy::too_many_arguments)]
fn prepare_modal_frame(
    frame: &mut Frame,
    app: &mut App,
    full_area: Rect,
    modal: Rect,
    stamp: &str,
    stamp_style: Style,
    title: &str,
    border_fg: Color,
) -> Rect {
    let t = app.theme;

    // Modal hit-gating: clicking anywhere outside modal closes it without firing background pads;
    // clicking dead interior space hits Noop so modal stays open.
    app.hits.push(HitRegion {
        rect: full_area,
        action: HitAction::CloseModal,
    });
    app.hits.push(HitRegion {
        rect: modal,
        action: HitAction::Noop,
    });

    frame.render_widget(Clear, modal);
    fill_rect(frame.buffer_mut(), modal, t.chassis_dark);

    // Brutalist offset drop shadow (right + bottom edge)
    if !t.no_color {
        let shadow_bg = if t.is_light { t.ink } else { t.pad_shadow };
        let sh_right_x = modal.x.saturating_add(modal.width);
        let sh_bot_y = modal.y.saturating_add(modal.height);
        if sh_right_x < full_area.x.saturating_add(full_area.width) && modal.height >= 2 {
            fill_rect(
                frame.buffer_mut(),
                Rect::new(sh_right_x, modal.y + 1, 1, modal.height),
                shadow_bg,
            );
        }
        if sh_bot_y < full_area.y.saturating_add(full_area.height) && modal.width >= 2 {
            let bot_w = modal.width.min(
                full_area
                    .x
                    .saturating_add(full_area.width)
                    .saturating_sub(modal.x + 1),
            );
            fill_rect(
                frame.buffer_mut(),
                Rect::new(modal.x + 1, sh_bot_y, bot_w, 1),
                shadow_bg,
            );
        }
    }

    let block = Block::default()
        .title(Line::from(vec![
            Span::styled(stamp.to_string(), stamp_style),
            Span::styled(
                format!(" {title} "),
                Style::default()
                    .fg(t.ink)
                    .bg(t.chassis_dark)
                    .add_modifier(Modifier::BOLD),
            ),
        ]))
        .borders(Borders::ALL)
        .border_type(BorderType::Thick)
        .border_style(Style::default().fg(border_fg).bg(t.chassis_dark));
    let inner = block.inner(modal);
    frame.render_widget(block, modal);
    inner
}

fn render_help_modal(frame: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme;
    let modal = centered_rect(area, 76, 22);
    let inner = prepare_modal_frame(
        frame,
        app,
        area,
        modal,
        " ◆ ",
        t.accent_keycap(),
        "Controls",
        t.bezel,
    );

    if inner.width < 12 || inner.height < 3 {
        return;
    }

    let rows: [(&str, &str); 18] = [
        ("Tab / Shift+Tab", "Switch layout mode (DECK, CO-OP, OLED)"),
        (
            "h / l  or  Left/Right",
            "Switch focus between Channels and Deck",
        ),
        ("{ / }", "Previous or next channel from any focus"),
        (
            "j / k  or  Up/Down",
            "Navigate channels, pads, or scroll OLED",
        ),
        ("gg / G", "Jump to top or bottom of focused pane"),
        ("J / K  or  PgUp/PgDn", "Scroll active pane"),
        (
            "Space / s / u",
            "Toggle Done, toggle Skipped, or Undo (stationary)",
        ),
        (
            "1-9",
            "Trigger pad (Open URL, Copy field, Run, Verify, Input)",
        ),
        (
            "o / y / Y",
            "Open URL, Copy item safely (never runs), Copy step",
        ),
        ("x / v", "Run command or Verify check asynchronously"),
        ("f", "Send failed output diagnostics to Claude"),
        ("Esc / Ctrl+x", "Cancel active run, or leave OLED focus"),
        (
            "i",
            "Edit input field (Tab next, Ctrl+r reveal, Enter save)",
        ),
        (
            "m",
            "Focus inline OLED composer (Esc keeps draft, Up/Down scrolls)",
        ),
        (
            "S",
            "Send progress or confirm masked input handoff to Claude",
        ),
        ("n / b", "Edit channel note or mark Blocked for Claude"),
        (
            ": / /",
            "Command palette (:mode, :theme, :3) or Channel search",
        ),
        (
            "t / z / p / [ / ]",
            "Cycle faceplate, Zen mode, Guide picker, Switch guide",
        ),
    ];

    let body_h = inner.height.saturating_sub(2);
    let total_rows = rows.len() as u16;
    let max_scroll = total_rows.saturating_sub(body_h);
    app.help_max_scroll = max_scroll;
    if app.help_scroll > max_scroll {
        app.help_scroll = max_scroll;
    }

    let bg = t.chassis_dark;
    let key_col_w = 23u16.min(inner.width / 2);
    let desc_w = inner.width.saturating_sub(key_col_w + 3) as usize;

    let mut visible: Vec<Line<'static>> = Vec::new();
    for (k, desc) in rows
        .iter()
        .skip(app.help_scroll as usize)
        .take(body_h as usize)
    {
        let mut lb = LineBuilder::new();
        lb.push(" ", Style::default().bg(bg));
        lb.push(
            pad_or_truncate(k, key_col_w as usize),
            Style::default()
                .fg(t.accent)
                .bg(bg)
                .add_modifier(Modifier::BOLD),
        );
        lb.push(" ", Style::default().bg(bg));
        lb.push(
            truncate_display(desc, desc_w),
            Style::default().fg(t.ink).bg(bg),
        );
        lb.push_pad_to(inner.width, ' ', Style::default().bg(bg));
        visible.push(lb.finish().line);
    }

    let list_area = Rect::new(inner.x, inner.y, inner.width, body_h);
    frame.render_widget(Paragraph::new(visible), list_area);

    if total_rows > body_h {
        let mut sb_state =
            ScrollbarState::new(max_scroll as usize).position(app.help_scroll as usize);
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(None)
            .end_symbol(None)
            .track_symbol(Some("│"))
            .thumb_symbol("┃")
            .thumb_style(Style::default().fg(t.muted).bg(bg))
            .track_style(Style::default().fg(t.bezel).bg(bg));
        frame.render_stateful_widget(scrollbar, list_area, &mut sb_state);
    }

    // Bottom close button row
    let foot_y = inner.y + inner.height - 1;
    let mut flb = LineBuilder::new();
    flb.push(" ", Style::default().bg(bg));
    flb.push_hit(" Esc  Close ", t.accent_keycap(), HitAction::CloseModal);
    flb.push("  ", Style::default().bg(bg));
    flb.push(
        "j/k scroll  click outside to dismiss",
        Style::default().fg(t.muted).bg(bg),
    );
    flb.push_pad_to(inner.width, ' ', Style::default().bg(bg));
    let vl = flb.finish();
    register_line_hits(&mut app.hits, inner.x, foot_y, inner.width, &vl.hits);
    frame.render_widget(
        Paragraph::new(vl.line),
        Rect::new(inner.x, foot_y, inner.width, 1),
    );
}

fn render_note_modal(frame: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme;
    let Mode::EditNote {
        ref buffer,
        cursor,
        mark_blocked,
    } = app.mode
    else {
        return;
    };
    let buffer = buffer.clone();

    let modal = centered_rect(area, 68, 7);
    let (stamp, stamp_style, title, border_fg) = if mark_blocked {
        (" ▲ ", t.warn_keycap(), "Blocker reason", t.warn_ink)
    } else {
        (" ◆ ", t.accent_keycap(), "Channel note", t.accent)
    };
    let inner = prepare_modal_frame(
        frame,
        app,
        area,
        modal,
        stamp,
        stamp_style,
        title,
        border_fg,
    );

    if inner.width < 10 || inner.height < 3 {
        return;
    }

    let bg = t.chassis_dark;
    let prompt = if mark_blocked {
        "Describe what is blocking this channel (alerts Claude on Enter):"
    } else {
        "Add a note for this channel:"
    };

    let field_w = inner.width.saturating_sub(4) as usize;
    let (before, after) = render_input_with_cursor(&buffer, cursor, false, field_w.max(4));

    let mut lines = Vec::new();
    {
        let mut lb = LineBuilder::new();
        lb.push(" ", Style::default().bg(bg));
        lb.push(
            truncate_display(prompt, inner.width.saturating_sub(2) as usize),
            Style::default().fg(t.muted).bg(bg),
        );
        lb.push_pad_to(inner.width, ' ', Style::default().bg(bg));
        lines.push(lb.finish().line);
    }
    {
        let mut lb = LineBuilder::new();
        lb.push_pad_to(inner.width, ' ', Style::default().bg(bg));
        lines.push(lb.finish().line);
    }
    // Recessed OLED input well
    {
        let mut lb = LineBuilder::new();
        lb.push(" ", Style::default().bg(bg));
        lb.push(" ", Style::default().bg(t.oled_bg));
        lb.push(before, Style::default().fg(t.oled_ink).bg(t.oled_bg));
        lb.push(
            "█",
            Style::default()
                .fg(t.accent_oled)
                .bg(t.oled_bg)
                .add_modifier(Modifier::BOLD),
        );
        lb.push(after, Style::default().fg(t.oled_ink).bg(t.oled_bg));
        lb.push_pad_to(
            inner.width.saturating_sub(1),
            ' ',
            Style::default().bg(t.oled_bg),
        );
        lb.push(" ", Style::default().bg(bg));
        lines.push(lb.finish().line);
    }
    {
        let mut lb = LineBuilder::new();
        lb.push_pad_to(inner.width, ' ', Style::default().bg(bg));
        lines.push(lb.finish().line);
    }
    {
        let mut lb = LineBuilder::new();
        lb.push(" ", Style::default().bg(bg));
        lb.push(
            "Enter save  Esc cancel  Ctrl+u clear  Ctrl+k kill",
            Style::default().fg(t.muted).bg(bg),
        );
        lb.push_pad_to(inner.width, ' ', Style::default().bg(bg));
        lines.push(lb.finish().line);
    }

    lines.truncate(inner.height as usize);
    frame.render_widget(Paragraph::new(lines), inner);
}

fn render_picker_modal(frame: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme;
    let Mode::GuidePicker {
        selected,
        ref guides,
    } = app.mode
    else {
        return;
    };
    let guides_clone = guides.clone();

    let modal = centered_rect(area, 74, 16);
    let inner = prepare_modal_frame(
        frame,
        app,
        area,
        modal,
        " ◆ ",
        t.accent_keycap(),
        "Switch guide",
        t.accent,
    );

    if inner.width < 10 || inner.height < 2 {
        return;
    }

    let bg = t.chassis_dark;
    let selected_summary = guides_clone
        .get(selected)
        .and_then(|g| g.summary.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let summary_h: u16 = if selected_summary.is_some() && inner.height >= 5 {
        1
    } else {
        0
    };
    let well_h = inner.height.saturating_sub(1 + summary_h);

    // Continuous recessed OLED bay for the entire guide list
    let well_rect = Rect::new(inner.x, inner.y, inner.width, well_h);
    fill_rect(frame.buffer_mut(), well_rect, t.oled_bg);

    if guides_clone.is_empty() {
        let mut lb = LineBuilder::new();
        lb.push(
            " No saved guides",
            Style::default().fg(t.oled_muted).bg(t.oled_bg),
        );
        lb.push_pad_to(inner.width, ' ', Style::default().bg(t.oled_bg));
        frame.render_widget(Paragraph::new(lb.finish().line), well_rect);
    } else {
        let active_id = app.guide.as_ref().map(|g| g.id.clone());
        let list_h = well_h as usize;
        let start_idx = if selected >= list_h && list_h > 0 {
            selected + 1 - list_h
        } else {
            0
        };

        let mut lines = Vec::new();
        for (row_offset, (idx, g)) in guides_clone
            .iter()
            .enumerate()
            .skip(start_idx)
            .take(list_h)
            .enumerate()
        {
            let is_sel = idx == selected;
            let is_cur = active_id.as_deref() == Some(g.id.as_str());
            let (done, total) = g.progress();
            let row_y = inner.y + row_offset as u16;
            let row_rect = Rect::new(inner.x, row_y, inner.width, 1);
            let hovered = !is_sel && app.is_hovered(row_rect);
            let row_bg = if is_sel || hovered {
                t.oled_panel
            } else {
                t.oled_bg
            };
            let dot_fg = if is_cur { t.led_ok } else { t.oled_muted };

            let prog = format!(" {:02}/{:02} ", done, total);
            let prog_w = prog.len() as u16;
            let title_avail = inner.width.saturating_sub(prog_w + 5) as usize;

            let mut lb = LineBuilder::new();
            lb.push(
                if is_sel { "▎" } else { " " },
                Style::default().fg(t.accent_oled).bg(row_bg),
            );
            lb.push(
                if is_cur { " ● " } else { " ○ " },
                Style::default().fg(dot_fg).bg(row_bg),
            );
            let mut tstyle = Style::default().fg(t.oled_ink).bg(row_bg);
            if is_sel {
                tstyle = tstyle.add_modifier(Modifier::BOLD);
            }
            lb.push(truncate_display(&g.title, title_avail), tstyle);
            lb.push_pad_to(
                inner.width.saturating_sub(prog_w),
                ' ',
                Style::default().bg(row_bg),
            );
            lb.push(prog, Style::default().fg(t.oled_muted).bg(row_bg));

            app.hits.push(HitRegion {
                rect: row_rect,
                action: HitAction::SelectPickerGuide(idx),
            });
            lines.push(lb.finish().line);
        }

        frame.render_widget(Paragraph::new(lines), well_rect);
    }

    // Selected guide summary caption row when present
    if let (Some(summary), true) = (selected_summary, summary_h > 0) {
        let sum_y = inner.y + well_h;
        let mut slb = LineBuilder::new();
        slb.push(" ", Style::default().bg(bg));
        slb.push(
            truncate_display(&summary, inner.width.saturating_sub(2) as usize),
            Style::default().fg(t.muted).bg(bg),
        );
        slb.push_pad_to(inner.width, ' ', Style::default().bg(bg));
        frame.render_widget(
            Paragraph::new(slb.finish().line),
            Rect::new(inner.x, sum_y, inner.width, 1),
        );
    }

    let foot_y = inner.y + inner.height - 1;
    let mut flb = LineBuilder::new();
    flb.push(
        " j/k select  Enter open  ",
        Style::default().fg(t.muted).bg(bg),
    );
    flb.push_hit(" Esc  Close ", t.accent_keycap(), HitAction::CloseModal);
    flb.push_pad_to(inner.width, ' ', Style::default().bg(bg));
    let vl = flb.finish();
    register_line_hits(&mut app.hits, inner.x, foot_y, inner.width, &vl.hits);
    frame.render_widget(
        Paragraph::new(vl.line),
        Rect::new(inner.x, foot_y, inner.width, 1),
    );
}
