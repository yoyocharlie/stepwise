use crate::ui::app::{HitAction, HitRegion};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

#[derive(Debug, Clone)]
pub struct RowHit {
    pub x_offset: u16,
    pub width: u16,
    pub action: HitAction,
}

#[derive(Debug, Clone)]
pub struct VirtualLine {
    pub line: Line<'static>,
    pub hits: Vec<RowHit>,
}

pub struct LineBuilder {
    spans: Vec<Span<'static>>,
    hits: Vec<RowHit>,
    col: u16,
}

impl LineBuilder {
    pub fn new() -> Self {
        Self {
            spans: Vec::new(),
            hits: Vec::new(),
            col: 0,
        }
    }

    pub fn col(&self) -> u16 {
        self.col
    }

    pub fn push(&mut self, text: impl Into<String>, style: Style) -> (u16, u16) {
        let s = text.into();
        let w = UnicodeWidthStr::width(s.as_str()) as u16;
        let start = self.col;
        self.col = self.col.saturating_add(w);
        self.spans.push(Span::styled(s, style));
        (start, w)
    }

    pub fn push_hit(&mut self, text: impl Into<String>, style: Style, action: HitAction) {
        let (x_offset, width) = self.push(text, style);
        if width > 0 {
            self.hits.push(RowHit {
                x_offset,
                width,
                action,
            });
        }
    }

    pub fn push_pad_to(&mut self, target_col: u16, fill: char, style: Style) {
        if self.col < target_col {
            let count = (target_col - self.col) as usize;
            let s: String = std::iter::repeat_n(fill, count).collect();
            self.push(s, style);
        }
    }

    pub fn push_hit_pad_to(
        &mut self,
        target_col: u16,
        fill: char,
        style: Style,
        action: HitAction,
    ) {
        if self.col < target_col {
            let count = (target_col - self.col) as usize;
            let s: String = std::iter::repeat_n(fill, count).collect();
            self.push_hit(s, style, action);
        }
    }

    pub fn finish(self) -> VirtualLine {
        VirtualLine {
            line: Line::from(self.spans),
            hits: self.hits,
        }
    }
}

pub fn register_line_hits(
    out: &mut Vec<HitRegion>,
    base_x: u16,
    y: u16,
    max_w: u16,
    hits: &[RowHit],
) {
    for h in hits {
        if h.x_offset >= max_w {
            continue;
        }
        let avail = max_w - h.x_offset;
        let w = h.width.min(avail);
        if w > 0 {
            out.push(HitRegion {
                rect: Rect::new(base_x.saturating_add(h.x_offset), y, w, 1),
                action: h.action.clone(),
            });
        }
    }
}

pub fn merge_virtual_lines(
    left: VirtualLine,
    left_w: u16,
    gap: u16,
    gap_bg: Color,
    right: VirtualLine,
) -> VirtualLine {
    let mut spans = Vec::with_capacity(left.line.spans.len() + right.line.spans.len() + 1);
    let mut hits = Vec::with_capacity(left.hits.len() + right.hits.len());

    let mut cur_w = 0u16;
    for sp in left.line.spans {
        cur_w = cur_w.saturating_add(UnicodeWidthStr::width(sp.content.as_ref()) as u16);
        spans.push(sp);
    }
    if cur_w < left_w {
        let pad = (left_w - cur_w) as usize;
        spans.push(Span::styled(" ".repeat(pad), Style::default().bg(gap_bg)));
    }
    hits.extend(left.hits);

    if gap > 0 {
        spans.push(Span::styled(
            " ".repeat(gap as usize),
            Style::default().bg(gap_bg),
        ));
    }

    let right_offset = left_w.saturating_add(gap);
    spans.extend(right.line.spans);
    for mut h in right.hits {
        h.x_offset = h.x_offset.saturating_add(right_offset);
        hits.push(h);
    }

    VirtualLine {
        line: Line::from(spans),
        hits,
    }
}

pub fn wrap_text(text: &str, max_width: usize) -> Vec<String> {
    if max_width == 0 {
        return vec![String::new()];
    }
    if text.is_empty() {
        return vec![String::new()];
    }

    let mut lines = Vec::new();
    for raw_para in text.split('\n') {
        if raw_para.is_empty() {
            lines.push(String::new());
            continue;
        }

        let mut current = String::new();
        let mut cur_w = 0usize;

        for word in raw_para.split_whitespace() {
            let word_w = UnicodeWidthStr::width(word);
            if cur_w == 0 {
                if word_w <= max_width {
                    current.push_str(word);
                    cur_w = word_w;
                } else {
                    for chunk in split_long_word(word, max_width) {
                        let cw = UnicodeWidthStr::width(chunk.as_str());
                        if !current.is_empty() {
                            lines.push(std::mem::take(&mut current));
                        }
                        current = chunk;
                        cur_w = cw;
                    }
                }
            } else if cur_w + 1 + word_w <= max_width {
                current.push(' ');
                current.push_str(word);
                cur_w += 1 + word_w;
            } else {
                lines.push(std::mem::take(&mut current));
                if word_w <= max_width {
                    current.push_str(word);
                    cur_w = word_w;
                } else {
                    cur_w = 0;
                    for chunk in split_long_word(word, max_width) {
                        let cw = UnicodeWidthStr::width(chunk.as_str());
                        if !current.is_empty() {
                            lines.push(std::mem::take(&mut current));
                        }
                        current = chunk;
                        cur_w = cw;
                    }
                }
            }
        }

        if !current.is_empty() {
            lines.push(current);
        }
    }

    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn split_long_word(word: &str, max_width: usize) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut cur_w = 0usize;
    for ch in word.chars() {
        let cw = ch.width().unwrap_or(0).max(1);
        if cur_w > 0 && cur_w + cw > max_width {
            parts.push(std::mem::take(&mut cur));
            cur_w = 0;
        }
        cur.push(ch);
        cur_w += cw;
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    parts
}

pub fn truncate_display(s: &str, max_width: usize) -> String {
    if max_width == 0 {
        return String::new();
    }
    if UnicodeWidthStr::width(s) <= max_width {
        return s.to_string();
    }
    if max_width == 1 {
        return "…".to_string();
    }
    let mut out = String::new();
    let mut w = 0usize;
    for ch in s.chars() {
        let cw = ch.width().unwrap_or(0);
        if w + cw + 1 > max_width {
            out.push('…');
            return out;
        }
        out.push(ch);
        w += cw;
    }
    out
}

pub fn pad_or_truncate(s: &str, target_width: usize) -> String {
    let mut out = truncate_display(s, target_width);
    let w = UnicodeWidthStr::width(out.as_str());
    if w < target_width {
        out.extend(std::iter::repeat_n(' ', target_width - w));
    }
    out
}

pub fn truncate_mid(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        return s.to_string();
    }
    if max_chars < 6 {
        return truncate_display(s, max_chars);
    }
    let head = max_chars / 2;
    let tail = max_chars - head - 1;
    let prefix: String = s.chars().take(head).collect();
    let suffix: String = s.chars().skip(count - tail).collect();
    format!("{prefix}…{suffix}")
}

pub fn render_input_with_cursor(
    buffer: &str,
    cursor_byte: usize,
    masked: bool,
    max_width: usize,
) -> (String, String) {
    let mut safe_byte = cursor_byte.min(buffer.len());
    while safe_byte > 0 && !buffer.is_char_boundary(safe_byte) {
        safe_byte -= 1;
    }
    let (raw_before, raw_after) = buffer.split_at(safe_byte);

    let before_disp: String = if masked {
        "•".repeat(raw_before.chars().count())
    } else {
        raw_before.to_string()
    };
    let after_disp: String = if masked {
        "•".repeat(raw_after.chars().count())
    } else {
        raw_after.to_string()
    };

    let budget = max_width.saturating_sub(1);
    let before_w = UnicodeWidthStr::width(before_disp.as_str());
    let trimmed_before =
        if before_w > budget / 2 + budget % 2 && UnicodeWidthStr::width(after_disp.as_str()) > 0 {
            tail_chars(&before_disp, budget.saturating_sub(4).max(4))
        } else if before_w > budget {
            tail_chars(&before_disp, budget)
        } else {
            before_disp
        };

    let used = UnicodeWidthStr::width(trimmed_before.as_str());
    let rem = budget.saturating_sub(used);
    let trimmed_after = truncate_display(&after_disp, rem);
    (trimmed_before, trimmed_after)
}

fn tail_chars(s: &str, max_width: usize) -> String {
    let mut chars: Vec<char> = Vec::new();
    let mut w = 0usize;
    for ch in s.chars().rev() {
        let cw = ch.width().unwrap_or(0);
        if w + cw > max_width {
            break;
        }
        chars.push(ch);
        w += cw;
    }
    chars.into_iter().rev().collect()
}

pub fn apply_line_edit_key(buffer: &mut String, cursor: &mut usize, key: KeyEvent) -> bool {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    if ctrl {
        match key.code {
            KeyCode::Char('a') => {
                *cursor = 0;
                return true;
            }
            KeyCode::Char('e') => {
                *cursor = buffer.len();
                return true;
            }
            KeyCode::Char('u') => {
                let c = (*cursor).min(buffer.len());
                buffer.drain(..c);
                *cursor = 0;
                return true;
            }
            KeyCode::Char('k') => {
                let c = (*cursor).min(buffer.len());
                buffer.truncate(c);
                *cursor = c;
                return true;
            }
            KeyCode::Char('w') => {
                *cursor = delete_prev_word(buffer, *cursor);
                return true;
            }
            _ => return false,
        }
    }

    match key.code {
        KeyCode::Left => {
            *cursor = prev_char_boundary(buffer, *cursor);
            true
        }
        KeyCode::Right => {
            *cursor = next_char_boundary(buffer, *cursor);
            true
        }
        KeyCode::Home => {
            *cursor = 0;
            true
        }
        KeyCode::End => {
            *cursor = buffer.len();
            true
        }
        KeyCode::Backspace => {
            if *cursor > 0 {
                let cur = (*cursor).min(buffer.len());
                let prev = prev_char_boundary(buffer, cur);
                buffer.drain(prev..cur);
                *cursor = prev;
            }
            true
        }
        KeyCode::Delete => {
            if *cursor < buffer.len() {
                let cur = (*cursor).min(buffer.len());
                let next = next_char_boundary(buffer, cur);
                buffer.drain(cur..next);
            }
            true
        }
        KeyCode::Char(c) => {
            let cur = (*cursor).min(buffer.len());
            buffer.insert(cur, c);
            *cursor = cur + c.len_utf8();
            true
        }
        _ => false,
    }
}

pub fn prev_char_boundary(s: &str, idx: usize) -> usize {
    if idx == 0 {
        return 0;
    }
    let mut i = idx.min(s.len()) - 1;
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

pub fn next_char_boundary(s: &str, idx: usize) -> usize {
    if idx >= s.len() {
        return s.len();
    }
    let mut i = idx + 1;
    while i < s.len() && !s.is_char_boundary(i) {
        i += 1;
    }
    i
}

pub fn delete_prev_word(s: &mut String, cursor: usize) -> usize {
    let cur = cursor.min(s.len());
    let mut start = cur;
    while start > 0 {
        let prev = prev_char_boundary(s, start);
        if s[prev..start].chars().all(char::is_whitespace) {
            start = prev;
        } else {
            break;
        }
    }
    while start > 0 {
        let prev = prev_char_boundary(s, start);
        if !s[prev..start].chars().all(char::is_whitespace) {
            start = prev;
        } else {
            break;
        }
    }
    s.drain(start..cur);
    start
}

fn clock_digit(ch: char) -> [&'static str; 3] {
    match ch {
        '0' => ["▛▀▜", "▌ ▐", "▙▄▟"],
        '1' => [" ▗▌", "  ▌", " ▗▙"],
        '2' => ["▀▀▜", "▗▄▟", "▙▄▄"],
        '3' => ["▀▀▜", " ▀▜", "▄▄▟"],
        '4' => ["▌ ▌", "▙▄▜", "  ▌"],
        '5' => ["▛▀▀", "▀▀▜", "▄▄▟"],
        '6' => ["▛▀▀", "▛▀▜", "▙▄▟"],
        '7' => ["▀▀▜", "  ▌", "  ▌"],
        '8' => ["▛▀▜", "▛▀▜", "▙▄▟"],
        '9' => ["▛▀▜", "▀▀▜", "▄▄▟"],
        ':' => [" ", "▪", "▪"],
        _ => ["   ", "   ", "   "],
    }
}

/// Renders a 3-row block-art digital stopwatch (exact display width 17 cols).
/// Formats `MM:SS` up to 99:59, then switches to `HH:MM` (capped at 99:59).
pub fn render_block_clock(elapsed_secs: u64) -> [String; 3] {
    let formatted = if elapsed_secs < 6_000 {
        let mins = elapsed_secs / 60;
        let secs = elapsed_secs % 60;
        format!("{mins:02}:{secs:02}")
    } else {
        let hours = (elapsed_secs / 3_600).min(99);
        let mins = (elapsed_secs % 3_600) / 60;
        format!("{hours:02}:{mins:02}")
    };

    let chars: Vec<char> = formatted.chars().collect();
    let mut rows = [String::new(), String::new(), String::new()];
    for (r, row) in rows.iter_mut().enumerate() {
        for (idx, &ch) in chars.iter().enumerate() {
            if idx > 0 {
                row.push(' ');
            }
            row.push_str(clock_digit(ch)[r]);
        }
    }
    rows
}

/// Renders a smooth rotating Braille oscilloscope wave of exact `width` cells.
pub fn render_scope_wave(tick: u64, active: bool, fault: bool, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    if fault {
        const FAULT_WAVE: [char; 10] = ['⣀', '⣠', '⣴', '⣿', '⣿', '⣴', '⣠', '⣀', '⣀', '⣀'];
        let offset = (tick as usize) % FAULT_WAVE.len();
        (0..width)
            .map(|i| FAULT_WAVE[(i + offset) % FAULT_WAVE.len()])
            .collect()
    } else if active {
        const ACTIVE_WAVE: [char; 8] = ['⢀', '⣠', '⣴', '⣾', '⣷', '⣦', '⣄', '⡀'];
        let offset = (tick as usize) % ACTIVE_WAVE.len();
        (0..width)
            .map(|i| ACTIVE_WAVE[(i + offset) % ACTIVE_WAVE.len()])
            .collect()
    } else {
        std::iter::repeat_n('⣀', width).collect()
    }
}

pub fn fill_rect(buf: &mut Buffer, area: Rect, bg: Color) {
    let bounds = area.intersection(buf.area);
    let style = Style::default().bg(bg);
    for y in bounds.y..bounds.y.saturating_add(bounds.height) {
        for x in bounds.x..bounds.x.saturating_add(bounds.width) {
            let cell = &mut buf[(x, y)];
            cell.set_symbol(" ");
            cell.set_style(style);
        }
    }
}

fn draw_char_row(buf: &mut Buffer, x: u16, y: u16, w: u16, symbol: &str, style: Style) {
    if y < buf.area.y || y >= buf.area.y.saturating_add(buf.area.height) || w == 0 {
        return;
    }
    let start_x = x.max(buf.area.x);
    let end_x = x
        .saturating_add(w)
        .min(buf.area.x.saturating_add(buf.area.width));
    for col in start_x..end_x {
        let cell = &mut buf[(col, y)];
        cell.set_symbol(symbol);
        cell.set_style(style);
    }
}

pub fn draw_heavy_rule_row(buf: &mut Buffer, x: u16, y: u16, w: u16, fg: Color, bg: Color) {
    draw_char_row(buf, x, y, w, "━", Style::default().fg(fg).bg(bg));
}

pub fn draw_light_rule_row(buf: &mut Buffer, x: u16, y: u16, w: u16, fg: Color, bg: Color) {
    draw_char_row(buf, x, y, w, "─", Style::default().fg(fg).bg(bg));
}

fn draw_framed_cap_row(buf: &mut Buffer, x: u16, y: u16, w: u16, caps: [&str; 3], style: Style) {
    if y < buf.area.y || y >= buf.area.y.saturating_add(buf.area.height) || w == 0 {
        return;
    }
    let [left, mid, right] = caps;
    let end_x = x.saturating_add(w);
    let clip_start = x.max(buf.area.x);
    let clip_end = end_x.min(buf.area.x.saturating_add(buf.area.width));
    for col in clip_start..clip_end {
        let sym = if w == 1 {
            mid
        } else if col == x {
            left
        } else if col + 1 == end_x {
            right
        } else {
            mid
        };
        let cell = &mut buf[(col, y)];
        cell.set_symbol(sym);
        cell.set_style(style);
    }
}

pub fn draw_keycap_top_row(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    w: u16,
    border_fg: Color,
    surround_bg: Color,
) {
    if w == 0 {
        return;
    }
    let body_w = w.saturating_sub(1).max(1);
    draw_char_row(
        buf,
        x,
        y,
        body_w,
        "▁",
        Style::default().fg(border_fg).bg(surround_bg),
    );
    if w >= 2 {
        draw_char_row(
            buf,
            x.saturating_add(body_w),
            y,
            1,
            " ",
            Style::default().bg(surround_bg),
        );
    }
}

pub fn draw_keycap_lip_row(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    w: u16,
    lip_fg: Color,
    shadow_fg: Color,
    surround_bg: Color,
) {
    if w == 0 {
        return;
    }
    let body_w = w.saturating_sub(1).max(1);
    draw_char_row(
        buf,
        x,
        y,
        body_w,
        "▀",
        Style::default().fg(lip_fg).bg(surround_bg),
    );
    if w >= 2 {
        draw_char_row(
            buf,
            x.saturating_add(body_w),
            y,
            1,
            "▘",
            Style::default().fg(shadow_fg).bg(surround_bg),
        );
    }
}

pub fn draw_recessed_top_row(buf: &mut Buffer, x: u16, y: u16, w: u16, fg: Color, bg: Color) {
    draw_framed_cap_row(
        buf,
        x,
        y,
        w,
        ["▗", "▄", "▖"],
        Style::default().fg(fg).bg(bg),
    );
}

pub fn draw_recessed_bot_row(buf: &mut Buffer, x: u16, y: u16, w: u16, fg: Color, bg: Color) {
    draw_framed_cap_row(
        buf,
        x,
        y,
        w,
        ["▝", "▀", "▘"],
        Style::default().fg(fg).bg(bg),
    );
}

pub fn keycap_top_line(
    w: u16,
    border_fg: Color,
    surround_bg: Color,
    hit: Option<HitAction>,
) -> VirtualLine {
    let mut lb = LineBuilder::new();
    let body_w = w.saturating_sub(1).max(1) as usize;
    let rim_s = Style::default().fg(border_fg).bg(surround_bg);
    let bg_s = Style::default().bg(surround_bg);
    if let Some(action) = hit {
        lb.push_hit("▁".repeat(body_w), rim_s, action);
    } else {
        lb.push("▁".repeat(body_w), rim_s);
    }
    if w >= 2 {
        lb.push(" ", bg_s);
    }
    lb.finish()
}

pub fn keycap_lip_line(
    w: u16,
    lip_fg: Color,
    shadow_fg: Color,
    surround_bg: Color,
    hit: Option<HitAction>,
) -> VirtualLine {
    let mut lb = LineBuilder::new();
    let body_w = w.saturating_sub(1).max(1) as usize;
    let lip_s = Style::default().fg(lip_fg).bg(surround_bg);
    let corner_s = Style::default().fg(shadow_fg).bg(surround_bg);
    if let Some(action) = hit {
        lb.push_hit("▀".repeat(body_w), lip_s, action.clone());
        if w >= 2 {
            lb.push_hit("▘", corner_s, action);
        }
    } else {
        lb.push("▀".repeat(body_w), lip_s);
        if w >= 2 {
            lb.push("▘", corner_s);
        }
    }
    lb.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_block_clock_3x17_invariant() {
        for &secs in &[0u64, 5, 59, 60, 261, 5999, 6000, 7384, 360_000] {
            let rows = render_block_clock(secs);
            for row in &rows {
                assert_eq!(
                    UnicodeWidthStr::width(row.as_str()),
                    17,
                    "row width mismatch for {secs}s: {row:?}"
                );
            }
        }
    }

    #[test]
    fn render_scope_wave_modes_and_widths() {
        let idle = render_scope_wave(0, false, false, 16);
        assert_eq!(UnicodeWidthStr::width(idle.as_str()), 16);
        assert!(idle.chars().all(|c| c == '⣀'));

        let active0 = render_scope_wave(0, true, false, 16);
        let active1 = render_scope_wave(1, true, false, 16);
        assert_eq!(UnicodeWidthStr::width(active0.as_str()), 16);
        assert_ne!(active0, active1);

        let fault0 = render_scope_wave(0, false, true, 12);
        let fault2 = render_scope_wave(2, false, true, 12);
        assert_eq!(UnicodeWidthStr::width(fault0.as_str()), 12);
        assert!(fault0.contains('⣿'));
        assert_ne!(fault0, fault2);

        assert_eq!(render_scope_wave(0, true, false, 0), "");
    }

    #[test]
    fn unicode_wrap_and_truncate_are_safe() {
        let cjk = "日本語のテスト文字列です";
        let trunc = truncate_display(cjk, 8);
        assert!(UnicodeWidthStr::width(trunc.as_str()) <= 8);
        assert!(trunc.ends_with('…'));

        let padded = pad_or_truncate("ok", 6);
        assert_eq!(padded, "ok    ");

        let wrapped = wrap_text("superlongwordwithoutspaces こんにちは世界", 10);
        for line in wrapped {
            assert!(UnicodeWidthStr::width(line.as_str()) <= 10);
        }
    }
}
