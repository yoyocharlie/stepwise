//! Patchbay channel strip: one tactile card per step plus the recessed OLED stopwatch.

use crate::model::{CopyKind, Step, StepStatus};
use crate::ui::app::{App, Focus, HitAction, HitRegion, Mode};
use crate::ui::hw::{
    bg, bold, fg_bg, hrun, mix, put, put_str, text_w, BOTTOM_HAIRLINE, KEY_SHADOW, LEFT_HAIRLINE,
    RIGHT_HAIRLINE, TOP_HAIRLINE,
};
use crate::ui::runner::step_fault_code;
use crate::ui::text::{fill_rect, render_block_clock, render_scope_wave, truncate_display};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::Frame;

/// Meter glyphs: a lit bar and an unlit stub. Half-width blocks keep neighbouring bars visibly
/// separated, like the letter-spaced `█▄▄` meter of the reference faceplate.
const BAR_LIT: &str = "▌";
const BAR_UNLIT: &str = "▖";
const MAX_BARS: usize = 6;

#[derive(Debug, Clone)]
pub struct ChannelTelemetry {
    pub label: String,
    pub filled: usize,
    pub total: usize,
    pub is_fault: bool,
    pub is_warn: bool,
    pub is_skipped: bool,
}

impl ChannelTelemetry {
    fn new(label: impl Into<String>, filled: usize, total: usize) -> Self {
        Self {
            label: label.into(),
            filled,
            total,
            is_fault: false,
            is_warn: false,
            is_skipped: false,
        }
    }

    /// (lit, unlit) bar counts, scaled down when a step has many pads.
    pub fn bars(&self) -> (usize, usize) {
        let total = self.total.max(1);
        if total <= MAX_BARS {
            let lit = self.filled.min(total);
            return (lit, total - lit);
        }
        let lit = if self.filled == 0 {
            0
        } else if self.filled >= total {
            MAX_BARS
        } else {
            (self.filled * MAX_BARS)
                .div_ceil(total)
                .clamp(1, MAX_BARS - 1)
        };
        (lit, MAX_BARS - lit)
    }
}

pub fn compute_channel_telemetry(app: &App, step: &Step) -> ChannelTelemetry {
    let rt = app.step_outputs.get(&step.id);
    if let Some(code) = step_fault_code(step, rt) {
        return ChannelTelemetry {
            is_fault: true,
            ..ChannelTelemetry::new(format!("FAULT {code}"), 0, 3)
        };
    }

    if app
        .runner
        .active()
        .is_some_and(|run| run.target.step_id == step.id)
    {
        return ChannelTelemetry {
            is_warn: true,
            ..ChannelTelemetry::new("EXEC", 1, 3)
        };
    }

    if step.status == StepStatus::Blocked {
        return ChannelTelemetry {
            is_warn: true,
            ..ChannelTelemetry::new("BLOCKED", 0, 3)
        };
    }

    if step.status == StepStatus::Skipped {
        return ChannelTelemetry {
            is_skipped: true,
            ..ChannelTelemetry::new("SKIPPED", 0, 3)
        };
    }

    let done = step.status == StepStatus::Done;

    if !step.fields.is_empty() {
        let copied = step
            .fields
            .iter()
            .filter(|f| app.is_value_copied(&step.id, &f.value))
            .count();
        let total = step.fields.len();
        return ChannelTelemetry {
            ..ChannelTelemetry::new(format!("{copied}/{total} CPY"), copied, total)
        };
    }

    if !step.inputs.is_empty() {
        let saved = step.inputs.iter().filter(|i| i.has_value()).count();
        let total = step.inputs.len();
        return ChannelTelemetry {
            ..ChannelTelemetry::new(format!("{saved}/{total} KEY"), saved, total)
        };
    }

    let verified = rt
        .and_then(|r| r.verify_output.as_ref())
        .is_some_and(|o| o.exit_code == 0);
    if verified {
        return ChannelTelemetry {
            ..ChannelTelemetry::new("PASS 0", 3, 3)
        };
    }

    if done {
        return ChannelTelemetry {
            ..ChannelTelemetry::new("PASS", 3, 3)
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
        if completed > 0 {
            let total = step.items.len();
            let unit = if has_cmd { "RUN" } else { "OPS" };
            return ChannelTelemetry {
                ..ChannelTelemetry::new(format!("{completed}/{total} {unit}"), completed, total)
            };
        }
    }

    if !step.urls.is_empty() {
        let opened = step
            .urls
            .iter()
            .filter(|u| {
                app.is_url_opened(&step.id, &u.url) || app.is_value_copied(&step.id, &u.url)
            })
            .count();
        if opened > 0 {
            let total = step.urls.len();
            return ChannelTelemetry {
                ..ChannelTelemetry::new(format!("{opened}/{total} OPN"), opened, total)
            };
        }
    }

    if app.unread_agent_steps.contains(&step.id) {
        return ChannelTelemetry::new("NEW REPLY", 1, 3);
    }

    ChannelTelemetry::new("STANDBY", 0, 3)
}

/// Stopwatch status lamp: EXEC while a command runs, AI TX while waiting on Claude, else IDLE.
fn oled_status(app: &App) -> (&'static str, Color, bool) {
    let t = app.theme;
    if app.runner.is_running() {
        ("EXEC", t.accent_oled, true)
    } else if app.awaiting_agent_since.is_some() {
        ("AI TX", t.led_ok, true)
    } else {
        ("IDLE", t.oled_muted, false)
    }
}

/// Horizontal geometry of the cards inside the strip.
#[derive(Clone, Copy)]
struct StripGeom {
    side_l: u16,
    fill_x: u16,
    fill_w: u16,
    side_r: u16,
}

impl StripGeom {
    fn new(area: Rect) -> Self {
        // col 0 padding | col 1 left hairline | fill | right hairline | padding | bezel
        let side_l = area.x + 1;
        let fill_x = area.x + 2;
        let side_r = area.x + area.width.saturating_sub(3);
        Self {
            side_l,
            fill_x,
            fill_w: side_r.saturating_sub(fill_x),
            side_r,
        }
    }

    fn hit_rect(&self, y: u16, h: u16) -> Rect {
        Rect::new(self.side_l, y, self.side_r - self.side_l + 1, h)
    }

    /// Paints `rows` fill rows with the side hairlines just outside the fill.
    fn fill_rows(
        &self,
        buf: &mut Buffer,
        y: u16,
        rows: u16,
        fill: Color,
        border: Color,
        outside: Color,
    ) {
        for r in 0..rows {
            hrun(buf, self.fill_x, y + r, self.fill_w, " ", bg(fill));
            put(
                buf,
                self.side_l,
                y + r,
                RIGHT_HAIRLINE,
                fg_bg(border, outside),
            );
            put(
                buf,
                self.side_r,
                y + r,
                LEFT_HAIRLINE,
                fg_bg(border, outside),
            );
        }
    }
}

/// Card frame style: `Tall` spends a padding row on each edge (top hairline, bottom key
/// shadow); `Compact` draws its top hairline in the gap row above and keeps only the shadow row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CardStyle {
    Tall,
    Compact,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum WatchStyle {
    Full,
    Medium,
    Small,
    Hidden,
}

struct StripPlan {
    card: CardStyle,
    card_gap: u16,
    watch: WatchStyle,
}

impl StripPlan {
    /// Rows a card occupies (including its frame rows, excluding the gap).
    fn card_rows(&self) -> u16 {
        match self.card {
            CardStyle::Tall => 5,
            CardStyle::Compact => 4,
        }
    }

    /// Rows the stopwatch block needs at the bottom of the strip (including its frame rows,
    /// the bottom padding row and the separating row above it).
    fn watch_rows(&self) -> u16 {
        match self.watch {
            WatchStyle::Full => 7 + 1 + 1,
            WatchStyle::Medium => 1 + 5 + 1,
            WatchStyle::Small => 1 + 1 + 1,
            WatchStyle::Hidden => 0,
        }
    }

    /// Rows needed to show `n` cards from the list top.
    fn list_rows(&self, n: u16) -> u16 {
        if n == 0 {
            return 0;
        }
        match self.card {
            CardStyle::Tall => n * 5 + (n - 1) * self.card_gap,
            // The first card's top hairline row plus 5 rows per card (shadow row + next top).
            CardStyle::Compact => 1 + n * 5 - 1,
        }
    }
}

fn plan_strip(list_h: u16, n: u16, fill_w: u16) -> StripPlan {
    let can_clock = fill_w >= 19;
    let candidates = [
        (CardStyle::Tall, 1, WatchStyle::Full),
        (CardStyle::Tall, 1, WatchStyle::Medium),
        (CardStyle::Compact, 0, WatchStyle::Medium),
        (CardStyle::Compact, 0, WatchStyle::Small),
    ];
    for (card, card_gap, watch) in candidates {
        if !can_clock && matches!(watch, WatchStyle::Full | WatchStyle::Medium) {
            continue;
        }
        let plan = StripPlan {
            card,
            card_gap,
            watch,
        };
        if plan.list_rows(n) + plan.watch_rows() <= list_h {
            return plan;
        }
    }
    // Scrolling fallback: compact cards, keep a small stopwatch when there is room for it.
    let watch = if list_h >= 5 + 3 {
        WatchStyle::Small
    } else {
        WatchStyle::Hidden
    };
    StripPlan {
        card: CardStyle::Compact,
        card_gap: 0,
        watch,
    }
}

pub fn render_channels_wide(frame: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme;
    let buf = frame.buffer_mut();
    fill_rect(buf, area, t.chassis_dark);
    if area.width < 12 || area.height < 3 {
        return;
    }

    // Top-plate bezel seam along the first row, and the strip's right bezel edge.
    let right_x = area.x + area.width - 1;
    hrun(
        buf,
        area.x,
        area.y,
        area.width - 1,
        TOP_HAIRLINE,
        fg_bg(t.bezel, t.chassis_dark),
    );
    for y in area.y..area.y + area.height {
        put(
            buf,
            right_x,
            y,
            RIGHT_HAIRLINE,
            fg_bg(t.bezel, t.chassis_dark),
        );
    }

    app.hits.push(HitRegion {
        rect: area,
        action: HitAction::FocusChannels,
    });

    let g = StripGeom::new(area);
    let Some(guide) = app.guide.clone() else {
        return;
    };
    let vis = app.visible_step_indices();

    // Row 1: engraved strip label + scroll indicators.
    let label_y = area.y + 1;
    let focused = app.focus == Focus::Channels;
    let label_fg = if focused { t.ink2 } else { t.muted };
    let label = match &app.mode {
        Mode::Search { .. } => format!("PATCHBAY // {} MATCH", vis.len()),
        _ => "PATCHBAY CHANNELS".to_string(),
    };
    let label_style = fg_bg(label_fg, t.chassis_dark);

    let list_top = area.y + 2;
    let list_h = area.height.saturating_sub(2);

    if vis.is_empty() {
        put_str(
            buf,
            g.fill_x,
            label_y,
            &truncate_display(&label, g.fill_w as usize),
            label_style,
            g.side_r + 1,
        );
        app.channels_visible_cards = 0;
        if list_h > 1 {
            let msg = if guide.steps.is_empty() {
                "NO CHANNELS"
            } else {
                "NO MATCHING CHANNELS"
            };
            put_str(
                buf,
                g.fill_x,
                list_top + 1,
                msg,
                fg_bg(t.muted, t.chassis_dark),
                g.side_r + 1,
            );
        }
        draw_watch_for(buf, app, &g, area, WatchStyle::Small, list_h);
        return;
    }

    let n = vis.len() as u16;
    let plan = plan_strip(list_h, n, g.fill_w);
    let avail = list_h.saturating_sub(plan.watch_rows());

    // How many cards fit (scrolling when not all of them do).
    let mut fit = n;
    while fit > 1 && plan.list_rows(fit) > avail {
        fit -= 1;
    }
    if plan.list_rows(fit) > avail {
        fit = 0;
    }
    app.channels_visible_cards = (fit as usize).max(1);
    let max_scroll = n.saturating_sub(fit.max(1));
    if app.sidebar_scroll > max_scroll {
        app.sidebar_scroll = max_scroll;
    }
    let start = app.sidebar_scroll as usize;
    let shown: Vec<usize> = vis.iter().skip(start).take(fit as usize).copied().collect();
    let hidden_above = start;
    let hidden_below = vis.len().saturating_sub(start + shown.len());

    let mut ind = String::new();
    if hidden_above > 0 {
        ind.push_str(&format!("▲{hidden_above}"));
    }
    if hidden_below > 0 {
        if !ind.is_empty() {
            ind.push(' ');
        }
        ind.push_str(&format!("▼{hidden_below}"));
    }
    // The engraved label yields to the scroll indicator: full name, then "PATCHBAY", then cut.
    let ind_w = text_w(&ind);
    let label_room = if ind.is_empty() {
        g.fill_w
    } else {
        g.fill_w.saturating_sub(ind_w + 2)
    };
    let label = if text_w(&label) > label_room && !matches!(app.mode, Mode::Search { .. }) {
        "PATCHBAY".to_string()
    } else {
        label
    };
    put_str(
        buf,
        g.fill_x,
        label_y,
        &truncate_display(&label, label_room as usize),
        label_style,
        g.side_r + 1,
    );
    if !ind.is_empty() {
        let x = (g.fill_x + g.fill_w).saturating_sub(ind_w + 1);
        put_str(
            buf,
            x,
            label_y,
            &ind,
            bold(t.ink2, t.chassis_dark),
            g.side_r + 1,
        );
    }

    let mut y = list_top;
    if plan.card == CardStyle::Compact {
        // Leave the top hairline row of the first card.
        y += 1;
    }
    let blink_on = (app.tick / 4).is_multiple_of(2);
    for step_idx in shown {
        let step = &guide.steps[step_idx];
        let selected = step_idx == app.selected_step;
        let rows = plan.card_rows();
        let hit = g.hit_rect(y, rows);
        let hovered = !selected && app.is_hovered(hit);
        let tel = compute_channel_telemetry(app, step);
        let buf = frame.buffer_mut();
        draw_card(
            buf,
            app,
            &g,
            y,
            plan.card,
            CardData {
                step_idx,
                step,
                selected,
                hovered,
                tel: &tel,
                blink_on,
            },
        );
        app.hits.push(HitRegion {
            rect: hit,
            action: HitAction::SelectStep(step_idx),
        });
        y += rows + plan.card_gap;
        if plan.card == CardStyle::Compact {
            // The next card's top hairline shares this card's trailing row.
            y += 1;
        }
    }

    let buf = frame.buffer_mut();
    draw_watch_for(buf, app, &g, area, plan.watch, list_h);
}

struct CardData<'a> {
    step_idx: usize,
    step: &'a Step,
    selected: bool,
    hovered: bool,
    tel: &'a ChannelTelemetry,
    blink_on: bool,
}

fn draw_card(buf: &mut Buffer, app: &App, g: &StripGeom, y: u16, style: CardStyle, d: CardData) {
    let t = app.theme;
    let outside = t.chassis_dark;
    let fill = if d.selected {
        t.pad
    } else if d.hovered {
        t.pad_hover
    } else {
        t.chassis
    };
    let border = if d.selected {
        t.ink
    } else if d.hovered {
        t.ink2
    } else {
        t.pad_border
    };
    let shadow = if d.selected { t.accent } else { t.pad_shadow };

    let content_y = match style {
        CardStyle::Tall => {
            g.fill_rows(buf, y, 5, fill, border, outside);
            hrun(
                buf,
                g.fill_x,
                y,
                g.fill_w,
                TOP_HAIRLINE,
                fg_bg(border, fill),
            );
            hrun(
                buf,
                g.fill_x,
                y + 4,
                g.fill_w,
                KEY_SHADOW,
                fg_bg(shadow, fill),
            );
            y + 1
        }
        CardStyle::Compact => {
            if y > buf.area.y {
                hrun(
                    buf,
                    g.fill_x,
                    y - 1,
                    g.fill_w,
                    BOTTOM_HAIRLINE,
                    fg_bg(border, outside),
                );
            }
            g.fill_rows(buf, y, 4, fill, border, outside);
            hrun(
                buf,
                g.fill_x,
                y + 3,
                g.fill_w,
                KEY_SHADOW,
                fg_bg(shadow, fill),
            );
            y
        }
    };

    let text_x = g.fill_x + 1;
    let end_x = g.fill_x + g.fill_w.saturating_sub(1);
    let step = d.step;
    let tel = d.tel;

    // Row 1: channel number + status LED.
    let ch_fg = if d.selected { t.ink } else { t.ink2 };
    put_str(
        buf,
        text_x,
        content_y,
        &format!("CH {:02}", d.step_idx + 1),
        bold(ch_fg, fill),
        end_x,
    );
    let (led, led_fg) = if tel.is_fault {
        let fg = if d.blink_on {
            t.led_err
        } else {
            mix(t.led_err, fill, 0.25)
        };
        ("●", fg)
    } else if step.status == StepStatus::Blocked {
        ("▲", t.led_warn)
    } else if step.status == StepStatus::Skipped {
        ("○", t.muted)
    } else if step.status == StepStatus::Done {
        ("●", t.led_ok)
    } else if d.selected {
        ("●", t.accent)
    } else {
        ("●", t.led_off)
    };
    put(
        buf,
        end_x.saturating_sub(1),
        content_y,
        led,
        fg_bg(led_fg, fill),
    );

    // Row 2: short patchbay label.
    let label = step.channel_label();
    let label_style = if d.selected {
        bold(t.ink, fill)
    } else {
        fg_bg(t.ink2, fill)
    };
    put_str(
        buf,
        text_x,
        content_y + 1,
        &truncate_display(&label, g.fill_w.saturating_sub(2) as usize),
        label_style,
        end_x,
    );

    // Row 3: meter readout + bar meter.
    let (lit, unlit) = tel.bars();
    let bars_w = (lit + unlit) as u16;
    let bars_x = end_x.saturating_sub(bars_w);
    let meter_style = if tel.is_fault {
        bold(t.led_err, fill)
    } else if tel.is_warn && step.status != StepStatus::Blocked {
        bold(t.accent, fill)
    } else {
        fg_bg(t.muted, fill)
    };
    let meter_avail = bars_x.saturating_sub(text_x + 1);
    put_str(
        buf,
        text_x,
        content_y + 2,
        &truncate_display(&tel.label, meter_avail as usize),
        meter_style,
        bars_x,
    );
    let bar_fg = if step.status == StepStatus::Done {
        t.led_ok
    } else if d.selected {
        t.accent
    } else {
        t.muted
    };
    if tel.is_skipped {
        hrun(
            buf,
            bars_x,
            content_y + 2,
            bars_w,
            "─",
            fg_bg(t.pad_border, fill),
        );
    } else {
        hrun(
            buf,
            bars_x,
            content_y + 2,
            lit as u16,
            BAR_LIT,
            fg_bg(bar_fg, fill),
        );
        hrun(
            buf,
            bars_x + lit as u16,
            content_y + 2,
            unlit as u16,
            BAR_UNLIT,
            fg_bg(bar_fg, fill),
        );
    }
}

fn draw_watch_for(
    buf: &mut Buffer,
    app: &App,
    g: &StripGeom,
    area: Rect,
    style: WatchStyle,
    list_h: u16,
) {
    let bottom = area.y + area.height; // exclusive
    match style {
        WatchStyle::Full => {
            if list_h >= 9 {
                draw_stopwatch(buf, app, g, bottom - 8, style);
            }
        }
        WatchStyle::Medium => {
            if list_h >= 7 {
                draw_stopwatch(buf, app, g, bottom - 6, style);
            }
        }
        WatchStyle::Small => {
            if list_h >= 3 {
                draw_stopwatch(buf, app, g, bottom - 2, style);
            }
        }
        WatchStyle::Hidden => {}
    }
}

/// Recessed OLED stopwatch. `y` is the first fill row.
fn draw_stopwatch(buf: &mut Buffer, app: &App, g: &StripGeom, y: u16, style: WatchStyle) {
    let t = app.theme;
    let outside = t.chassis_dark;
    let fill = t.oled_bg;
    let (status, status_fg, active) = oled_status(app);
    let text_x = g.fill_x + 1;
    let end_x = g.fill_x + g.fill_w.saturating_sub(1);
    let scope_w = (g.fill_w.saturating_sub(4)).min(16) as usize;
    let scope = render_scope_wave(app.tick, active, false, scope_w);
    let scope_fg = if active { status_fg } else { t.oled_rule };

    let header = |buf: &mut Buffer, row: u16| {
        put_str(
            buf,
            text_x,
            row,
            "ELAPSED",
            fg_bg(t.oled_muted, fill),
            end_x,
        );
        let sw = text_w(status);
        put_str(
            buf,
            end_x.saturating_sub(sw),
            row,
            status,
            fg_bg(status_fg, fill),
            end_x,
        );
    };
    let clock = |buf: &mut Buffer, row: u16| {
        let rows = render_block_clock(app.elapsed_secs());
        for (i, r) in rows.iter().enumerate() {
            let w = text_w(r);
            let x = g.fill_x + g.fill_w.saturating_sub(w) / 2;
            put_str(
                buf,
                x,
                row + i as u16,
                r,
                fg_bg(t.oled_ink, fill),
                g.fill_x + g.fill_w,
            );
        }
    };
    let scope_row = |buf: &mut Buffer, row: u16| {
        let x = g.fill_x + g.fill_w.saturating_sub(scope_w as u16) / 2;
        put_str(
            buf,
            x,
            row,
            &scope,
            fg_bg(scope_fg, fill),
            g.fill_x + g.fill_w,
        );
    };

    match style {
        WatchStyle::Full => {
            g.fill_rows(buf, y, 7, fill, t.bezel, outside);
            hrun(
                buf,
                g.fill_x,
                y,
                g.fill_w,
                TOP_HAIRLINE,
                fg_bg(t.bezel, fill),
            );
            header(buf, y + 1);
            clock(buf, y + 2);
            scope_row(buf, y + 5);
            hrun(
                buf,
                g.fill_x,
                y + 6,
                g.fill_w,
                BOTTOM_HAIRLINE,
                fg_bg(t.bezel, fill),
            );
        }
        WatchStyle::Medium => {
            hrun(
                buf,
                g.fill_x,
                y - 1,
                g.fill_w,
                BOTTOM_HAIRLINE,
                fg_bg(t.bezel, outside),
            );
            g.fill_rows(buf, y, 5, fill, t.bezel, outside);
            header(buf, y);
            clock(buf, y + 1);
            scope_row(buf, y + 4);
            hrun(
                buf,
                g.fill_x,
                y + 5,
                g.fill_w,
                TOP_HAIRLINE,
                fg_bg(t.bezel, outside),
            );
        }
        WatchStyle::Small => {
            hrun(
                buf,
                g.fill_x,
                y - 1,
                g.fill_w,
                BOTTOM_HAIRLINE,
                fg_bg(t.bezel, outside),
            );
            g.fill_rows(buf, y, 1, fill, t.bezel, outside);
            let mmss = app.elapsed_mm_ss();
            let after = put_str(buf, text_x, y, &mmss, bold(t.oled_ink, fill), end_x);
            let sw = text_w(status);
            let status_x = end_x.saturating_sub(sw);
            put_str(buf, status_x, y, status, fg_bg(status_fg, fill), end_x);
            let wave_w = status_x.saturating_sub(after + 2).min(10);
            if wave_w >= 3 {
                let wave = render_scope_wave(app.tick, active, false, wave_w as usize);
                put_str(buf, after + 1, y, &wave, fg_bg(scope_fg, fill), status_x);
            }
            hrun(
                buf,
                g.fill_x,
                y + 1,
                g.fill_w,
                TOP_HAIRLINE,
                fg_bg(t.bezel, outside),
            );
        }
        WatchStyle::Hidden => {}
    }
}

/// Narrow terminals: a horizontal rack of channel keys above the deck.
pub fn render_channels_narrow(frame: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme;
    let base = t.chassis_dark;
    {
        let buf = frame.buffer_mut();
        fill_rect(buf, area, base);
        if area.width < 10 || area.height == 0 {
            return;
        }
        hrun(
            buf,
            area.x,
            area.y,
            area.width,
            TOP_HAIRLINE,
            fg_bg(t.bezel, base),
        );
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
    if vis.is_empty() || area.height < 2 {
        return;
    }

    // Row 1: channel keys; the selected key is lit in accent.
    let chips: Vec<(usize, String)> = vis
        .iter()
        .map(|&step_idx| {
            let step = &guide.steps[step_idx];
            let short = truncate_display(&step.channel_label(), 9);
            (step_idx, format!(" {:02} {short} ● ", step_idx + 1))
        })
        .collect();

    let vis_pos = vis
        .iter()
        .position(|&i| i == app.selected_step)
        .unwrap_or(0);
    let usable_w = area.width.saturating_sub(4);
    let mut start_pos = 0usize;
    loop {
        let used: u16 = chips[start_pos..=vis_pos]
            .iter()
            .map(|(_, s)| text_w(s) + 1)
            .sum();
        if used <= usable_w || start_pos == vis_pos {
            break;
        }
        start_pos += 1;
    }

    let row_y = area.y + 1;
    let blink_on = (app.tick / 4).is_multiple_of(2);
    let mut x = area.x + 1;
    let max_x = area.x + area.width;
    let mut hits = Vec::new();
    {
        let buf = frame.buffer_mut();
        if start_pos > 0 {
            put_str(buf, x, row_y, "‹", fg_bg(t.muted, base), max_x);
            hits.push((Rect::new(x, row_y, 1, 1), HitAction::StepPrev));
            x += 2;
        }
        let mut last = start_pos;
        for (offset, (step_idx, txt)) in chips.iter().enumerate().skip(start_pos) {
            let w = text_w(txt);
            let reserve = if offset + 1 < chips.len() { 3 } else { 1 };
            if x + w + reserve > max_x && offset > start_pos {
                break;
            }
            last = offset;
            let step = &guide.steps[*step_idx];
            let sel = *step_idx == app.selected_step;
            let fault = step_fault_code(step, app.step_outputs.get(&step.id)).is_some();
            let (fill, fg) = if sel {
                (t.accent, t.accent_fg)
            } else {
                (t.pad, t.ink2)
            };
            let label_style = if sel { bold(fg, fill) } else { fg_bg(fg, fill) };
            let end = put_str(buf, x, row_y, txt, label_style, max_x);
            // Recolour the LED (second to last cell).
            let led_x = end.saturating_sub(2);
            let led_fg = if fault {
                if blink_on {
                    if sel {
                        t.accent_fg
                    } else {
                        t.led_err
                    }
                } else {
                    fill
                }
            } else if step.status == StepStatus::Done {
                if sel {
                    t.accent_fg
                } else {
                    t.led_ok
                }
            } else if sel {
                t.accent_fg
            } else {
                t.led_off
            };
            put(buf, led_x, row_y, "●", fg_bg(led_fg, fill));
            hits.push((
                Rect::new(x, row_y, end.saturating_sub(x), 1),
                HitAction::SelectStep(*step_idx),
            ));
            x = end + 1;
        }
        if last + 1 < chips.len() && x + 1 < max_x {
            put_str(buf, x, row_y, "›", fg_bg(t.muted, base), max_x);
            hits.push((Rect::new(x, row_y, 1, 1), HitAction::StepNext));
        }
    }
    for (rect, action) in hits {
        app.hits.push(HitRegion { rect, action });
    }

    // Row 2: selected channel telemetry + compact OLED stopwatch pill.
    if area.height >= 3 {
        if let Some(step) = guide.steps.get(app.selected_step) {
            let tel = compute_channel_telemetry(app, step);
            let (status, status_fg, _) = oled_status(app);
            let y = area.y + 2;
            let buf = frame.buffer_mut();
            let mut x = put_str(
                buf,
                area.x + 1,
                y,
                &format!("CH {:02}/{:02}  ", app.selected_step + 1, guide.steps.len()),
                bold(t.muted, base),
                max_x,
            );
            let meter_style = if tel.is_fault {
                bold(t.led_err, base)
            } else {
                fg_bg(t.ink2, base)
            };
            x = put_str(buf, x, y, &tel.label, meter_style, max_x);
            x += 1;
            let (lit, unlit) = tel.bars();
            let bar_fg = if step.status == StepStatus::Done {
                t.led_ok
            } else {
                t.accent
            };
            hrun(buf, x, y, lit as u16, BAR_LIT, fg_bg(bar_fg, base));
            hrun(
                buf,
                x + lit as u16,
                y,
                unlit as u16,
                BAR_UNLIT,
                fg_bg(bar_fg, base),
            );
            let pill = format!(" {}  {status} ", app.elapsed_mm_ss());
            let pill_w = text_w(&pill);
            let pill_x = max_x.saturating_sub(pill_w + 1);
            if pill_x > x + (lit + unlit) as u16 + 1 {
                let mmss = format!(" {}  ", app.elapsed_mm_ss());
                let after = put_str(buf, pill_x, y, &mmss, bold(t.oled_ink, t.oled_bg), max_x);
                put_str(
                    buf,
                    after,
                    y,
                    &format!("{status} "),
                    bold(status_fg, t.oled_bg),
                    max_x,
                );
            }
        }
    }
}
