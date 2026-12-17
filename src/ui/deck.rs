//! Hardware deck: the selected channel's key-pads, transport cards and verify unit.
//!
//! Every pad is a "tall" eighth-block frame (see `ui::hw`): a top hairline row, interior rows,
//! and a key-shadow row, with side hairlines in the cells just outside the fill.

use crate::model::{
    CommandResult, CopyItem, CopyKind, FieldItem, InputField, Step, StepStatus, UrlItem,
};
use crate::ui::app::{App, Focus, HitAction, HitRegion, HwMode, Mode};
use crate::ui::hw::{
    bg, bold, concat, fg_bg, hrun, text_w, PadFrame, BOTTOM_HAIRLINE, KEY_SHADOW, LEFT_HAIRLINE,
    RIGHT_HAIRLINE, TOP_HAIRLINE,
};
use crate::ui::runner::{fault_code, RunKind, StepRuntimeOutputs};
use crate::ui::text::{
    fill_rect, register_line_hits, render_input_with_cursor, truncate_display, wrap_text,
    LineBuilder, VirtualLine,
};
use crate::ui::theme::Theme;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::widgets::{Scrollbar, ScrollbarOrientation, ScrollbarState};
use ratatui::Frame;

pub fn render_deck(frame: &mut Frame, app: &mut App, area: Rect, is_narrow: bool) {
    let t = app.theme;
    fill_rect(frame.buffer_mut(), area, t.chassis);

    app.hits.push(HitRegion {
        rect: area,
        action: HitAction::FocusDeck,
    });

    if area.width < 16 || area.height < 3 {
        app.deck_viewport_h = area.height;
        return;
    }

    // Fixed chrome: the top plate's bezel seam on the first row and, when there is room for it,
    // the OLED bezel lip on the last row. Content scrolls between them.
    hrun(
        frame.buffer_mut(),
        area.x,
        area.y,
        area.width,
        TOP_HAIRLINE,
        fg_bg(t.bezel, t.chassis),
    );

    let inner_w = area.width - 2;
    let lip_h = area.height - 2;
    let Some(step) = app.current_step().cloned() else {
        draw_deck_lip(frame, t, area);
        let view = Rect::new(area.x + 1, area.y + 1, inner_w, lip_h);
        app.deck_viewport_h = view.height;
        if view.height > 0 {
            render_empty_cartridge(frame, t, view);
        }
        app.deck_max_scroll = 0;
        app.deck_scroll = 0;
        return;
    };

    let mut built = build_deck_lines(app, &step, inner_w, is_narrow, false);
    if built.lines.len() as u16 > lip_h {
        built = build_deck_lines(app, &step, inner_w, is_narrow, true);
    }
    // A unit that overflows by a single row reclaims the lip row instead of scrolling.
    let view_h = if built.lines.len() as u16 == lip_h + 1 {
        lip_h + 1
    } else {
        draw_deck_lip(frame, t, area);
        lip_h
    };
    let view = Rect::new(area.x + 1, area.y + 1, inner_w, view_h);
    app.deck_viewport_h = view.height;
    if view.height == 0 {
        return;
    }
    let total = built.lines.len() as u16;
    let max_scroll = total.saturating_sub(view.height);
    app.deck_max_scroll = max_scroll;
    if app.deck_scroll > max_scroll {
        app.deck_scroll = max_scroll;
    }

    let start = app.deck_scroll as usize;
    for (row, vl) in built
        .lines
        .iter()
        .skip(start)
        .take(view.height as usize)
        .enumerate()
    {
        let y = view.y + row as u16;
        frame.buffer_mut().set_line(view.x, y, &vl.line, view.width);
        register_line_hits(&mut app.hits, view.x, y, view.width, &vl.hits);
    }

    // The header key's top hairline lives on the fixed bezel row while the deck is unscrolled.
    if app.deck_scroll == 0 {
        if let Some((cx, cw, color)) = built.chip_overlay {
            hrun(
                frame.buffer_mut(),
                view.x + cx,
                area.y,
                cw,
                BOTTOM_HAIRLINE,
                fg_bg(color, t.chassis),
            );
        }
    }

    if total > view.height {
        let bar = Rect::new(area.x + area.width - 1, view.y, 1, view.height);
        let mut sb_state =
            ScrollbarState::new(max_scroll as usize).position(app.deck_scroll as usize);
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(None)
            .end_symbol(None)
            .track_symbol(Some(RIGHT_HAIRLINE))
            .thumb_symbol("▐")
            .thumb_style(fg_bg(t.muted, t.chassis))
            .track_style(fg_bg(t.pad_border, t.chassis));
        frame.render_stateful_widget(scrollbar, bar, &mut sb_state);
    }
}

/// The OLED bezel lip along the deck's last row.
fn draw_deck_lip(frame: &mut Frame, t: Theme, area: Rect) {
    hrun(
        frame.buffer_mut(),
        area.x,
        area.y + area.height - 1,
        area.width,
        KEY_SHADOW,
        fg_bg(t.bezel, t.chassis),
    );
}

fn render_empty_cartridge(frame: &mut Frame, t: Theme, area: Rect) {
    if area.height < 2 || area.width < 12 {
        return;
    }
    let buf = frame.buffer_mut();
    let w = area.width.saturating_sub(2) as usize;
    buf.set_stringn(
        area.x + 1,
        area.y + 1,
        truncate_display("NO STEPS ON THIS UNIT YET", w),
        w,
        bold(t.ink, t.chassis),
    );
    if area.height >= 3 {
        buf.set_stringn(
            area.x + 1,
            area.y + 2,
            truncate_display(
                "Ask Claude to add steps with stepwise add-step, or press m to message Claude.",
                w,
            ),
            w,
            fg_bg(t.muted, t.chassis),
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Line-building helpers
// ---------------------------------------------------------------------------------------------

/// A run of cells whose spans all carry an optional default hit action.
struct Seg {
    lb: LineBuilder,
    hit: Option<HitAction>,
}

impl Seg {
    fn new(hit: Option<HitAction>) -> Self {
        Self {
            lb: LineBuilder::new(),
            hit,
        }
    }

    fn col(&self) -> u16 {
        self.lb.col()
    }

    fn push(&mut self, s: impl Into<String>, style: Style) {
        match &self.hit {
            Some(h) => self.lb.push_hit(s, style, h.clone()),
            None => {
                self.lb.push(s, style);
            }
        }
    }

    fn push_hit(&mut self, s: impl Into<String>, style: Style, hit: HitAction) {
        self.lb.push_hit(s, style, hit);
    }

    fn pad_to(&mut self, col: u16, style: Style) {
        match &self.hit {
            Some(h) => self.lb.push_hit_pad_to(col, ' ', style, h.clone()),
            None => self.lb.push_pad_to(col, ' ', style),
        }
    }

    fn finish(self) -> VirtualLine {
        self.lb.finish()
    }
}

/// A tall pad under construction: interior rows of exactly `inner_w` cells.
struct Pad {
    frame: PadFrame,
    inner_w: u16,
    rows: Vec<VirtualLine>,
}

impl Pad {
    fn new(frame: PadFrame, total_w: u16) -> Self {
        Self {
            frame,
            inner_w: total_w.saturating_sub(2),
            rows: Vec::new(),
        }
    }

    fn fill(&self) -> Color {
        self.frame.fill
    }

    fn seg(&self) -> Seg {
        let mut s = Seg::new(self.frame.hit.clone());
        // One cell of padding inside the frame.
        s.push(" ", bg(self.frame.fill));
        s
    }

    fn add(&mut self, mut seg: Seg) {
        seg.pad_to(self.inner_w, bg(self.frame.fill));
        self.rows.push(seg.finish());
    }

    fn pad_rows_to(&mut self, n: usize) {
        while self.rows.len() < n {
            let s = self.seg();
            self.add(s);
        }
    }

    fn wrap(&self, inner: VirtualLine) -> VirtualLine {
        let mut l = LineBuilder::new();
        self.frame.open(&mut l);
        let mut r = LineBuilder::new();
        self.frame.close(&mut r);
        concat(vec![l.finish(), inner, r.finish()])
    }

    /// Tall frames spend a fill row on the top hairline; compact frames draw it in the gap
    /// row above the pad instead (used when the deck is short on rows).
    fn lines(self, compact: bool) -> Vec<VirtualLine> {
        let mut out = Vec::with_capacity(self.rows.len() + 2);
        if compact {
            let mut lb = Seg::new(self.frame.hit.clone());
            lb.push(" ", bg(self.frame.outside));
            lb.push(
                BOTTOM_HAIRLINE.repeat(self.inner_w as usize),
                fg_bg(self.frame.border, self.frame.outside),
            );
            lb.push(" ", bg(self.frame.outside));
            out.push(lb.finish());
        } else {
            out.push(self.frame.top(self.inner_w));
        }
        for r in &self.rows {
            out.push(self.wrap(r.clone()));
        }
        out.push(self.frame.bottom(self.inner_w));
        out
    }

    /// Right-aligns `s` so it ends one cell before the interior's right edge.
    fn right_col(&self, s_w: u16) -> u16 {
        self.inner_w.saturating_sub(1 + s_w)
    }

    /// A recessed OLED well spanning the interior (minus one cell of padding each side).
    fn well_row(&mut self, text: &str, fg: Color, well_bg: Color, hit: Option<HitAction>) {
        let fill = self.fill();
        let well_w = self.inner_w.saturating_sub(2);
        let mut s = self.seg();
        let text_max = well_w.saturating_sub(2) as usize;
        let shown = truncate_display(text, text_max);
        match hit {
            Some(h) => {
                s.push_hit(" ", bg(well_bg), h.clone());
                s.push_hit(shown, fg_bg(fg, well_bg), h.clone());
                let target = 1 + well_w;
                let cur = s.col();
                if cur < target {
                    s.push_hit(" ".repeat((target - cur) as usize), bg(well_bg), h);
                }
            }
            None => {
                s.push(" ", bg(well_bg));
                s.push(shown, fg_bg(fg, well_bg));
                s.pad_to(1 + well_w, bg(well_bg));
            }
        }
        s.pad_to(self.inner_w, bg(fill));
        self.rows.push(s.finish());
    }
}

fn emit_pair(out: &mut Vec<VirtualLine>, mut left: Pad, mut right: Pad, compact: bool) {
    let n = left.rows.len().max(right.rows.len());
    left.pad_rows_to(n);
    right.pad_rows_to(n);
    for (l, r) in left.lines(compact).into_iter().zip(right.lines(compact)) {
        out.push(concat(vec![l, r]));
    }
}

fn blank_row(t: Theme, w: u16) -> VirtualLine {
    let mut lb = LineBuilder::new();
    lb.push_pad_to(w, ' ', bg(t.chassis));
    lb.finish()
}

/// A text row on the chassis, indented one cell so it aligns with the pads' fill edge.
fn text_row(t: Theme, w: u16, f: impl FnOnce(&mut LineBuilder)) -> VirtualLine {
    let mut lb = LineBuilder::new();
    lb.push(" ", bg(t.chassis));
    f(&mut lb);
    lb.push_pad_to(w, ' ', bg(t.chassis));
    lb.finish()
}

/// A recessed strip (`▌` rail + prefix + wrapped text) spanning the text column.
#[allow(clippy::too_many_arguments)]
fn push_strip(
    out: &mut Vec<VirtualLine>,
    t: Theme,
    w: u16,
    strip_bg: Color,
    rail: Color,
    prefix: &str,
    text: &str,
    text_fg: Color,
    text_bold: bool,
    hit: Option<HitAction>,
) {
    let inner = w.saturating_sub(2);
    let prefix_w = text_w(prefix) + 2;
    let wrapped = wrap_text(text, inner.saturating_sub(prefix_w + 1).max(8) as usize);
    for (idx, line_txt) in wrapped.into_iter().enumerate() {
        let mut s = Seg::new(hit.clone());
        s.push(" ", bg(t.chassis));
        s.push("▌", fg_bg(rail, strip_bg));
        if idx == 0 {
            s.push(format!(" {prefix}"), bold(rail, strip_bg));
            s.push(" ", bg(strip_bg));
        } else {
            s.push(" ".repeat(prefix_w as usize), bg(strip_bg));
        }
        let style = if text_bold {
            bold(text_fg, strip_bg)
        } else {
            fg_bg(text_fg, strip_bg)
        };
        s.push(line_txt, style);
        s.pad_to(1 + inner, bg(strip_bg));
        s.pad_to(w, bg(t.chassis));
        out.push(s.finish());
    }
}

/// Header-key overlay: (column, width, colour) of the hairline drawn above the key.
type ChipOverlay = Option<(u16, u16, Color)>;

struct DeckLines {
    lines: Vec<VirtualLine>,
    chip_overlay: ChipOverlay,
}

fn record_range(ranges: &mut [(u16, u16)], idx: usize, start: u16, end: u16) {
    if let Some(slot) = ranges.get_mut(idx) {
        *slot = (start, end);
    }
}

fn kind_display(kind: CopyKind) -> &'static str {
    match kind {
        CopyKind::Command => "COMMAND",
        CopyKind::Query => "QUERY",
        CopyKind::Code => "CODE",
        CopyKind::Text => "TEXT",
        CopyKind::Env => "ENV",
    }
}

// ---------------------------------------------------------------------------------------------
// Deck assembly
// ---------------------------------------------------------------------------------------------

fn build_deck_lines(
    app: &mut App,
    step: &Step,
    w: u16,
    is_narrow: bool,
    compact: bool,
) -> DeckLines {
    let t = app.theme;
    let mut out: Vec<VirtualLine> = Vec::new();
    let deck_focused = app.focus == Focus::Deck;
    let action_count = app.current_action_items().len();
    app.action_line_ranges = vec![(0, 0); action_count];

    // 0. All-done strip
    let mut all_done = false;
    if let Some(ref guide) = app.guide {
        if guide.all_finished() {
            all_done = true;
            let send = " [S] SEND TO CLAUDE ";
            let send_w = text_w(send);
            let summary = format!(
                " ● ALL {} CHANNELS COMPLETE  ({})",
                guide.steps.len(),
                app.elapsed_label().to_uppercase()
            );
            let mut s = Seg::new(None);
            s.push(" ", bg(t.chassis));
            s.push("▌", fg_bg(t.led_ok, t.oled_bg));
            let avail = w.saturating_sub(send_w + 5) as usize;
            s.push(truncate_display(&summary, avail), bold(t.led_ok, t.oled_bg));
            s.pad_to(w.saturating_sub(1 + send_w), bg(t.oled_bg));
            s.push_hit(send, t.accent_keycap(), HitAction::RequestHandoff);
            s.pad_to(w, bg(t.chassis));
            out.push(s.finish());
        }
    }

    // 1. Header: channel badge, title, MARK DONE key
    let (chip_label, chip_fill, chip_border, chip_style) = match step.status {
        StepStatus::Done => ("● DONE", t.led_ok, t.led_ok, t.ok_keycap()),
        StepStatus::Blocked => ("▲ BLOCKED", t.led_warn, t.led_warn, t.warn_keycap()),
        StepStatus::Skipped => ("○ SKIPPED", t.pad, t.pad_border, fg_bg(t.muted, t.pad)),
        StepStatus::Pending | StepStatus::Active => {
            ("○ MARK DONE", t.pad, t.pad_border, bold(t.ink, t.pad))
        }
    };
    let chip_w = text_w(chip_label) + 2;
    let chip_x = w.saturating_sub(1 + chip_w);
    let chip_overlay: ChipOverlay = if all_done {
        // Row holding the key's top hairline.
        let mut lb = LineBuilder::new();
        lb.push_pad_to(chip_x, ' ', bg(t.chassis));
        lb.push(
            BOTTOM_HAIRLINE.repeat(chip_w as usize),
            fg_bg(chip_border, t.chassis),
        );
        lb.push_pad_to(w, ' ', bg(t.chassis));
        out.push(lb.finish());
        None
    } else {
        Some((chip_x, chip_w, chip_border))
    };

    {
        let show_steppers = app.zen_mode || is_narrow;
        let badge = if !is_narrow && w >= 44 {
            format!(" CH {:02} ", app.selected_step + 1)
        } else {
            format!(" {:02} ", app.selected_step + 1)
        };
        let badge_w = text_w(&badge);
        let stepper_w: u16 = if show_steppers { 4 } else { 0 };
        let title_x = 1 + badge_w + stepper_w + 2;
        let title_budget = chip_x.saturating_sub(title_x + 2).max(8) as usize;
        let wrapped = wrap_text(&step.title, title_budget);
        for (idx, line_txt) in wrapped.iter().enumerate() {
            let mut s = Seg::new(None);
            s.push(" ", bg(t.chassis));
            if idx == 0 {
                s.push(badge.clone(), t.inv_badge());
                if show_steppers {
                    s.push(" ", bg(t.chassis));
                    s.push_hit("‹", bold(t.ink2, t.pad), HitAction::StepPrev);
                    s.push(" ", bg(t.chassis));
                    s.push_hit("›", bold(t.ink2, t.pad), HitAction::StepNext);
                }
            }
            s.pad_to(title_x, bg(t.chassis));
            s.push(line_txt.clone(), bold(t.ink, t.chassis));
            if idx == 0 {
                s.pad_to(chip_x, bg(t.chassis));
                s.push_hit(
                    LEFT_HAIRLINE,
                    fg_bg(chip_border, chip_fill),
                    HitAction::ToggleDone,
                );
                s.push_hit(chip_label, chip_style, HitAction::ToggleDone);
                s.push_hit(
                    RIGHT_HAIRLINE,
                    fg_bg(chip_border, chip_fill),
                    HitAction::ToggleDone,
                );
            }
            s.pad_to(w, bg(t.chassis));
            out.push(s.finish());
        }

        // Rule under the header; the key's bottom hairline sits in it.
        let mut s = Seg::new(None);
        s.push(" ", bg(t.chassis));
        if wrapped.len() == 1 {
            s.push(
                TOP_HAIRLINE.repeat(chip_x.saturating_sub(1) as usize),
                fg_bg(t.bezel, t.chassis),
            );
            s.push_hit(
                TOP_HAIRLINE.repeat(chip_w as usize),
                fg_bg(chip_border, t.chassis),
                HitAction::ToggleDone,
            );
        } else {
            s.push(
                TOP_HAIRLINE.repeat(w.saturating_sub(2) as usize),
                fg_bg(t.bezel, t.chassis),
            );
        }
        s.pad_to(w, bg(t.chassis));
        out.push(s.finish());
    }

    // 2. Action prose
    if let Some(ref action) = step.action {
        for line_txt in wrap_text(action, w.saturating_sub(2) as usize) {
            out.push(text_row(t, w, |lb| {
                lb.push(line_txt, fg_bg(t.ink2, t.chassis));
            }));
        }
    }

    // 3. Path breadcrumb
    if !step.path.is_empty() {
        let joined = step.path.join(" › ");
        let hit = HitAction::CopyText {
            label: "Path".to_string(),
            text: joined.clone(),
        };
        out.push(blank_row(t, w));
        let mut s = Seg::new(None);
        s.push(" ", bg(t.chassis));
        s.push("PATH // ", bold(t.muted, t.chassis));
        let avail = w.saturating_sub(s.col() + 3) as usize;
        s.push_hit(
            format!(" {} ", truncate_display(&joined, avail)),
            fg_bg(t.ink, t.chassis_dark),
            hit,
        );
        s.pad_to(w, bg(t.chassis));
        out.push(s.finish());
    }

    // 4. Caution strip
    if let Some(ref caution) = step.caution {
        out.push(blank_row(t, w));
        push_strip(
            &mut out,
            t,
            w,
            t.oled_bg,
            t.accent,
            "▲ CAUTION //",
            caution,
            t.accent_oled,
            true,
            None,
        );
    }

    // 5. Agent note above the pads in DECK mode (the OLED shows it in the other modes)
    if app.hw_mode == HwMode::Deck {
        if let Some(ref note) = step.agent_note {
            out.push(blank_row(t, w));
            push_strip(
                &mut out,
                t,
                w,
                t.oled_bg,
                t.accent,
                "CLAUDE //",
                note,
                t.oled_ink,
                false,
                None,
            );
        }
    }

    let can_two_col = !is_narrow && w >= 66;
    let left_w = if can_two_col { w / 2 } else { w };
    let right_w = w - left_w;
    let half_text_max = left_w.saturating_sub(6);
    let mut action_idx = 0usize;

    // 6. URL + field key-pads (2-column grid)
    if !step.urls.is_empty() || !step.fields.is_empty() {
        enum Spec<'a> {
            Url(usize, &'a UrlItem),
            Field(usize, &'a FieldItem),
        }
        let mut specs: Vec<(Spec<'_>, bool)> = Vec::new();
        for u in &step.urls {
            let full = !can_two_col || u.url.contains('\n') || text_w(&u.url) > half_text_max;
            specs.push((Spec::Url(action_idx, u), full));
            action_idx += 1;
        }
        for f in &step.fields {
            let full = !can_two_col || f.value.contains('\n') || text_w(&f.value) > half_text_max;
            specs.push((Spec::Field(action_idx, f), full));
            action_idx += 1;
        }
        let build = |spec: &Spec<'_>, pw: u16, app: &App| -> (usize, Pad) {
            match spec {
                Spec::Url(ai, item) => (
                    *ai,
                    url_pad(
                        app,
                        &step.id,
                        ai + 1,
                        item,
                        pw,
                        deck_focused && app.selected_action == *ai,
                    ),
                ),
                Spec::Field(ai, item) => (
                    *ai,
                    field_pad(
                        app,
                        &step.id,
                        ai + 1,
                        item,
                        pw,
                        deck_focused && app.selected_action == *ai,
                    ),
                ),
            }
        };

        let mut i = 0;
        while i < specs.len() {
            if !compact {
                out.push(blank_row(t, w));
            }
            let start = out.len() as u16;
            if !specs[i].1 && i + 1 < specs.len() && !specs[i + 1].1 {
                let (lai, left) = build(&specs[i].0, left_w, app);
                let (rai, right) = build(&specs[i + 1].0, right_w, app);
                emit_pair(&mut out, left, right, compact);
                let end = out.len() as u16;
                record_range(&mut app.action_line_ranges, lai, start, end);
                record_range(&mut app.action_line_ranges, rai, start, end);
                i += 2;
            } else {
                let (ai, pad) = build(&specs[i].0, w, app);
                out.extend(pad.lines(compact));
                let end = out.len() as u16;
                record_range(&mut app.action_line_ranges, ai, start, end);
                i += 1;
            }
        }
    }

    // 7. Transport cards (`step.items`)
    let runtime = app.step_outputs.get(&step.id).cloned();
    for (bi, item) in step.items.iter().enumerate() {
        if !compact {
            out.push(blank_row(t, w));
        }
        let ai = action_idx;
        action_idx += 1;
        let start = out.len() as u16;
        let pad = transport_card(
            app,
            step,
            bi,
            ai + 1,
            item,
            runtime.as_ref(),
            w,
            deck_focused && app.selected_action == ai,
        );
        out.extend(pad.lines(compact));
        let end = out.len() as u16;
        record_range(&mut app.action_line_ranges, ai, start, end);
    }

    // 8. Verify unit
    if let Some(ref verify_cmd) = step.verify {
        if !compact {
            out.push(blank_row(t, w));
        }
        let ai = action_idx;
        action_idx += 1;
        let start = out.len() as u16;
        let pad = verify_card(
            app,
            step,
            ai + 1,
            verify_cmd,
            runtime.as_ref(),
            w,
            deck_focused && app.selected_action == ai,
        );
        out.extend(pad.lines(compact));
        let end = out.len() as u16;
        record_range(&mut app.action_line_ranges, ai, start, end);
    }

    // 9. Input key-pads + STAGE key
    if !step.inputs.is_empty() {
        let mut i = 0;
        while i < step.inputs.len() {
            if !compact {
                out.push(blank_row(t, w));
            }
            let lai = action_idx;
            action_idx += 1;
            let start = out.len() as u16;
            if can_two_col && i + 1 < step.inputs.len() {
                let rai = action_idx;
                action_idx += 1;
                let left = input_pad(
                    app,
                    i,
                    lai + 1,
                    &step.inputs[i],
                    left_w,
                    deck_focused && app.selected_action == lai,
                );
                let right = input_pad(
                    app,
                    i + 1,
                    rai + 1,
                    &step.inputs[i + 1],
                    right_w,
                    deck_focused && app.selected_action == rai,
                );
                emit_pair(&mut out, left, right, compact);
                let end = out.len() as u16;
                record_range(&mut app.action_line_ranges, lai, start, end);
                record_range(&mut app.action_line_ranges, rai, start, end);
                i += 2;
            } else {
                let pad = input_pad(
                    app,
                    i,
                    lai + 1,
                    &step.inputs[i],
                    w,
                    deck_focused && app.selected_action == lai,
                );
                out.extend(pad.lines(compact));
                let end = out.len() as u16;
                record_range(&mut app.action_line_ranges, lai, start, end);
                i += 1;
            }
        }
        push_stage_key(&mut out, app, step, w);
    }

    // 10. Fallback output card when the last output matches no verify/item
    if let Some(ref last_out) = step.last_output {
        let matched_verify = step.verify.as_deref() == Some(last_out.command.as_str());
        let matched_item = step.items.iter().any(|it| it.content == last_out.command);
        if !matched_verify && !matched_item {
            if !compact {
                out.push(blank_row(t, w));
            }
            out.extend(fallback_output_card(app, last_out, w).lines(compact));
        }
    }

    // 11. Expectation and note strips
    if let Some(ref expect) = step.expect {
        out.push(blank_row(t, w));
        push_strip(
            &mut out,
            t,
            w,
            t.oled_bg,
            t.led_ok,
            "◆ EXPECT //",
            expect,
            t.oled_ink,
            false,
            None,
        );
    }
    if let Some(ref note) = step.note {
        let blocked = step.status == StepStatus::Blocked;
        let (rail, prefix, hit) = if blocked {
            (t.led_warn, "▲ BLOCKED //", HitAction::OpenBlockerNote)
        } else {
            (t.accent, "NOTE //", HitAction::OpenNote)
        };
        out.push(blank_row(t, w));
        push_strip(
            &mut out,
            t,
            w,
            t.chassis_dark,
            rail,
            prefix,
            note,
            t.ink,
            false,
            Some(hit),
        );
    }

    DeckLines {
        lines: out,
        chip_overlay,
    }
}

/// The STAGE key under the input pads: a one-row key framed by hairlines in the rows around it.
fn push_stage_key(out: &mut Vec<VirtualLine>, app: &App, step: &Step, w: u16) {
    let t = app.theme;
    let ready = step.inputs.iter().all(|inp| inp.has_value());
    let target = step
        .target
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("VALUES");
    let label = format!(" [S] STAGE {target} TO OLED ▸ ");
    let max_label = w.saturating_sub(4) as usize;
    let label = truncate_display(&label, max_label);
    let key_w = text_w(&label) + 2;
    let (fill, border, shadow, style) = if ready {
        (t.accent, t.accent, t.accent_deep, t.accent_keycap())
    } else {
        (t.pad, t.pad_border, t.pad_shadow, bold(t.muted, t.pad))
    };
    let hit = HitAction::RequestHandoff;

    let mut top = Seg::new(None);
    top.push(" ", bg(t.chassis));
    top.push_hit(
        BOTTOM_HAIRLINE.repeat(key_w as usize),
        fg_bg(border, t.chassis),
        hit.clone(),
    );
    top.pad_to(w, bg(t.chassis));
    out.push(top.finish());

    let mut mid = Seg::new(None);
    mid.push(" ", bg(t.chassis));
    mid.push_hit(LEFT_HAIRLINE, fg_bg(border, fill), hit.clone());
    mid.push_hit(label, style, hit.clone());
    mid.push_hit(RIGHT_HAIRLINE, fg_bg(border, fill), hit.clone());
    mid.pad_to(w, bg(t.chassis));
    out.push(mid.finish());

    let mut bot = Seg::new(None);
    bot.push(" ", bg(t.chassis));
    bot.push_hit(
        TOP_HAIRLINE.repeat(key_w as usize),
        fg_bg(shadow, t.chassis),
        hit,
    );
    bot.pad_to(w, bg(t.chassis));
    out.push(bot.finish());
}

// ---------------------------------------------------------------------------------------------
// Pads
// ---------------------------------------------------------------------------------------------

fn badge_style(t: &Theme, focused: bool) -> Style {
    if focused {
        t.accent_keycap()
    } else {
        t.inv_badge()
    }
}

fn url_pad(app: &App, step_id: &str, num: usize, item: &UrlItem, w: u16, focused: bool) -> Pad {
    let t = app.theme;
    let opened = app.is_url_opened(step_id, &item.url) || app.is_value_copied(step_id, &item.url);
    let flashed = app.is_recently_copied(&item.url);
    let fill = if focused { t.pad_hover } else { t.pad };
    let border = if focused || flashed {
        t.accent
    } else {
        t.pad_border
    };
    let shadow = if focused {
        t.accent
    } else if opened {
        t.led_ok
    } else {
        t.pad_shadow
    };
    let label = item.display_label().to_string();
    let hit = HitAction::OpenUrl {
        label: label.clone(),
        url: item.url.clone(),
    };
    let mut pad = Pad::new(
        PadFrame {
            fill,
            border,
            shadow,
            outside: t.chassis,
            hit: Some(hit),
        },
        w,
    );

    let mut s = pad.seg();
    s.push(format!(" {num} "), badge_style(&t, focused));
    let (status, status_fg) = if flashed {
        ("● COPIED", t.led_ok)
    } else {
        ("↗ LAUNCH", t.accent)
    };
    s.pad_to(pad.right_col(text_w(status)), bg(fill));
    s.push(status, bold(status_fg, fill));
    pad.add(s);

    let mut s = pad.seg();
    s.push(
        truncate_display(
            &label.to_uppercase(),
            pad.inner_w.saturating_sub(2) as usize,
        ),
        bold(t.ink, fill),
    );
    pad.add(s);

    let url = item.url.replace('\n', " ");
    pad.well_row(&url, t.oled_ink, t.oled_bg, None);
    pad
}

fn field_pad(app: &App, step_id: &str, num: usize, item: &FieldItem, w: u16, focused: bool) -> Pad {
    let t = app.theme;
    let flashed = app.is_recently_copied(&item.value);
    let copied = app.is_value_copied(step_id, &item.value);
    let fill = if focused { t.pad_hover } else { t.pad };
    let border = if focused || flashed {
        t.accent
    } else {
        t.pad_border
    };
    let shadow = if focused {
        t.accent
    } else if copied {
        t.led_ok
    } else {
        t.pad_shadow
    };
    let hit = HitAction::CopyText {
        label: item.label.clone(),
        text: item.value.clone(),
    };
    let mut pad = Pad::new(
        PadFrame {
            fill,
            border,
            shadow,
            outside: t.chassis,
            hit: Some(hit),
        },
        w,
    );

    let mut s = pad.seg();
    s.push(format!(" {num} "), badge_style(&t, focused));
    let (status, status_fg) = if flashed {
        ("● COPIED", t.led_ok)
    } else if copied {
        ("● READY", t.led_ok)
    } else {
        ("○ COPY", t.muted)
    };
    s.pad_to(pad.right_col(text_w(status)), bg(fill));
    s.push(status, bold(status_fg, fill));
    pad.add(s);

    let mut s = pad.seg();
    s.push(
        truncate_display(
            &item.label.to_uppercase(),
            pad.inner_w.saturating_sub(2) as usize,
        ),
        bold(t.ink, fill),
    );
    pad.add(s);

    let value = item.value.replace('\n', " ");
    pad.well_row(&value, t.led_ok, t.oled_bg, None);
    pad
}

fn input_pad(
    app: &App,
    input_idx: usize,
    num: usize,
    input: &InputField,
    w: u16,
    focused: bool,
) -> Pad {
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
    let fill = if focused && !editing {
        t.pad_hover
    } else {
        t.pad
    };
    let border = if editing || focused {
        t.accent
    } else {
        t.pad_border
    };
    let shadow = if editing {
        t.accent
    } else if filled {
        t.led_ok
    } else if focused {
        t.accent
    } else {
        t.pad_shadow
    };
    let hit = HitAction::EditInput(input_idx);
    let mut pad = Pad::new(
        PadFrame {
            fill,
            border,
            shadow,
            outside: t.chassis,
            hit: Some(hit.clone()),
        },
        w,
    );

    // Row 1: [n] LABEL ................ ● STORED
    let (status, status_fg) = if editing {
        ("● REC", t.accent)
    } else if filled {
        ("● STORED", t.led_ok)
    } else {
        ("○ EMPTY", t.muted)
    };
    let status_col = pad.right_col(text_w(status));
    let mut s = pad.seg();
    let head = format!("[{num}] {}", input.display_label().to_uppercase());
    let head_max = status_col.saturating_sub(2) as usize;
    s.push(truncate_display(&head, head_max), bold(t.ink, fill));
    s.pad_to(status_col, bg(fill));
    s.push(status, bold(status_fg, fill));
    pad.add(s);

    // Row 2: recessed input well
    let well_w = pad.inner_w.saturating_sub(2);
    let text_max = well_w.saturating_sub(2) as usize;
    let mut s = pad.seg();
    s.push(" ", bg(t.oled_bg));
    if let Some((buf, cursor, reveal)) = editing_state {
        let masked = input.secret && !reveal;
        let (before, after) =
            render_input_with_cursor(buf, cursor, masked, text_max.saturating_sub(1).max(4));
        s.push(before, fg_bg(t.oled_ink, t.oled_bg));
        let blink_on = (app.tick / 4).is_multiple_of(2);
        let caret_fg = if blink_on {
            t.accent_oled
        } else {
            crate::ui::hw::mix(t.accent_oled, t.oled_bg, 0.15)
        };
        s.push("█", fg_bg(caret_fg, t.oled_bg));
        s.push(after, fg_bg(t.oled_ink, t.oled_bg));
    } else if let Some(val) = input.value.as_deref().filter(|v| !v.is_empty()) {
        let shown = if input.secret {
            "•".repeat(val.chars().count().clamp(8, 20))
        } else {
            val.replace('\n', " ")
        };
        s.push(
            truncate_display(&shown, text_max),
            fg_bg(t.oled_ink, t.oled_bg),
        );
    } else {
        let placeholder = input
            .placeholder
            .as_deref()
            .unwrap_or("PRESS [I] TO ENTER VALUE");
        s.push(
            truncate_display(placeholder, text_max),
            fg_bg(t.oled_muted, t.oled_bg),
        );
    }
    s.pad_to(1 + well_w, bg(t.oled_bg));
    pad.add(s);

    // Row 3 (editing a secret): reveal / store hint
    if let Some((_, _, reveal)) = editing_state {
        if input.secret {
            let hint = if reveal {
                "CTRL+R MASK  //  ENTER STORE"
            } else {
                "CTRL+R REVEAL  //  ENTER STORE"
            };
            let mut s = pad.seg();
            s.push(
                truncate_display(hint, pad.inner_w.saturating_sub(2) as usize),
                fg_bg(t.muted, fill),
            );
            pad.add(s);
        }
    }
    pad
}

fn output_lines(res: &CommandResult) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for text in [res.stdout.as_str(), res.stderr.as_str()] {
        if text.trim().is_empty() {
            continue;
        }
        for l in text.trim_end().lines() {
            lines.push(l.to_string());
        }
    }
    if lines.is_empty() {
        lines.push(format!("EXIT {}  ({}ms)", res.exit_code, res.duration_ms));
    }
    lines
}

fn output_text(res: &CommandResult) -> String {
    output_lines(res).join("\n")
}

/// Output panel rows (`▍` rail on the OLED panel colour) inside a card.
fn push_output_panel(pad: &mut Pad, t: &Theme, res: &CommandResult, panel_bg: Color, max: usize) {
    let failed = res.exit_code != 0;
    let fg = if failed { t.led_err } else { t.led_ok };
    let hit = HitAction::CopyText {
        label: "Output".to_string(),
        text: output_text(res),
    };
    let well_w = pad.inner_w.saturating_sub(2);
    let text_max = well_w.saturating_sub(3).max(4) as usize;
    let mut wrapped: Vec<String> = Vec::new();
    for l in output_lines(res) {
        wrapped.extend(wrap_text(&l, text_max));
    }
    let extra = wrapped.len().saturating_sub(max);
    for line in wrapped.into_iter().take(max) {
        let mut s = pad.seg();
        s.push_hit("▍", fg_bg(fg, panel_bg), hit.clone());
        s.push_hit(" ", bg(panel_bg), hit.clone());
        s.push_hit(line, fg_bg(fg, panel_bg), hit.clone());
        let cur = s.col();
        let target = 1 + well_w;
        if cur < target {
            s.push_hit(
                " ".repeat((target - cur) as usize),
                bg(panel_bg),
                hit.clone(),
            );
        }
        pad.add(s);
    }
    if extra > 0 {
        let mut s = pad.seg();
        s.push_hit("▍", fg_bg(fg, panel_bg), hit.clone());
        s.push_hit(
            format!(" … +{extra} MORE LINE{}", if extra == 1 { "" } else { "S" }),
            fg_bg(t.oled_muted, panel_bg),
            hit.clone(),
        );
        let cur = s.col();
        let target = 1 + well_w;
        if cur < target {
            s.push_hit(" ".repeat((target - cur) as usize), bg(panel_bg), hit);
        }
        pad.add(s);
    }
}

#[allow(clippy::too_many_arguments)]
fn transport_card(
    app: &App,
    step: &Step,
    block_idx: usize,
    num: usize,
    item: &CopyItem,
    runtime: Option<&StepRuntimeOutputs>,
    w: u16,
    focused: bool,
) -> Pad {
    let t = app.theme;
    let is_cmd = item.kind == CopyKind::Command;
    let label = item
        .label
        .clone()
        .unwrap_or_else(|| kind_display(item.kind).to_string());
    let is_running = app.runner.active().is_some_and(|run| {
        run.target.step_id == step.id
            && matches!(run.target.kind, RunKind::Block { block_idx: bi, .. } if bi == block_idx)
    });
    let out_res = runtime.and_then(|r| r.block_outputs.get(&block_idx));
    let copied_flash = app.is_recently_copied(&item.content);
    let fill = if focused { t.pad_hover } else { t.pad };
    let border = if focused { t.accent } else { t.pad_border };
    let shadow = if focused { t.accent } else { t.pad_shadow };
    let mut pad = Pad::new(
        PadFrame {
            fill,
            border,
            shadow,
            outside: t.chassis,
            hit: None,
        },
        w,
    );
    let copy_hit = HitAction::CopyText {
        label: label.clone(),
        text: item.content.clone(),
    };

    // Row 1: [n] LABEL ................ ▶ RUN  COPY
    let run_btn = if is_running {
        " ◌ EXEC "
    } else {
        " ▶ RUN "
    };
    let copy_btn = if copied_flash {
        " ● COPIED "
    } else {
        " COPY "
    };
    let btns_w = text_w(copy_btn) + if is_cmd { text_w(run_btn) + 1 } else { 0 };
    let btn_col = pad.right_col(btns_w);
    let mut s = pad.seg();
    let head = format!("[{num}] {}", label.to_uppercase());
    s.push(
        truncate_display(&head, btn_col.saturating_sub(2) as usize),
        bold(t.ink, fill),
    );
    s.pad_to(btn_col, bg(fill));
    if is_cmd {
        let (style, action) = if is_running {
            (t.accent_keycap(), HitAction::CancelRun)
        } else {
            (
                t.inv_badge(),
                HitAction::RunBlock {
                    block_idx,
                    label: label.clone(),
                    command: item.content.clone(),
                },
            )
        };
        s.push_hit(run_btn, style, action);
        s.push(" ", bg(fill));
    }
    let copy_style = if copied_flash {
        bold(t.led_ok, t.chassis_dark)
    } else {
        fg_bg(t.ink2, t.chassis_dark)
    };
    s.push_hit(copy_btn, copy_style, copy_hit.clone());
    pad.add(s);

    // Recessed code well (clicking copies, never executes)
    let well_w = pad.inner_w.saturating_sub(2);
    let wrapped = wrap_text(&item.content, well_w.saturating_sub(2).max(6) as usize);
    let max_lines = 6usize;
    let extra = wrapped.len().saturating_sub(max_lines);
    for line in wrapped.into_iter().take(max_lines) {
        pad.well_row(&line, t.oled_ink, t.oled_bg, Some(copy_hit.clone()));
    }
    if extra > 0 {
        pad.well_row(
            &format!("… +{extra} MORE LINE{}", if extra == 1 { "" } else { "S" }),
            t.oled_muted,
            t.oled_bg,
            Some(copy_hit),
        );
    }

    if let Some(res) = out_res {
        push_output_panel(&mut pad, &t, res, t.oled_panel, 8);
    }
    pad
}

fn verify_card(
    app: &App,
    step: &Step,
    num: usize,
    verify_cmd: &str,
    runtime: Option<&StepRuntimeOutputs>,
    w: u16,
    focused: bool,
) -> Pad {
    let t = app.theme;
    let is_running = app.runner.active().is_some_and(|run| {
        run.target.step_id == step.id && matches!(run.target.kind, RunKind::Verify)
    });
    let out_res = runtime.and_then(|r| r.verify_output.as_ref());
    let failed = out_res.is_some_and(|r| r.exit_code != 0) && !step.status.is_finished();
    let passed = out_res.is_some_and(|r| r.exit_code == 0);
    let blink_on = (app.tick / 4).is_multiple_of(2);

    let fill = if focused { t.pad_hover } else { t.pad };
    let (border, shadow) = if failed {
        (t.led_err, t.led_err)
    } else if passed {
        (t.led_ok, t.led_ok)
    } else if focused {
        (t.accent, t.accent)
    } else {
        (t.pad_border, t.pad_shadow)
    };
    let mut pad = Pad::new(
        PadFrame {
            fill,
            border,
            shadow,
            outside: t.chassis,
            hit: None,
        },
        w,
    );

    // Row 1: [n] VERIFY UNIT  ● FAULT E01 ......... [F] AUTO-PATCH  ◆ VERIFY [V]
    let fix_btn = " [F] AUTO-PATCH ";
    let ver_btn = if is_running {
        " ◌ CHECK "
    } else {
        " ◆ VERIFY [V] "
    };
    let btns_w = text_w(ver_btn) + if failed { text_w(fix_btn) + 1 } else { 0 };
    let btn_col = pad.right_col(btns_w);
    let mut s = pad.seg();
    let head_fg = if failed { t.led_err } else { t.ink };
    let head = format!("[{num}] VERIFY UNIT");
    s.push(head, bold(head_fg, fill));
    let state: Option<(String, Color)> = if is_running {
        Some(("◌ CHECKING".to_string(), t.accent))
    } else if failed {
        let code = out_res.map(|r| r.exit_code).unwrap_or(1);
        let fg = if blink_on {
            t.led_err
        } else {
            crate::ui::hw::mix(t.led_err, fill, 0.25)
        };
        Some((format!("● FAULT {}", fault_code(code)), fg))
    } else if passed {
        Some(("● PASS".to_string(), t.led_ok))
    } else {
        None
    };
    if let Some((txt, fg)) = state {
        if s.col() + 2 + text_w(&txt) + 1 < btn_col {
            s.push("  ", bg(fill));
            s.push(txt, bold(fg, fill));
        }
    }
    s.pad_to(btn_col, bg(fill));
    if failed {
        s.push_hit(fix_btn, t.accent_keycap(), HitAction::DiagnoseFault);
        s.push(" ", bg(fill));
    }
    let (ver_style, ver_hit) = if is_running {
        (t.accent_keycap(), HitAction::CancelRun)
    } else {
        (t.inv_badge(), HitAction::RunVerify)
    };
    s.push_hit(ver_btn, ver_style, ver_hit);
    pad.add(s);

    // Readout well
    if let Some(res) = out_res {
        let fg = if res.exit_code != 0 {
            t.led_err
        } else {
            t.led_ok
        };
        let hit = HitAction::CopyText {
            label: "Output".to_string(),
            text: output_text(res),
        };
        let well_w = pad.inner_w.saturating_sub(2);
        let mut wrapped: Vec<String> = Vec::new();
        for l in output_lines(res) {
            wrapped.extend(wrap_text(&l, well_w.saturating_sub(2).max(4) as usize));
        }
        let max = 8usize;
        let extra = wrapped.len().saturating_sub(max);
        for line in wrapped.into_iter().take(max) {
            pad.well_row(&line, fg, t.oled_bg, Some(hit.clone()));
        }
        if extra > 0 {
            pad.well_row(
                &format!("… +{extra} MORE LINE{}", if extra == 1 { "" } else { "S" }),
                t.oled_muted,
                t.oled_bg,
                Some(hit),
            );
        }
    } else {
        let hit = HitAction::CopyText {
            label: "Verify command".to_string(),
            text: verify_cmd.to_string(),
        };
        let well_w = pad.inner_w.saturating_sub(2);
        let wrapped = wrap_text(verify_cmd, well_w.saturating_sub(2).max(6) as usize);
        let max = 4usize;
        let extra = wrapped.len().saturating_sub(max);
        for line in wrapped.into_iter().take(max) {
            pad.well_row(&line, t.oled_muted, t.oled_bg, Some(hit.clone()));
        }
        if extra > 0 {
            pad.well_row(
                &format!("… +{extra} MORE LINE{}", if extra == 1 { "" } else { "S" }),
                t.oled_muted,
                t.oled_bg,
                Some(hit),
            );
        }
    }
    pad
}

fn fallback_output_card(app: &App, res: &CommandResult, w: u16) -> Pad {
    let t = app.theme;
    let failed = res.exit_code != 0;
    let edge = if failed { t.led_err } else { t.led_ok };
    let mut pad = Pad::new(
        PadFrame {
            fill: t.pad,
            border: edge,
            shadow: edge,
            outside: t.chassis,
            hit: None,
        },
        w,
    );
    let mut s = pad.seg();
    s.push(
        "OUTPUT  ",
        bold(if failed { t.led_err } else { t.ink }, t.pad),
    );
    let avail = pad.inner_w.saturating_sub(s.col() + 2) as usize;
    s.push(truncate_display(&res.command, avail), fg_bg(t.muted, t.pad));
    pad.add(s);
    push_output_panel(&mut pad, &t, res, t.oled_bg, 6);
    pad
}
