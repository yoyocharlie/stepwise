use crate::model::{CopyKind, Step, StepStatus};
use crate::ui::app::{App, Focus, HitAction, HitRegion};
use crate::ui::runner::step_fault_code;
use crate::ui::text::{
    draw_heavy_rule_row, draw_keycap_lip_row, draw_keycap_top_row, draw_light_rule_row,
    draw_recessed_bot_row, draw_recessed_top_row, fill_rect, register_line_hits,
    render_block_clock, render_scope_wave, truncate_display, LineBuilder,
};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::Paragraph;
use ratatui::Frame;
use unicode_width::UnicodeWidthStr;

#[derive(Debug, Clone)]
pub struct ChannelTelemetry {
    pub label: String,
    pub filled: usize,
    pub total: usize,
    pub is_fault: bool,
    pub is_ok: bool,
    pub is_warn: bool,
    pub is_skipped: bool,
}

fn partial_bars(done: usize, total: usize) -> usize {
    if total == 0 || done == 0 {
        0
    } else if done >= total {
        3
    } else {
        (done * 3).div_ceil(total).clamp(1, 2)
    }
}

pub fn compute_channel_telemetry(app: &App, step: &Step) -> ChannelTelemetry {
    let rt = app.step_outputs.get(&step.id);
    if let Some(code) = step_fault_code(step, rt) {
        return ChannelTelemetry {
            label: format!("Fault E{code}"),
            filled: 0,
            total: 3,
            is_fault: true,
            is_ok: false,
            is_warn: false,
            is_skipped: false,
        };
    }

    if app
        .runner
        .active()
        .is_some_and(|run| run.target.step_id == step.id)
    {
        return ChannelTelemetry {
            label: "Running".to_string(),
            filled: 1,
            total: 3,
            is_fault: false,
            is_ok: false,
            is_warn: true,
            is_skipped: false,
        };
    }

    if step.status == StepStatus::Blocked {
        return ChannelTelemetry {
            label: "Blocked".to_string(),
            filled: 0,
            total: 3,
            is_fault: false,
            is_ok: false,
            is_warn: true,
            is_skipped: false,
        };
    }

    if step.status == StepStatus::Done {
        let verified = rt
            .and_then(|r| r.verify_output.as_ref())
            .is_some_and(|o| o.exit_code == 0);
        return ChannelTelemetry {
            label: if verified {
                "Verified".to_string()
            } else {
                "Done".to_string()
            },
            filled: 3,
            total: 3,
            is_fault: false,
            is_ok: true,
            is_warn: false,
            is_skipped: false,
        };
    }

    if step.status == StepStatus::Skipped {
        return ChannelTelemetry {
            label: "Skipped".to_string(),
            filled: 0,
            total: 3,
            is_fault: false,
            is_ok: false,
            is_warn: false,
            is_skipped: true,
        };
    }

    if !step.fields.is_empty() {
        let copied = step
            .fields
            .iter()
            .filter(|f| app.is_value_copied(&step.id, &f.value))
            .count();
        let total = step.fields.len();
        return ChannelTelemetry {
            label: format!("{copied}/{total} copied"),
            filled: partial_bars(copied, total),
            total: 3,
            is_fault: false,
            is_ok: copied == total,
            is_warn: false,
            is_skipped: false,
        };
    }

    if !step.inputs.is_empty() {
        let saved = step.inputs.iter().filter(|i| i.has_value()).count();
        let total = step.inputs.len();
        return ChannelTelemetry {
            label: format!("{saved}/{total} saved"),
            filled: partial_bars(saved, total),
            total: 3,
            is_fault: false,
            is_ok: saved == total,
            is_warn: false,
            is_skipped: false,
        };
    }

    if !step.items.is_empty() {
        let has_cmd = step.items.iter().any(|it| it.kind == CopyKind::Command);
        let completed = step
            .items
            .iter()
            .enumerate()
            .filter(|(bi, it)| {
                rt.is_some_and(|r| r.block_outputs.contains_key(bi))
                    || app.is_value_copied(&step.id, &it.content)
            })
            .count();
        let total = step.items.len();
        let unit = if has_cmd { "run" } else { "ops" };
        return ChannelTelemetry {
            label: format!("{completed}/{total} {unit}"),
            filled: partial_bars(completed, total),
            total: 3,
            is_fault: false,
            is_ok: completed == total,
            is_warn: false,
            is_skipped: false,
        };
    }

    if step.verify.is_some() {
        return ChannelTelemetry {
            label: "Verify".to_string(),
            filled: 0,
            total: 3,
            is_fault: false,
            is_ok: false,
            is_warn: false,
            is_skipped: false,
        };
    }

    if !step.urls.is_empty() {
        let opened = step
            .urls
            .iter()
            .filter(|u| {
                app.is_url_opened(&step.id, &u.url) || app.is_value_copied(&step.id, &u.url)
            })
            .count();
        let total = step.urls.len();
        return ChannelTelemetry {
            label: format!("{opened}/{total} open"),
            filled: partial_bars(opened, total),
            total: 3,
            is_fault: false,
            is_ok: opened == total,
            is_warn: false,
            is_skipped: false,
        };
    }

    if app.unread_agent_steps.contains(&step.id) {
        return ChannelTelemetry {
            label: "New reply".to_string(),
            filled: 1,
            total: 3,
            is_fault: false,
            is_ok: false,
            is_warn: false,
            is_skipped: false,
        };
    }

    ChannelTelemetry {
        label: "Standby".to_string(),
        filled: 0,
        total: 3,
        is_fault: false,
        is_ok: false,
        is_warn: false,
        is_skipped: false,
    }
}

fn oled_status(app: &App) -> (&'static str, Color, bool, bool) {
    let t = app.theme;
    if app.runner.is_running() {
        ("EXEC", t.accent_oled, true, false)
    } else if app.any_step_fault() {
        ("FAULT", t.led_err, false, true)
    } else if app.awaiting_agent_since.is_some() {
        ("SYNC", t.led_ok, true, false)
    } else {
        ("IDLE", t.oled_muted, false, false)
    }
}

pub fn render_channels_wide(frame: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme;
    fill_rect(frame.buffer_mut(), area, t.chassis_dark);

    if area.width < 6 || area.height < 3 {
        return;
    }

    // Crisp right bezel vertical divider column
    let border_x = area.x + area.width - 1;
    {
        let buf = frame.buffer_mut();
        let bstyle = Style::default().fg(t.bezel).bg(t.chassis_dark);
        for y in area.y..area.y.saturating_add(area.height) {
            if y < buf.area.y + buf.area.height && border_x < buf.area.x + buf.area.width {
                buf[(border_x, y)].set_symbol("┃");
                buf[(border_x, y)].set_style(bstyle);
            }
        }
    }

    app.hits.push(HitRegion {
        rect: area,
        action: HitAction::FocusChannels,
    });

    let inner_x = area.x + 1;
    let inner_w = area.width.saturating_sub(3);
    if inner_w < 8 {
        return;
    }

    // Reserve framed recessed OLED stopwatch module at bottom
    let oled_mod_h: u16 = if area.height >= 21 {
        7
    } else if area.height >= 14 {
        3
    } else {
        0
    };
    let reserved_bottom = if oled_mod_h > 0 {
        if area.height >= 28 {
            oled_mod_h + 1
        } else {
            oled_mod_h
        }
    } else {
        0
    };

    let vis = app.visible_step_indices();
    let Some(guide) = app.guide.clone() else {
        return;
    };

    // Header row (0/0 safe when steps empty)
    let focused = app.focus == Focus::Channels;
    let counter = if guide.steps.is_empty() {
        "0/0".to_string()
    } else {
        format!("{}/{}", app.selected_step + 1, guide.steps.len())
    };
    let hdr_rect = Rect::new(inner_x, area.y, inner_w, 1);
    {
        let mut lb = LineBuilder::new();
        let bg = Style::default().bg(t.chassis_dark);
        lb.push(" ", bg);
        lb.push(
            "Channels",
            Style::default()
                .fg(if focused { t.ink } else { t.muted })
                .bg(t.chassis_dark)
                .add_modifier(Modifier::BOLD),
        );
        let counter_w = UnicodeWidthStr::width(counter.as_str()) as u16;
        let target = inner_w.saturating_sub(counter_w + 1);
        lb.push_pad_to(target, ' ', bg);
        lb.push(
            counter.clone(),
            Style::default().fg(t.muted).bg(t.chassis_dark),
        );
        lb.push_pad_to(inner_w, ' ', bg);
        frame.render_widget(Paragraph::new(lb.finish().line), hdr_rect);
    }

    let header_h: u16 = if area.height >= 12 {
        draw_light_rule_row(
            frame.buffer_mut(),
            inner_x,
            area.y + 1,
            inner_w,
            t.bezel,
            t.chassis_dark,
        );
        2
    } else {
        1
    };

    let list_top = area.y + header_h;
    let list_h = area.height.saturating_sub(header_h + reserved_bottom);

    if vis.is_empty() {
        app.channels_visible_cards = 0;
        if list_h > 0 {
            let empty_rect = Rect::new(inner_x, list_top, inner_w, 1);
            let msg = if guide.steps.is_empty() {
                " No channels"
            } else {
                " No matching channels"
            };
            let mut lb = LineBuilder::new();
            lb.push(
                truncate_display(msg, inner_w as usize),
                Style::default().fg(t.muted).bg(t.chassis_dark),
            );
            frame.render_widget(Paragraph::new(lb.finish().line), empty_rect);
        }
    } else if list_h >= 3 {
        // Because row 0 (`▁`) has 7/8th empty top and row 4 (`▀`) has 4/8th empty bottom,
        // adjacent 5-row cards already enjoy 1.375 rows of crisp vertical breathing room.
        let (card_h, card_gap): (u16, u16) =
            if list_h >= 20 || (list_h >= 12 && vis.len().saturating_mul(5) <= list_h as usize) {
                let gap = if list_h >= 28 && vis.len().saturating_mul(6) <= list_h as usize + 1 {
                    1
                } else {
                    0
                };
                (5, gap)
            } else if list_h >= 8 {
                (4, 0)
            } else {
                (3, 0)
            };

        let slot_h = card_h + card_gap;
        let max_cards = ((list_h + card_gap) / slot_h).max(1) as usize;
        app.channels_visible_cards = max_cards;
        let max_scroll = vis.len().saturating_sub(max_cards) as u16;
        if app.sidebar_scroll > max_scroll {
            app.sidebar_scroll = max_scroll;
        }

        let start_idx = app.sidebar_scroll as usize;
        let shown_count = vis.len().saturating_sub(start_idx).min(max_cards);
        let hidden_above = start_idx;
        let hidden_below = vis.len().saturating_sub(start_idx + shown_count);

        if hidden_above > 0 {
            let ind = format!("▲ {hidden_above}");
            let ind_w = UnicodeWidthStr::width(ind.as_str()) as u16;
            let counter_w = UnicodeWidthStr::width(counter.as_str()) as u16 + 1;
            if inner_w > counter_w + ind_w + 11 {
                let x = inner_x + inner_w.saturating_sub(counter_w + ind_w + 1);
                frame.render_widget(
                    Paragraph::new(ratatui::text::Span::styled(
                        ind,
                        Style::default().fg(t.muted).bg(t.chassis_dark),
                    )),
                    Rect::new(x, area.y, ind_w, 1),
                );
            }
        }

        let interior_w = inner_w.saturating_sub(2);
        let mut cur_y = list_top;
        for &step_idx in vis.iter().skip(start_idx).take(shown_count) {
            if cur_y + card_h > list_top + list_h {
                break;
            }
            let step = &guide.steps[step_idx];
            let selected = step_idx == app.selected_step;
            let card_rect = Rect::new(inner_x, cur_y, inner_w, card_h);
            let hovered = !selected && app.is_hovered(card_rect);
            let tel = compute_channel_telemetry(app, step);
            let blink_on = (app.tick / 4).is_multiple_of(2);

            let card_bg = if selected {
                t.pad
            } else if hovered {
                t.pad_hover
            } else {
                t.chassis
            };

            let border_fg = if tel.is_fault {
                t.led_err
            } else if selected {
                if t.is_light {
                    t.ink
                } else {
                    t.accent
                }
            } else if hovered {
                t.ink2
            } else {
                t.pad_border
            };

            let lip_fg = if tel.is_fault {
                t.led_err
            } else if selected {
                t.accent
            } else if step.status == StepStatus::Done {
                if t.is_light {
                    t.ok_ink
                } else {
                    t.led_ok
                }
            } else {
                t.pad_shadow
            };

            let shadow_fg = if tel.is_fault {
                t.err_shadow
            } else if selected {
                t.accent_deep
            } else if step.status == StepStatus::Done {
                t.ok_shadow
            } else {
                t.pad_shadow
            };

            let left_rim_s = Style::default().fg(border_fg).bg(card_bg);
            let right_sh_s = Style::default().fg(shadow_fg).bg(t.chassis_dark);
            let card_s = Style::default().bg(card_bg);

            let (led_glyph, led_fg) = if tel.is_fault {
                ("● ", if blink_on { t.led_err } else { t.pad_border })
            } else if step.status == StepStatus::Blocked {
                ("▲ ", if t.is_light { t.warn_ink } else { t.led_warn })
            } else if step.status == StepStatus::Skipped {
                ("○ ", t.muted)
            } else if step.status == StepStatus::Done {
                ("● ", t.led_ok)
            } else if selected {
                ("● ", t.accent)
            } else {
                ("● ", t.led_off)
            };

            // Row 0: flush razor-sharp top rim `▁▁▁ `
            draw_keycap_top_row(
                frame.buffer_mut(),
                inner_x,
                cur_y,
                inner_w,
                border_fg,
                t.chassis_dark,
            );

            if card_h == 5 {
                // Row 1: ▏ CH 01                   ● ▌
                {
                    let mut lb = LineBuilder::new();
                    lb.push("▏", left_rim_s);
                    lb.push(
                        format!(" CH {:02}", step_idx + 1),
                        Style::default()
                            .fg(if selected { t.ink } else { t.ink2 })
                            .bg(card_bg)
                            .add_modifier(Modifier::BOLD),
                    );
                    lb.push_pad_to(inner_w.saturating_sub(3), ' ', card_s);
                    lb.push(led_glyph, Style::default().fg(led_fg).bg(card_bg));
                    lb.push("▌", right_sh_s);
                    frame.render_widget(
                        Paragraph::new(lb.finish().line),
                        Rect::new(inner_x, cur_y + 1, inner_w, 1),
                    );
                }

                // Row 2: ▏ Full readable step title  ▌
                {
                    let mut lb = LineBuilder::new();
                    lb.push("▏", left_rim_s);
                    lb.push(" ", card_s);
                    let title_avail = interior_w.saturating_sub(2) as usize;
                    let title_style = if selected {
                        Style::default()
                            .fg(t.ink)
                            .bg(card_bg)
                            .add_modifier(Modifier::BOLD)
                    } else if step.status.is_finished() {
                        Style::default().fg(t.muted).bg(card_bg)
                    } else {
                        Style::default().fg(t.ink2).bg(card_bg)
                    };
                    lb.push(truncate_display(&step.title, title_avail), title_style);
                    lb.push_pad_to(inner_w.saturating_sub(1), ' ', card_s);
                    lb.push("▌", right_sh_s);
                    frame.render_widget(
                        Paragraph::new(lb.finish().line),
                        Rect::new(inner_x, cur_y + 2, inner_w, 1),
                    );
                }

                // Row 3: ▏ 0/1 run               ▄▄▄ ▌
                render_channel_telemetry_row(
                    frame,
                    t,
                    Rect::new(inner_x, cur_y + 3, inner_w, 1),
                    &tel,
                    selected,
                    card_bg,
                    left_rim_s,
                    right_sh_s,
                );
            } else if card_h == 4 {
                // Compact 4-row physical button: Row 1 = ▏ 01 Title…  ● ▌, Row 2 = telemetry
                {
                    let mut lb = LineBuilder::new();
                    lb.push("▏", left_rim_s);
                    lb.push(
                        format!(" {:02} ", step_idx + 1),
                        Style::default()
                            .fg(if selected { t.ink } else { t.muted })
                            .bg(card_bg)
                            .add_modifier(Modifier::BOLD),
                    );
                    let title_avail = inner_w.saturating_sub(lb.col() + 4) as usize;
                    let title_style = if selected {
                        Style::default()
                            .fg(t.ink)
                            .bg(card_bg)
                            .add_modifier(Modifier::BOLD)
                    } else if step.status.is_finished() {
                        Style::default().fg(t.muted).bg(card_bg)
                    } else {
                        Style::default().fg(t.ink2).bg(card_bg)
                    };
                    lb.push(truncate_display(&step.title, title_avail), title_style);
                    lb.push_pad_to(inner_w.saturating_sub(3), ' ', card_s);
                    lb.push(led_glyph, Style::default().fg(led_fg).bg(card_bg));
                    lb.push("▌", right_sh_s);
                    frame.render_widget(
                        Paragraph::new(lb.finish().line),
                        Rect::new(inner_x, cur_y + 1, inner_w, 1),
                    );
                }

                render_channel_telemetry_row(
                    frame,
                    t,
                    Rect::new(inner_x, cur_y + 2, inner_w, 1),
                    &tel,
                    selected,
                    card_bg,
                    left_rim_s,
                    right_sh_s,
                );
            } else {
                // Ultra-compact 3-row physical button: Row 1 = ▏ 01 Title…  ● ▌
                let mut lb = LineBuilder::new();
                lb.push("▏", left_rim_s);
                lb.push(
                    format!(" {:02} ", step_idx + 1),
                    Style::default()
                        .fg(if selected { t.ink } else { t.muted })
                        .bg(card_bg)
                        .add_modifier(Modifier::BOLD),
                );
                let title_avail = inner_w.saturating_sub(lb.col() + 4) as usize;
                let title_style = if selected {
                    Style::default()
                        .fg(t.ink)
                        .bg(card_bg)
                        .add_modifier(Modifier::BOLD)
                } else if step.status.is_finished() {
                    Style::default().fg(t.muted).bg(card_bg)
                } else {
                    Style::default().fg(t.ink2).bg(card_bg)
                };
                lb.push(truncate_display(&step.title, title_avail), title_style);
                lb.push_pad_to(inner_w.saturating_sub(3), ' ', card_s);
                lb.push(led_glyph, Style::default().fg(led_fg).bg(card_bg));
                lb.push("▌", right_sh_s);
                frame.render_widget(
                    Paragraph::new(lb.finish().line),
                    Rect::new(inner_x, cur_y + 1, inner_w, 1),
                );
            }

            // Bottom 3D extruded keycap skirt + brutalist shadow corner `▀▀▀▘`
            draw_keycap_lip_row(
                frame.buffer_mut(),
                inner_x,
                cur_y + card_h - 1,
                inner_w,
                lip_fg,
                shadow_fg,
                t.chassis_dark,
            );

            app.hits.push(HitRegion {
                rect: card_rect,
                action: HitAction::SelectStep(step_idx),
            });

            cur_y = cur_y.saturating_add(card_h + card_gap);
        }

        if hidden_below > 0 && cur_y < list_top + list_h {
            let ind = format!(" ▼ {hidden_below} more");
            let mut lb = LineBuilder::new();
            lb.push(
                truncate_display(&ind, inner_w as usize),
                Style::default().fg(t.muted).bg(t.chassis_dark),
            );
            frame.render_widget(
                Paragraph::new(lb.finish().line),
                Rect::new(inner_x, cur_y, inner_w, 1),
            );
        }
    }

    // Pinned flush-bezel recessed OLED stopwatch + Braille oscilloscope at bottom
    if oled_mod_h > 0 {
        let mod_y = area.y + area.height.saturating_sub(oled_mod_h);
        let mod_rect = Rect::new(inner_x, mod_y, inner_w, oled_mod_h);
        render_oled_stopwatch(frame, app, mod_rect);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_channel_telemetry_row(
    frame: &mut Frame,
    t: crate::ui::theme::Theme,
    row_rect: Rect,
    tel: &ChannelTelemetry,
    selected: bool,
    card_bg: Color,
    left_rim_s: Style,
    right_sh_s: Style,
) {
    let w = row_rect.width;
    let card_s = Style::default().bg(card_bg);
    let mut lb = LineBuilder::new();
    lb.push("▏", left_rim_s);
    lb.push(" ", card_s);

    let tel_fg = if tel.is_fault {
        t.err_ink
    } else if tel.is_ok {
        t.ok_ink
    } else if tel.is_warn {
        t.warn_ink
    } else {
        t.muted
    };
    let mut tel_style = Style::default().fg(tel_fg).bg(card_bg);
    if tel.is_fault {
        tel_style = tel_style.add_modifier(Modifier::BOLD);
    }

    let meter_w = 5u16; // 3 cells + 1 space + right `▌`
    let lbl_avail = w.saturating_sub(lb.col() + meter_w + 1);
    lb.push(truncate_display(&tel.label, lbl_avail as usize), tel_style);
    lb.push_pad_to(w.saturating_sub(meter_w), ' ', card_s);

    if tel.is_skipped {
        lb.push("───", Style::default().fg(t.pad_border).bg(card_bg));
    } else {
        let filled_cells = tel.filled.min(tel.total);
        let empty_cells = tel.total.saturating_sub(filled_cells);
        let meter_fg = if tel.is_fault {
            t.led_err
        } else if tel.is_ok {
            if t.is_light {
                t.ok_ink
            } else {
                t.led_ok
            }
        } else if selected {
            t.accent
        } else {
            t.ink2
        };
        if filled_cells > 0 {
            lb.push(
                "█".repeat(filled_cells),
                Style::default().fg(meter_fg).bg(card_bg),
            );
        }
        if empty_cells > 0 {
            lb.push(
                "▄".repeat(empty_cells),
                Style::default().fg(t.pad_border).bg(card_bg),
            );
        }
    }
    lb.push(" ", card_s);
    lb.push("▌", right_sh_s);
    frame.render_widget(Paragraph::new(lb.finish().line), row_rect);
}

fn render_oled_stopwatch(frame: &mut Frame, app: &App, area: Rect) {
    let t = app.theme;
    if area.width < 6 || area.height < 3 {
        return;
    }
    let (status_lbl, status_fg, active, fault) = oled_status(app);
    let blink_on = (app.tick / 4).is_multiple_of(2);
    let bezel_s = Style::default().fg(t.bezel).bg(t.chassis_dark);
    let oled = Style::default().bg(t.oled_bg);
    let inner_w = area.width.saturating_sub(2);

    // Flush machined top bezel ▗▄▄▄▖
    draw_recessed_top_row(
        frame.buffer_mut(),
        area.x,
        area.y,
        area.width,
        t.bezel,
        t.chassis_dark,
    );

    if area.height == 3 {
        // Compact 3-row flush recessed mode
        let mid = Rect::new(area.x, area.y + 1, area.width, 1);
        let mut lb = LineBuilder::new();
        lb.push("▐", bezel_s);
        lb.push(
            format!(" {} ", app.elapsed_mm_ss()),
            Style::default()
                .fg(t.oled_ink)
                .bg(t.oled_bg)
                .add_modifier(Modifier::BOLD),
        );
        let status_w = UnicodeWidthStr::width(status_lbl) as u16 + 1;
        let used_inner = lb.col().saturating_sub(1);
        let wave_avail = inner_w.saturating_sub(used_inner + status_w + 1) as usize;
        if wave_avail >= 3 {
            let wave = render_scope_wave(app.tick, active, fault, wave_avail.min(8));
            let wave_fg = if active || fault {
                status_fg
            } else {
                t.oled_rule
            };
            lb.push(wave, Style::default().fg(wave_fg).bg(t.oled_bg));
        }
        lb.push_pad_to(area.width.saturating_sub(status_w + 1), ' ', oled);
        let st_fg = if fault && !blink_on {
            t.oled_muted
        } else {
            status_fg
        };
        lb.push(
            format!("{status_lbl} "),
            Style::default()
                .fg(st_fg)
                .bg(t.oled_bg)
                .add_modifier(Modifier::BOLD),
        );
        lb.push("▌", bezel_s);
        frame.render_widget(Paragraph::new(lb.finish().line), mid);
    } else if area.height >= 7 {
        // Row 1: ▐ Elapsed              IDLE ▌
        {
            let mut lb = LineBuilder::new();
            lb.push("▐", bezel_s);
            lb.push(" Elapsed", Style::default().fg(t.oled_muted).bg(t.oled_bg));
            let st_w = UnicodeWidthStr::width(status_lbl) as u16 + 1;
            lb.push_pad_to(area.width.saturating_sub(st_w + 1), ' ', oled);
            let st_fg = if fault && !blink_on {
                t.oled_muted
            } else {
                status_fg
            };
            lb.push(
                format!("{status_lbl} "),
                Style::default()
                    .fg(st_fg)
                    .bg(t.oled_bg)
                    .add_modifier(Modifier::BOLD),
            );
            lb.push("▌", bezel_s);
            frame.render_widget(
                Paragraph::new(lb.finish().line),
                Rect::new(area.x, area.y + 1, area.width, 1),
            );
        }

        // Rows 2..4: centered 3-row block-art clock inside ▐ ... ▌
        let clock_rows = render_block_clock(app.elapsed_secs());
        if inner_w >= 19 {
            for (i, row_str) in clock_rows.iter().enumerate() {
                let row_w = UnicodeWidthStr::width(row_str.as_str()) as u16;
                let left_pad = inner_w.saturating_sub(row_w) / 2;
                let mut lb = LineBuilder::new();
                lb.push("▐", bezel_s);
                lb.push_pad_to(1 + left_pad, ' ', oled);
                lb.push(
                    row_str.clone(),
                    Style::default().fg(t.oled_ink).bg(t.oled_bg),
                );
                lb.push_pad_to(area.width.saturating_sub(1), ' ', oled);
                lb.push("▌", bezel_s);
                frame.render_widget(
                    Paragraph::new(lb.finish().line),
                    Rect::new(area.x, area.y + 2 + i as u16, area.width, 1),
                );
            }
        } else {
            let mmss = app.elapsed_mm_ss();
            for i in 0..3u16 {
                let mut lb = LineBuilder::new();
                lb.push("▐", bezel_s);
                if i == 1 {
                    let left_pad = inner_w.saturating_sub(mmss.len() as u16) / 2;
                    lb.push_pad_to(1 + left_pad, ' ', oled);
                    lb.push(
                        mmss.clone(),
                        Style::default()
                            .fg(t.oled_ink)
                            .bg(t.oled_bg)
                            .add_modifier(Modifier::BOLD),
                    );
                }
                lb.push_pad_to(area.width.saturating_sub(1), ' ', oled);
                lb.push("▌", bezel_s);
                frame.render_widget(
                    Paragraph::new(lb.finish().line),
                    Rect::new(area.x, area.y + 2 + i, area.width, 1),
                );
            }
        }

        // Row 5: centered Braille oscilloscope wave inside ▐ ... ▌
        let wave_w = inner_w.saturating_sub(4).max(4) as usize;
        let wave = render_scope_wave(app.tick, active, fault, wave_w);
        let wave_fg = if active || fault {
            status_fg
        } else {
            t.oled_rule
        };
        let left_wave_pad = inner_w.saturating_sub(wave_w as u16) / 2;
        let mut wlb = LineBuilder::new();
        wlb.push("▐", bezel_s);
        wlb.push_pad_to(1 + left_wave_pad, ' ', oled);
        wlb.push(wave, Style::default().fg(wave_fg).bg(t.oled_bg));
        wlb.push_pad_to(area.width.saturating_sub(1), ' ', oled);
        wlb.push("▌", bezel_s);
        frame.render_widget(
            Paragraph::new(wlb.finish().line),
            Rect::new(area.x, area.y + 5, area.width, 1),
        );
    }

    // Flush machined bottom bezel ▝▀▀▀▘
    draw_recessed_bot_row(
        frame.buffer_mut(),
        area.x,
        area.y + area.height - 1,
        area.width,
        t.bezel,
        t.chassis_dark,
    );
}

pub fn render_channels_narrow(frame: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme;
    fill_rect(frame.buffer_mut(), area, t.chassis_dark);
    if area.width < 10 || area.height == 0 {
        return;
    }

    app.hits.push(HitRegion {
        rect: area,
        action: HitAction::FocusChannels,
    });
    app.channels_visible_cards = 0;

    let Some(guide) = app.guide.clone() else {
        return;
    };
    let vis = app.visible_step_indices();
    if vis.is_empty() {
        if area.height >= 3 {
            draw_heavy_rule_row(
                frame.buffer_mut(),
                area.x,
                area.y + 2,
                area.width,
                t.bezel,
                t.chassis_dark,
            );
        }
        return;
    }

    // Row 0: dynamically compute start_pos <= vis_pos so active tab is ALWAYS visible
    // Use 7-char short label budget so all 4 demo channels with 3D shadows fit cleanly at 72 cols.
    let chips: Vec<(usize, String, u16)> = vis
        .iter()
        .map(|&step_idx| {
            let step = &guide.steps[step_idx];
            let short = truncate_display(&step.title, 7);
            let txt = format!(" {:02} {short} ", step_idx + 1);
            let w = UnicodeWidthStr::width(txt.as_str()) as u16 + 3; // + "● " + "▌"
            (step_idx, txt, w)
        })
        .collect();

    let vis_pos = vis
        .iter()
        .position(|&i| i == app.selected_step)
        .unwrap_or(0);
    let usable_w = area.width.saturating_sub(4); // leading pad + potential arrows

    let mut start_pos = 0usize;
    loop {
        let mut used = 0u16;
        for (k, (_, _, w)) in chips[start_pos..=vis_pos].iter().enumerate() {
            if k > 0 {
                used = used.saturating_add(1);
            }
            used = used.saturating_add(*w);
        }
        if used <= usable_w || start_pos == vis_pos {
            break;
        }
        start_pos += 1;
    }

    let row0 = Rect::new(area.x, area.y, area.width, 1);
    let mut lb = LineBuilder::new();
    let base_bg = Style::default().bg(t.chassis_dark);
    lb.push(" ", base_bg);

    if start_pos > 0 {
        lb.push_hit(
            "‹ ",
            Style::default().fg(t.muted).bg(t.chassis_dark),
            HitAction::StepPrev,
        );
    }

    let blink_on = (app.tick / 4).is_multiple_of(2);
    let mut rendered_last = start_pos;
    for (offset, (step_idx, chip_txt, chip_w)) in chips.iter().enumerate().skip(start_pos) {
        let has_more_after = offset + 1 < chips.len();
        let right_reserve = if has_more_after { 3u16 } else { 1u16 };
        if lb.col() + *chip_w + right_reserve > area.width && offset > start_pos {
            break;
        }
        rendered_last = offset;
        let step = &guide.steps[*step_idx];
        let sel = *step_idx == app.selected_step;
        let fault = step_fault_code(step, app.step_outputs.get(&step.id)).is_some();
        let chip_bg = if sel { t.accent } else { t.pad };
        let chip_fg = if sel { t.accent_fg } else { t.ink2 };
        let sh_fg = if sel {
            t.accent_deep
        } else if fault {
            t.err_shadow
        } else {
            t.pad_shadow
        };
        let (dot_glyph, dot_fg) = if fault {
            (
                "● ",
                if blink_on {
                    if sel {
                        t.accent_fg
                    } else {
                        t.err_ink
                    }
                } else {
                    chip_bg
                },
            )
        } else if step.status == StepStatus::Blocked {
            ("▲ ", if sel { t.accent_fg } else { t.warn_ink })
        } else if step.status == StepStatus::Skipped {
            ("○ ", if sel { t.accent_fg } else { t.muted })
        } else if step.status == StepStatus::Done {
            ("● ", if sel { t.accent_fg } else { t.ok_ink })
        } else if sel {
            ("● ", t.accent_fg)
        } else {
            ("● ", t.led_off)
        };
        let mut style = Style::default().fg(chip_fg).bg(chip_bg);
        if sel {
            style = style.add_modifier(Modifier::BOLD);
        }
        lb.push_hit(chip_txt.clone(), style, HitAction::SelectStep(*step_idx));
        lb.push_hit(
            dot_glyph,
            Style::default().fg(dot_fg).bg(chip_bg),
            HitAction::SelectStep(*step_idx),
        );
        lb.push_hit(
            "▌",
            Style::default().fg(sh_fg).bg(t.chassis_dark),
            HitAction::SelectStep(*step_idx),
        );
        lb.push(" ", base_bg);
    }

    if rendered_last + 1 < chips.len() && lb.col() + 2 <= area.width {
        lb.push_hit(
            "› ",
            Style::default().fg(t.muted).bg(t.chassis_dark),
            HitAction::StepNext,
        );
    }
    lb.push_pad_to(area.width, ' ', base_bg);
    let vl = lb.finish();
    register_line_hits(&mut app.hits, row0.x, row0.y, row0.width, &vl.hits);
    frame.render_widget(Paragraph::new(vl.line), row0);

    // Row 1: active channel telemetry + 3-cell meter on left + compact recessed OLED pill on right
    if area.height >= 2 {
        let row1 = Rect::new(area.x, area.y + 1, area.width, 1);
        if let Some(step) = guide.steps.get(app.selected_step) {
            let tel = compute_channel_telemetry(app, step);
            let (status_lbl, status_fg, _, fault) = oled_status(app);
            let st_fg = if fault && !blink_on {
                t.oled_muted
            } else {
                status_fg
            };
            let mmss = app.elapsed_mm_ss();
            let pill_w = (UnicodeWidthStr::width(mmss.as_str())
                + 2
                + UnicodeWidthStr::width(status_lbl)
                + 2) as u16;

            let mut lb2 = LineBuilder::new();
            lb2.push(
                format!(
                    " Channel {:02}/{:02}  ",
                    app.selected_step + 1,
                    guide.steps.len()
                ),
                Style::default()
                    .fg(t.muted)
                    .bg(t.chassis_dark)
                    .add_modifier(Modifier::BOLD),
            );
            let tel_fg = if tel.is_fault {
                t.err_ink
            } else if tel.is_ok {
                t.ok_ink
            } else if tel.is_warn {
                t.warn_ink
            } else {
                t.ink2
            };
            let mut tel_style = Style::default().fg(tel_fg).bg(t.chassis_dark);
            if tel.is_fault {
                tel_style = tel_style.add_modifier(Modifier::BOLD);
            }
            lb2.push(tel.label.clone(), tel_style);
            lb2.push("  ", base_bg);

            if tel.is_skipped {
                lb2.push("───", Style::default().fg(t.pad_border).bg(t.chassis_dark));
            } else {
                let filled_cells = tel.filled.min(tel.total);
                let empty_cells = tel.total.saturating_sub(filled_cells);
                let meter_fg = if tel.is_fault {
                    t.err_ink
                } else if tel.is_ok {
                    t.ok_ink
                } else {
                    t.accent
                };
                if filled_cells > 0 {
                    lb2.push(
                        "█".repeat(filled_cells),
                        Style::default().fg(meter_fg).bg(t.chassis_dark),
                    );
                }
                if empty_cells > 0 {
                    lb2.push(
                        "▄".repeat(empty_cells),
                        Style::default().fg(t.pad_border).bg(t.chassis_dark),
                    );
                }
            }

            let pill_x = area.width.saturating_sub(pill_w + 1);
            if lb2.col() < pill_x {
                lb2.push_pad_to(pill_x, ' ', base_bg);
                lb2.push(
                    format!(" {mmss}  "),
                    Style::default()
                        .fg(t.oled_ink)
                        .bg(t.oled_bg)
                        .add_modifier(Modifier::BOLD),
                );
                lb2.push(
                    format!("{status_lbl} "),
                    Style::default()
                        .fg(st_fg)
                        .bg(t.oled_bg)
                        .add_modifier(Modifier::BOLD),
                );
            }
            lb2.push_pad_to(area.width, ' ', base_bg);
            frame.render_widget(Paragraph::new(lb2.finish().line), row1);
        }
    }

    // Row 2: machined bezel seam
    if area.height >= 3 {
        draw_heavy_rule_row(
            frame.buffer_mut(),
            area.x,
            area.y + 2,
            area.width,
            t.bezel,
            t.chassis_dark,
        );
    }
}
