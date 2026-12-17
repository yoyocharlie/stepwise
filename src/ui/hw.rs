//! Hardware-faceplate drawing primitives.
//!
//! The reference design uses 1–3px CSS borders around flat filled pads. Terminals cannot draw
//! sub-cell borders with box-drawing glyphs without visibly floating them inside the fill, so
//! every frame here is built from Unicode *eighth blocks*, which modern terminals (iTerm2,
//! WezTerm, kitty, Ghostty, Alacritty, xterm.js) render natively and seamlessly:
//!
//! * `▔` upper 1/8 – a hairline on the top edge of a cell
//! * `▁` lower 1/8 – a hairline on the bottom edge of a cell
//! * `▏` left 1/8 / `▕` right 1/8 – hairlines on the side edges of a cell
//! * `▂` lower 1/4 – the thicker 3px "key shadow" under a pad
//!
//! A pad ("tall" frame) is drawn as:
//!
//! ```text
//!  ▕▔▔▔▔▔▔▔▔▏   top hairline at the top of a padding row (fill below it)
//!  ▕ content▏   side hairlines live in the cells just outside the fill
//!  ▕▂▂▂▂▂▂▂▂▏   key shadow at the bottom of a padding row (fill above it)
//! ```
//!
//! so the hairlines hug the fill exactly like a CSS border box, with clean corners.

use crate::ui::app::HitAction;
use crate::ui::text::{LineBuilder, VirtualLine};
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier, Style};
use unicode_width::UnicodeWidthStr;

pub const TOP_HAIRLINE: &str = "▔";
pub const BOTTOM_HAIRLINE: &str = "▁";
pub const LEFT_HAIRLINE: &str = "▏";
pub const RIGHT_HAIRLINE: &str = "▕";
pub const KEY_SHADOW: &str = "▂";

pub fn fg_bg(fg: Color, bg: Color) -> Style {
    Style::default().fg(fg).bg(bg)
}

pub fn bold(fg: Color, bg: Color) -> Style {
    Style::default().fg(fg).bg(bg).add_modifier(Modifier::BOLD)
}

pub fn bg(bg: Color) -> Style {
    Style::default().bg(bg)
}

pub fn text_w(s: &str) -> u16 {
    UnicodeWidthStr::width(s) as u16
}

/// Linear blend of two RGB colours (`t` = weight of `a`). Non-RGB colours return `a`.
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    match (a, b) {
        (Color::Rgb(ar, ag, ab), Color::Rgb(br, bgc, bb)) => {
            let f = |x: u8, y: u8| -> u8 {
                (x as f32 * t + y as f32 * (1.0 - t))
                    .round()
                    .clamp(0.0, 255.0) as u8
            };
            Color::Rgb(f(ar, br), f(ag, bgc), f(ab, bb))
        }
        _ => a,
    }
}

/// Writes one symbol into a buffer cell, silently clipping out-of-bounds writes.
pub fn put(buf: &mut Buffer, x: u16, y: u16, symbol: &str, style: Style) {
    let area = buf.area;
    if x < area.x || y < area.y || x >= area.x + area.width || y >= area.y + area.height {
        return;
    }
    let cell = &mut buf[(x, y)];
    cell.set_symbol(symbol);
    cell.set_style(style);
}

/// Repeats one symbol across `w` cells of a buffer row.
pub fn hrun(buf: &mut Buffer, x: u16, y: u16, w: u16, symbol: &str, style: Style) {
    for col in x..x.saturating_add(w) {
        put(buf, col, y, symbol, style);
    }
}

/// Writes a styled string into a buffer row (clipped at `max_x`), returning the column after it.
pub fn put_str(buf: &mut Buffer, x: u16, y: u16, s: &str, style: Style, max_x: u16) -> u16 {
    let area = buf.area;
    if y < area.y || y >= area.y + area.height || x >= max_x || x < area.x {
        return x;
    }
    let limit = max_x.min(area.x + area.width).saturating_sub(x) as usize;
    let (end_x, _) = buf.set_stringn(x, y, s, limit, style);
    end_x
}

/// A 1-row hardware chip (`▏label▕`) framed by hairlines in the rows above and below.
/// `x` is the chip's first cell; returns the chip width. Needs rows `y-1` and `y+1`.
#[allow(clippy::too_many_arguments)]
pub fn draw_chip(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    label: &str,
    label_style: Style,
    fill: Color,
    border: Color,
    outside: Color,
    framed_rows: bool,
) -> u16 {
    let w = text_w(label) + 2;
    put(buf, x, y, LEFT_HAIRLINE, fg_bg(border, fill));
    put_str(buf, x + 1, y, label, label_style, x + w - 1);
    put(buf, x + w - 1, y, RIGHT_HAIRLINE, fg_bg(border, fill));
    if framed_rows {
        if y > buf.area.y {
            hrun(buf, x, y - 1, w, BOTTOM_HAIRLINE, fg_bg(border, outside));
        }
        hrun(buf, x, y + 1, w, TOP_HAIRLINE, fg_bg(border, outside));
    }
    w
}

/// Colours of one tall pad frame.
#[derive(Clone)]
pub struct PadFrame {
    pub fill: Color,
    pub border: Color,
    pub shadow: Color,
    pub outside: Color,
    pub hit: Option<HitAction>,
}

impl PadFrame {
    fn push(&self, lb: &mut LineBuilder, s: impl Into<String>, style: Style) {
        match self.hit.clone() {
            Some(h) => lb.push_hit(s, style, h),
            None => {
                lb.push(s, style);
            }
        }
    }

    /// Left outside cell carrying the side hairline.
    pub fn open(&self, lb: &mut LineBuilder) {
        self.push(lb, RIGHT_HAIRLINE, fg_bg(self.border, self.outside));
    }

    /// Right outside cell carrying the side hairline.
    pub fn close(&self, lb: &mut LineBuilder) {
        self.push(lb, LEFT_HAIRLINE, fg_bg(self.border, self.outside));
    }

    /// Top padding row with the top hairline (`inner_w` fill cells).
    pub fn top(&self, inner_w: u16) -> VirtualLine {
        let mut lb = LineBuilder::new();
        self.open(&mut lb);
        self.push(
            &mut lb,
            TOP_HAIRLINE.repeat(inner_w as usize),
            fg_bg(self.border, self.fill),
        );
        self.close(&mut lb);
        lb.finish()
    }

    /// Bottom padding row with the thick key shadow.
    pub fn bottom(&self, inner_w: u16) -> VirtualLine {
        let mut lb = LineBuilder::new();
        self.open(&mut lb);
        self.push(
            &mut lb,
            KEY_SHADOW.repeat(inner_w as usize),
            fg_bg(self.shadow, self.fill),
        );
        self.close(&mut lb);
        lb.finish()
    }

    /// Bottom padding row closed by a hairline (uniform-border panels such as OLED windows).
    pub fn bottom_hairline(&self, inner_w: u16) -> VirtualLine {
        let mut lb = LineBuilder::new();
        self.open(&mut lb);
        self.push(
            &mut lb,
            BOTTOM_HAIRLINE.repeat(inner_w as usize),
            fg_bg(self.shadow, self.fill),
        );
        self.close(&mut lb);
        lb.finish()
    }

    /// Blank interior row.
    pub fn blank(&self, inner_w: u16) -> VirtualLine {
        let mut lb = LineBuilder::new();
        self.open(&mut lb);
        self.push(&mut lb, " ".repeat(inner_w as usize), bg(self.fill));
        self.close(&mut lb);
        lb.finish()
    }

    /// Wraps an interior row builder: opens the side, lets `f` push exactly the interior,
    /// pads it with fill to `inner_w`, then closes the side.
    pub fn row(&self, inner_w: u16, f: impl FnOnce(&mut LineBuilder)) -> VirtualLine {
        let mut lb = LineBuilder::new();
        self.open(&mut lb);
        let start = lb.col();
        f(&mut lb);
        let target = start + inner_w;
        if lb.col() < target {
            match self.hit.clone() {
                Some(h) => lb.push_hit_pad_to(target, ' ', bg(self.fill), h),
                None => lb.push_pad_to(target, ' ', bg(self.fill)),
            }
        }
        self.close(&mut lb);
        lb.finish()
    }
}

/// Visible width of a virtual line.
pub fn line_width(vl: &VirtualLine) -> u16 {
    vl.line
        .spans
        .iter()
        .map(|s| UnicodeWidthStr::width(s.content.as_ref()) as u16)
        .sum()
}

/// Concatenates fixed-width segments into one line, shifting hit offsets.
pub fn concat(parts: Vec<VirtualLine>) -> VirtualLine {
    let mut spans = Vec::new();
    let mut hits = Vec::new();
    let mut offset = 0u16;
    for part in parts {
        let w = line_width(&part);
        for mut h in part.hits {
            h.x_offset = h.x_offset.saturating_add(offset);
            hits.push(h);
        }
        spans.extend(part.line.spans);
        offset = offset.saturating_add(w);
    }
    VirtualLine {
        line: ratatui::text::Line::from(spans),
        hits,
    }
}
