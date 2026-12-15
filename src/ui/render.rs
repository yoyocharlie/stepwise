use crate::model::{CopyKind, StepStatus};
use crate::ui::app::{ActionItem, App, Focus, HitAction, HitRegion, Mode, ToastKind};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState,
};
use ratatui::Frame;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

struct RowHit {
    x_offset: u16,
    width: u16,
    action: HitAction,
}

struct VirtualLine {
    line: Line<'static>,
    hits: Vec<RowHit>,
}

struct LineBuilder {
    spans: Vec<Span<'static>>,
    hits: Vec<RowHit>,
    col: u16,
}

impl LineBuilder {
    fn new() -> Self {
        Self {
            spans: Vec::new(),
            hits: Vec::new(),
            col: 0,
        }
    }

    fn push(&mut self, text: impl Into<String>, style: Style) -> (u16, u16) {
        let s = text.into();
        let w = UnicodeWidthStr::width(s.as_str()) as u16;
        let start = self.col;
        self.col = self.col.saturating_add(w);
        self.spans.push(Span::styled(s, style));
        (start, w)
    }

    fn push_hit(&mut self, text: impl Into<String>, style: Style, action: HitAction) {
        let (x_offset, width) = self.push(text, style);
        if width > 0 {
            self.hits.push(RowHit {
                x_offset,
                width,
                action,
            });
        }
    }

    fn push_pad_to(&mut self, target_col: u16, fill: char, style: Style) {
        if self.col < target_col {
            let count = (target_col - self.col) as usize;
            let s: String = std::iter::repeat_n(fill, count).collect();
            self.push(s, style);
        }
    }

    fn finish(self) -> VirtualLine {
        VirtualLine {
            line: Line::from(self.spans),
            hits: self.hits,
        }
    }
}

pub fn render(frame: &mut Frame, app: &mut App) {
    app.hits.clear();
    app.action_line_ranges.clear();

    let area = frame.area();
    if area.width < 20 || area.height < 8 {
        let msg = Paragraph::new("Terminal too small for stepwise UI");
        frame.render_widget(msg, area);
        return;
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(4),
            Constraint::Length(2),
        ])
        .split(area);

    render_header(frame, app, chunks[0]);

    if app.guide.is_none() {
        app.sidebar_rect = Rect::default();
        app.detail_rect = chunks[1];
        render_empty_state(frame, app, chunks[1]);
    } else if area.width >= 84 {
        let side_w = ((area.width as u32 * 32) / 100).clamp(26, 36) as u16;
        let main_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(side_w), Constraint::Min(30)])
            .split(chunks[1]);
        app.sidebar_rect = main_chunks[0];
        app.detail_rect = main_chunks[1];
        render_sidebar_wide(frame, app, main_chunks[0]);
        render_detail(frame, app, main_chunks[1]);
    } else {
        let main_chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(4), Constraint::Min(4)])
            .split(chunks[1]);
        app.sidebar_rect = main_chunks[0];
        app.detail_rect = main_chunks[1];
        render_sidebar_narrow(frame, app, main_chunks[0]);
        render_detail(frame, app, main_chunks[1]);
    }

    render_footer(frame, app, chunks[2]);

    match &app.mode {
        Mode::Help => render_help_modal(frame, app, area),
        Mode::EditNote { .. } => render_note_modal(frame, app, area),
        Mode::GuidePicker { .. } => render_picker_modal(frame, app, area),
        _ => {}
    }
}

fn render_header(frame: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme;
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(t.border_dim));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.width == 0 || inner.height == 0 {
        return;
    }

    let mut lb = LineBuilder::new();
    lb.push(
        "◆ ",
        Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
    );
    lb.push(
        "stepwise",
        Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
    );

    if let Some(ref guide) = app.guide {
        lb.push(" │ ", Style::default().fg(t.border_dim));

        let (done, total) = guide.progress();
        let pct = (done * 100).checked_div(total).unwrap_or(0);
        let bar_w = if inner.width >= 76 { 10 } else { 6 };
        let filled = (done * bar_w).checked_div(total).unwrap_or(0);
        let empty = bar_w.saturating_sub(filled);
        let bar_filled: String = std::iter::repeat_n('━', filled).collect();
        let bar_empty: String = std::iter::repeat_n('░', empty).collect();

        let right_text = format!(" {done}/{total}  {pct:>3}%  ● live");
        let right_w = UnicodeWidthStr::width(right_text.as_str()) as u16 + bar_w as u16 + 2;
        let max_title_w = inner.width.saturating_sub(lb.col + right_w);

        let title = truncate_display(&guide.title, max_title_w as usize);
        lb.push_hit(
            title,
            Style::default().fg(t.text).add_modifier(Modifier::BOLD),
            HitAction::OpenGuidePicker,
        );

        let pad_target = inner.width.saturating_sub(right_w);
        lb.push_pad_to(pad_target, ' ', Style::default());

        lb.push(format!(" {done}/{total} "), Style::default().fg(t.muted));
        lb.push(bar_filled, Style::default().fg(t.green));
        lb.push(bar_empty, Style::default().fg(t.border_dim));
        lb.push(format!(" {pct:>3}% "), Style::default().fg(t.text));
        lb.push("● ", Style::default().fg(t.green));
        lb.push("live", Style::default().fg(t.muted));
    } else {
        lb.push(" │ ", Style::default().fg(t.border_dim));
        lb.push("No guide loaded", Style::default().fg(t.muted));
    }

    let vl = lb.finish();
    register_line_hits(&mut app.hits, inner.x, inner.y, inner.width, &vl.hits);
    frame.render_widget(Paragraph::new(vl.line), inner);
}

fn render_empty_state(frame: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme;
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(t.border(true));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let mut lines: Vec<VirtualLine> = Vec::new();
    let pad_top = inner.height.saturating_sub(8) / 2;
    for _ in 0..pad_top {
        lines.push(LineBuilder::new().finish());
    }

    let center = |lb: &mut LineBuilder, content_w: u16| {
        let left = inner.width.saturating_sub(content_w) / 2;
        lb.push_pad_to(left, ' ', Style::default());
    };

    {
        let mut lb = LineBuilder::new();
        let txt = "◆ Waiting for agent instructions…";
        center(&mut lb, UnicodeWidthStr::width(txt) as u16);
        lb.push(
            txt,
            Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
        );
        lines.push(lb.finish());
    }
    lines.push(LineBuilder::new().finish());
    {
        let mut lb = LineBuilder::new();
        let txt = "Ask Claude Code to walk you through a task with /stepwise,";
        center(&mut lb, UnicodeWidthStr::width(txt) as u16);
        lb.push(txt, Style::default().fg(t.muted));
        lines.push(lb.finish());
    }
    {
        let mut lb = LineBuilder::new();
        let txt = "or pipe guide JSON into:  stepwise load --open";
        center(&mut lb, UnicodeWidthStr::width(txt) as u16);
        lb.push("or pipe guide JSON into:  ", Style::default().fg(t.muted));
        lb.push("stepwise load --open", Style::default().fg(t.cyan));
        lines.push(lb.finish());
    }
    lines.push(LineBuilder::new().finish());
    {
        let mut lb = LineBuilder::new();
        let btn1 = " [d] Load interactive demo ";
        let btn2 = " [q] Quit ";
        let total_w = UnicodeWidthStr::width(btn1) as u16 + 2 + UnicodeWidthStr::width(btn2) as u16;
        center(&mut lb, total_w);
        lb.push_hit(
            btn1,
            Style::default()
                .fg(t.pill_fg)
                .bg(t.surface_pill)
                .add_modifier(Modifier::BOLD),
            HitAction::LoadDemo,
        );
        lb.push("  ", Style::default());
        lb.push(btn2, Style::default().fg(t.muted).bg(t.surface_pill));
        lines.push(lb.finish());
    }

    let rendered: Vec<Line<'static>> = lines
        .iter()
        .enumerate()
        .take(inner.height as usize)
        .map(|(row, vl)| {
            register_line_hits(
                &mut app.hits,
                inner.x,
                inner.y + row as u16,
                inner.width,
                &vl.hits,
            );
            vl.line.clone()
        })
        .collect();

    frame.render_widget(Paragraph::new(rendered), inner);
}

fn render_sidebar_wide(frame: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme;
    let focused = app.focus == Focus::Steps;
    let block = Block::default()
        .title(Span::styled(" Steps ", t.title(focused)))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(t.border(focused));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    app.hits.push(HitRegion {
        rect: area,
        action: HitAction::FocusSteps,
    });

    if inner.width == 0 || inner.height == 0 {
        return;
    }

    let vis = app.visible_step_indices();
    let Some(ref guide) = app.guide else {
        return;
    };

    if vis.is_empty() {
        let msg = Paragraph::new(Line::from(Span::styled(
            "No matching steps",
            Style::default().fg(t.muted),
        )));
        frame.render_widget(msg, inner);
        return;
    }

    // Keep selected step visible in sidebar
    let vis_pos = vis
        .iter()
        .position(|&i| i == app.selected_step)
        .unwrap_or(0) as u16;
    let view_h = inner.height;
    if vis_pos < app.sidebar_scroll {
        app.sidebar_scroll = vis_pos;
    } else if vis_pos >= app.sidebar_scroll.saturating_add(view_h) {
        app.sidebar_scroll = vis_pos.saturating_sub(view_h.saturating_sub(1));
    }

    let mut rendered_lines = Vec::new();
    for (row_idx, &step_idx) in vis
        .iter()
        .skip(app.sidebar_scroll as usize)
        .take(view_h as usize)
        .enumerate()
    {
        let step = &guide.steps[step_idx];
        let is_selected = step_idx == app.selected_step;
        let row_y = inner.y + row_idx as u16;

        let status_color = status_color(t, step.status);
        let glyph = if is_selected && step.status == StepStatus::Pending {
            "▸"
        } else {
            step.status.glyph()
        };

        let prefix = format!(" {glyph} {:>2}. ", step_idx + 1);
        let badge = if step.note.is_some() {
            " ✎"
        } else if step.inputs.iter().any(|i| !i.has_value()) {
            " ▫"
        } else {
            ""
        };
        let avail = inner.width.saturating_sub(
            UnicodeWidthStr::width(prefix.as_str()) as u16 + UnicodeWidthStr::width(badge) as u16,
        );
        let title_str = truncate_display(&step.title, avail as usize);

        let bg = if is_selected {
            t.surface_sel
        } else {
            ratatui::style::Color::Reset
        };
        let title_style = if is_selected {
            Style::default()
                .fg(t.pill_fg)
                .bg(bg)
                .add_modifier(Modifier::BOLD)
        } else if step.status.is_finished() {
            Style::default().fg(t.muted).bg(bg)
        } else {
            Style::default().fg(t.text).bg(bg)
        };

        let mut lb = LineBuilder::new();
        lb.push(
            format!(" {glyph} "),
            Style::default()
                .fg(status_color)
                .bg(bg)
                .add_modifier(Modifier::BOLD),
        );
        lb.push(
            format!("{:>2}. ", step_idx + 1),
            Style::default().fg(t.muted).bg(bg),
        );
        lb.push(title_str, title_style);
        if !badge.is_empty() {
            lb.push(badge, Style::default().fg(t.amber).bg(bg));
        }
        lb.push_pad_to(inner.width, ' ', Style::default().bg(bg));

        app.hits.push(HitRegion {
            rect: Rect::new(inner.x, row_y, inner.width, 1),
            action: HitAction::SelectStep(step_idx),
        });
        rendered_lines.push(lb.finish().line);
    }

    frame.render_widget(Paragraph::new(rendered_lines), inner);
}

fn render_sidebar_narrow(frame: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme;
    let focused = app.focus == Focus::Steps;
    let block = Block::default()
        .title(Span::styled(" Steps ", t.title(focused)))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(t.border(focused));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.width == 0 || inner.height == 0 {
        return;
    }

    let Some(ref guide) = app.guide else {
        return;
    };
    let Some(step) = guide.steps.get(app.selected_step) else {
        return;
    };

    let mut lb1 = LineBuilder::new();
    for (idx, s) in guide.steps.iter().enumerate() {
        let active = idx == app.selected_step;
        let glyph = if active && s.status == StepStatus::Pending {
            "▸"
        } else {
            s.status.glyph()
        };
        let style = if active {
            Style::default()
                .fg(t.pill_fg)
                .bg(t.surface_sel)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(status_color(t, s.status))
        };
        lb1.push_hit(
            format!(" {}{} ", idx + 1, glyph),
            style,
            HitAction::SelectStep(idx),
        );
        if lb1.col + 4 >= inner.width {
            break;
        }
    }
    let vl1 = lb1.finish();
    register_line_hits(&mut app.hits, inner.x, inner.y, inner.width, &vl1.hits);

    let mut lines = vec![vl1.line];
    if inner.height >= 2 {
        let label = format!(
            "Step {}/{}: {}",
            app.selected_step + 1,
            guide.steps.len(),
            step.title
        );
        lines.push(Line::from(Span::styled(
            truncate_display(&label, inner.width as usize),
            Style::default().fg(t.text).add_modifier(Modifier::BOLD),
        )));
    }

    frame.render_widget(Paragraph::new(lines), inner);
}

fn render_detail(frame: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme;
    let focused = app.focus == Focus::Detail;
    let title_str = if let Some(ref g) = app.guide {
        format!(" Step {}/{} ", app.selected_step + 1, g.steps.len().max(1))
    } else {
        " Detail ".to_string()
    };

    let block = Block::default()
        .title(Span::styled(title_str, t.title(focused)))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(t.border(focused));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    app.hits.push(HitRegion {
        rect: area,
        action: HitAction::FocusDetail,
    });

    if inner.width < 10 || inner.height == 0 {
        return;
    }

    // Reserve 1 space gap + 1 right column for scrollbar
    let content_w = inner.width.saturating_sub(2);
    app.detail_viewport_h = inner.height;

    let Some(step) = app.current_step().cloned() else {
        return;
    };
    let action_items = app.current_action_items();
    let vlines = build_detail_lines(app, &step, &action_items, content_w);

    let total_lines = vlines.len() as u16;
    let max_scroll = total_lines.saturating_sub(inner.height);
    app.detail_max_scroll = max_scroll;
    if app.detail_scroll > max_scroll {
        app.detail_scroll = max_scroll;
    }

    let start = app.detail_scroll as usize;
    let visible_lines: Vec<Line<'static>> = vlines
        .iter()
        .skip(start)
        .take(inner.height as usize)
        .enumerate()
        .map(|(row, vl)| {
            register_line_hits(
                &mut app.hits,
                inner.x,
                inner.y + row as u16,
                content_w,
                &vl.hits,
            );
            vl.line.clone()
        })
        .collect();

    let content_area = Rect::new(inner.x, inner.y, content_w, inner.height);
    frame.render_widget(Paragraph::new(visible_lines), content_area);

    if total_lines > inner.height {
        let mut sb_state =
            ScrollbarState::new(max_scroll as usize).position(app.detail_scroll as usize);
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .thumb_style(Style::default().fg(t.accent))
            .track_style(Style::default().fg(t.border_dim));
        frame.render_stateful_widget(scrollbar, inner, &mut sb_state);
    }

    // Clicking empty areas of detail focuses detail (registered earlier if needed, wait - we register FocusDetail only on border? No, let's leave clicks on items to activate items and not intercept).
}

fn build_detail_lines(
    app: &mut App,
    step: &crate::model::Step,
    action_items: &[ActionItem],
    width: u16,
) -> Vec<VirtualLine> {
    let t = app.theme;
    let w = width as usize;
    let mut out: Vec<VirtualLine> = Vec::new();
    let focused_detail = app.focus == Focus::Detail;

    // 1. Header: Title + Status badge
    let badge = format!(" {} {} ", step.status.glyph(), step.status.badge());
    let badge_w = UnicodeWidthStr::width(badge.as_str());
    let title_max = w.saturating_sub(badge_w + 2);
    let wrapped_title = wrap_text(&step.title, title_max.max(10));
    for (idx, part) in wrapped_title.iter().enumerate() {
        let mut lb = LineBuilder::new();
        lb.push(
            part.clone(),
            Style::default().fg(t.text).add_modifier(Modifier::BOLD),
        );
        if idx == 0 {
            let target_col = width.saturating_sub(badge_w as u16);
            lb.push_pad_to(target_col, ' ', Style::default());
            lb.push_hit(
                badge.clone(),
                Style::default()
                    .fg(status_color(t, step.status))
                    .bg(t.surface_pill)
                    .add_modifier(Modifier::BOLD),
                HitAction::ToggleDone,
            );
        }
        out.push(lb.finish());
    }

    // 2. Concise action text
    if let Some(ref action) = step.action {
        out.push(LineBuilder::new().finish());
        for line in wrap_text(action, w) {
            let mut lb = LineBuilder::new();
            lb.push(line, Style::default().fg(t.text));
            out.push(lb.finish());
        }
    }

    // 3. Caution callout
    if let Some(ref caution) = step.caution {
        out.push(LineBuilder::new().finish());
        let inner_w = w.saturating_sub(4).max(8);
        let wrapped = wrap_text(caution, inner_w);
        let mut top = LineBuilder::new();
        top.push("╭─ ", Style::default().fg(t.amber));
        top.push(
            "! CAUTION ",
            Style::default().fg(t.amber).add_modifier(Modifier::BOLD),
        );
        let fill_w = width.saturating_sub(top.col + 1);
        for _ in 0..fill_w {
            top.push("─", Style::default().fg(t.amber));
        }
        top.push("╮", Style::default().fg(t.amber));
        out.push(top.finish());

        for part in wrapped {
            let mut lb = LineBuilder::new();
            lb.push("│ ", Style::default().fg(t.amber));
            lb.push(part, Style::default().fg(t.amber));
            lb.push_pad_to(width.saturating_sub(1), ' ', Style::default());
            lb.push("│", Style::default().fg(t.amber));
            out.push(lb.finish());
        }

        let mut bot = LineBuilder::new();
        bot.push("╰", Style::default().fg(t.amber));
        for _ in 0..width.saturating_sub(2) {
            bot.push("─", Style::default().fg(t.amber));
        }
        bot.push("╯", Style::default().fg(t.amber));
        out.push(bot.finish());
    }

    let mut action_idx = 0usize;

    // 4. URLs
    if !step.urls.is_empty() {
        out.push(LineBuilder::new().finish());
        let mut hdr = LineBuilder::new();
        hdr.push(
            "URL",
            Style::default().fg(t.muted).add_modifier(Modifier::BOLD),
        );
        out.push(hdr.finish());

        for u in &step.urls {
            let start_line = out.len() as u16;
            let num = action_items
                .get(action_idx)
                .map(|a| a.num())
                .unwrap_or(action_idx + 1);
            let is_sel = focused_detail && app.selected_action == action_idx;
            let row_bg = if is_sel {
                t.surface_sel
            } else {
                t.surface_card
            };

            let mut lb = LineBuilder::new();
            lb.push(
                format!("[{num}] "),
                Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
            );
            let label = u
                .label
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .map(|s| format!("↗ {s} "))
                .unwrap_or_else(|| "↗ Open ".to_string());
            lb.push_hit(
                label,
                Style::default()
                    .fg(t.cyan)
                    .bg(row_bg)
                    .add_modifier(Modifier::BOLD),
                HitAction::OpenUrl(u.url.clone()),
            );

            let copy_btn = " [y Copy] ";
            let copy_w = UnicodeWidthStr::width(copy_btn) as u16;
            let url_avail = width.saturating_sub(lb.col + copy_w + 1);
            let url_w = UnicodeWidthStr::width(u.url.as_str()) as u16;

            if url_w <= url_avail {
                lb.push_hit(
                    u.url.clone(),
                    Style::default()
                        .fg(t.cyan)
                        .bg(row_bg)
                        .add_modifier(Modifier::UNDERLINED),
                    HitAction::OpenUrl(u.url.clone()),
                );
                lb.push_pad_to(
                    width.saturating_sub(copy_w),
                    ' ',
                    Style::default().bg(row_bg),
                );
                lb.push_hit(
                    copy_btn,
                    Style::default().fg(t.pill_fg).bg(t.surface_pill),
                    HitAction::CopyText {
                        label: u.display_label().to_string(),
                        text: u.url.clone(),
                    },
                );
                out.push(lb.finish());
            } else {
                lb.push_pad_to(
                    width.saturating_sub(copy_w),
                    ' ',
                    Style::default().bg(row_bg),
                );
                lb.push_hit(
                    copy_btn,
                    Style::default().fg(t.pill_fg).bg(t.surface_pill),
                    HitAction::CopyText {
                        label: u.display_label().to_string(),
                        text: u.url.clone(),
                    },
                );
                out.push(lb.finish());

                let indent = "    ";
                let url_wrap_w = w.saturating_sub(indent.len()).max(12);
                for chunk in split_long_word(&u.url, url_wrap_w) {
                    let mut ulb = LineBuilder::new();
                    ulb.push(indent, Style::default().bg(row_bg));
                    ulb.push_hit(
                        chunk,
                        Style::default()
                            .fg(t.cyan)
                            .bg(row_bg)
                            .add_modifier(Modifier::UNDERLINED),
                        HitAction::OpenUrl(u.url.clone()),
                    );
                    ulb.push_pad_to(width, ' ', Style::default().bg(row_bg));
                    out.push(ulb.finish());
                }
            }

            let end_line = out.len() as u16;
            app.action_line_ranges.push((start_line, end_line));
            action_idx += 1;
        }
    }

    // 5. UI Breadcrumb path
    if !step.path.is_empty() {
        out.push(LineBuilder::new().finish());
        let mut hdr = LineBuilder::new();
        hdr.push(
            "CLICK PATH",
            Style::default().fg(t.muted).add_modifier(Modifier::BOLD),
        );
        out.push(hdr.finish());

        let joined = step.path.join(" › ");
        for line in wrap_text(&joined, w.saturating_sub(2).max(8)) {
            let mut lb = LineBuilder::new();
            let segments: Vec<&str> = line.split(" › ").collect();
            for (i, seg) in segments.iter().enumerate() {
                if i > 0 {
                    lb.push(" › ", Style::default().fg(t.muted));
                }
                lb.push(
                    (*seg).to_string(),
                    Style::default().fg(t.pill_fg).bg(t.surface_pill),
                );
            }
            out.push(lb.finish());
        }
    }

    // 6. Fields table
    if !step.fields.is_empty() {
        out.push(LineBuilder::new().finish());
        let mut hdr = LineBuilder::new();
        hdr.push(
            "EXACT FIELDS",
            Style::default().fg(t.muted).add_modifier(Modifier::BOLD),
        );
        out.push(hdr.finish());

        let max_label_w = step
            .fields
            .iter()
            .map(|f| UnicodeWidthStr::width(f.label.as_str()))
            .max()
            .unwrap_or(10)
            .min((w / 3).max(8));

        for f in &step.fields {
            let start_line = out.len() as u16;
            let num = action_items
                .get(action_idx)
                .map(|a| a.num())
                .unwrap_or(action_idx + 1);
            let is_sel = focused_detail && app.selected_action == action_idx;
            let bg = if is_sel {
                t.surface_sel
            } else {
                ratatui::style::Color::Reset
            };

            let mut lb = LineBuilder::new();
            lb.push(
                format!("[{num}] "),
                Style::default()
                    .fg(t.accent)
                    .bg(bg)
                    .add_modifier(Modifier::BOLD),
            );
            let lbl = pad_or_truncate(&f.label, max_label_w);
            lb.push(lbl, Style::default().fg(t.muted).bg(bg));
            let val_col = lb.col;
            lb.push(" │ ", Style::default().fg(t.border_dim).bg(bg));

            let copy_btn = " [y]";
            let copy_w = UnicodeWidthStr::width(copy_btn) as u16;
            let val_avail = width.saturating_sub(lb.col + copy_w + 1).max(8) as usize;
            let val_chunks = wrap_text(&f.value, val_avail);

            let first_chunk = val_chunks.first().cloned().unwrap_or_default();
            lb.push_hit(
                first_chunk,
                Style::default()
                    .fg(t.green)
                    .bg(bg)
                    .add_modifier(Modifier::BOLD),
                HitAction::CopyText {
                    label: f.label.clone(),
                    text: f.value.clone(),
                },
            );
            lb.push_pad_to(width.saturating_sub(copy_w), ' ', Style::default().bg(bg));
            lb.push_hit(
                copy_btn,
                Style::default().fg(t.pill_fg).bg(t.surface_pill),
                HitAction::CopyText {
                    label: f.label.clone(),
                    text: f.value.clone(),
                },
            );
            out.push(lb.finish());

            for cont in val_chunks.iter().skip(1) {
                let mut clb = LineBuilder::new();
                clb.push_pad_to(val_col, ' ', Style::default().bg(bg));
                clb.push(" │ ", Style::default().fg(t.border_dim).bg(bg));
                clb.push_hit(
                    cont.clone(),
                    Style::default()
                        .fg(t.green)
                        .bg(bg)
                        .add_modifier(Modifier::BOLD),
                    HitAction::CopyText {
                        label: f.label.clone(),
                        text: f.value.clone(),
                    },
                );
                clb.push_pad_to(width, ' ', Style::default().bg(bg));
                out.push(clb.finish());
            }

            let end_line = out.len() as u16;
            app.action_line_ranges.push((start_line, end_line));
            action_idx += 1;
        }
    }

    // 7. Copyable blocks (commands / queries / code / env)
    if !step.items.is_empty() {
        for item in &step.items {
            out.push(LineBuilder::new().finish());
            let start_line = out.len() as u16;
            let num = action_items
                .get(action_idx)
                .map(|a| a.num())
                .unwrap_or(action_idx + 1);
            let is_sel = focused_detail && app.selected_action == action_idx;
            let border_color = if is_sel { t.border_focus } else { t.border_dim };
            let kind_color = match item.kind {
                CopyKind::Command => t.green,
                CopyKind::Query => t.cyan,
                CopyKind::Code => t.purple,
                CopyKind::Env => t.amber,
                CopyKind::Text => t.text,
            };

            let copy_btn = " [y Copy] ";
            let copy_w = UnicodeWidthStr::width(copy_btn) as u16;

            let mut top = LineBuilder::new();
            top.push("╭─ ", Style::default().fg(border_color));
            top.push(
                format!("[{num}] "),
                Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
            );
            top.push(
                item.kind.label(),
                Style::default().fg(kind_color).add_modifier(Modifier::BOLD),
            );
            if let Some(ref lbl) = item.label {
                let avail_lbl = width.saturating_sub(top.col + copy_w + 6);
                let shown_lbl = truncate_display(lbl, avail_lbl as usize);
                if !shown_lbl.is_empty() {
                    top.push(" · ", Style::default().fg(t.muted));
                    top.push(shown_lbl, Style::default().fg(t.text));
                }
            }
            top.push(" ", Style::default());
            let dash_end = width.saturating_sub(copy_w + 2);
            top.push_pad_to(dash_end, '─', Style::default().fg(border_color));
            top.push_hit(
                copy_btn,
                Style::default()
                    .fg(t.pill_fg)
                    .bg(t.surface_pill)
                    .add_modifier(Modifier::BOLD),
                HitAction::CopyText {
                    label: item
                        .label
                        .clone()
                        .unwrap_or_else(|| item.kind.label().to_string()),
                    text: item.content.clone(),
                },
            );
            top.push("─╮", Style::default().fg(border_color));
            out.push(top.finish());

            let inner_w = w.saturating_sub(4).max(8);
            for raw_line in item.content.lines() {
                for wrapped in wrap_text(raw_line, inner_w) {
                    let mut lb = LineBuilder::new();
                    lb.push("│ ", Style::default().fg(border_color));
                    lb.push_hit(
                        wrapped,
                        Style::default().fg(kind_color),
                        HitAction::CopyText {
                            label: item
                                .label
                                .clone()
                                .unwrap_or_else(|| item.kind.label().to_string()),
                            text: item.content.clone(),
                        },
                    );
                    lb.push_pad_to(width.saturating_sub(1), ' ', Style::default());
                    lb.push("│", Style::default().fg(border_color));
                    out.push(lb.finish());
                }
            }
            if item.content.is_empty() {
                let mut lb = LineBuilder::new();
                lb.push("│ ", Style::default().fg(border_color));
                lb.push_pad_to(width.saturating_sub(1), ' ', Style::default());
                lb.push("│", Style::default().fg(border_color));
                out.push(lb.finish());
            }

            let mut bot = LineBuilder::new();
            bot.push("╰", Style::default().fg(border_color));
            for _ in 0..width.saturating_sub(2) {
                bot.push("─", Style::default().fg(border_color));
            }
            bot.push("╯", Style::default().fg(border_color));
            out.push(bot.finish());

            let end_line = out.len() as u16;
            app.action_line_ranges.push((start_line, end_line));
            action_idx += 1;
        }
    }

    // 8. Expect check
    if let Some(ref expect) = step.expect {
        out.push(LineBuilder::new().finish());
        let prefix = "✓ Expect: ";
        let prefix_w = UnicodeWidthStr::width(prefix);
        let wrapped = wrap_text(expect, w.saturating_sub(prefix_w).max(10));
        for (idx, part) in wrapped.iter().enumerate() {
            let mut lb = LineBuilder::new();
            if idx == 0 {
                lb.push(
                    prefix,
                    Style::default().fg(t.green).add_modifier(Modifier::BOLD),
                );
            } else {
                lb.push_pad_to(prefix_w as u16, ' ', Style::default());
            }
            lb.push(part.clone(), Style::default().fg(t.green));
            out.push(lb.finish());
        }
    }

    // 9. Interactive Inputs
    if !step.inputs.is_empty() {
        out.push(LineBuilder::new().finish());
        let mut hdr = LineBuilder::new();
        hdr.push(
            "SEND BACK TO AGENT",
            Style::default().fg(t.muted).add_modifier(Modifier::BOLD),
        );
        hdr.push("  (press i or click box)", Style::default().fg(t.muted));
        out.push(hdr.finish());

        for (idx, input) in step.inputs.iter().enumerate() {
            let start_line = out.len() as u16;
            let num = action_items
                .get(action_idx)
                .map(|a| a.num())
                .unwrap_or(action_idx + 1);
            let is_sel = focused_detail && app.selected_action == action_idx;
            let editing_info = match &app.mode {
                Mode::InsertInput {
                    input_idx,
                    buffer,
                    cursor,
                    reveal,
                } if *input_idx == idx => Some((buffer.as_str(), *cursor, *reveal)),
                _ => None,
            };
            let is_editing = editing_info.is_some();

            let border_color = if is_editing {
                t.amber
            } else if is_sel {
                t.border_focus
            } else if input.has_value() {
                t.green
            } else {
                t.border_dim
            };

            let mut top = LineBuilder::new();
            top.push("╭─ ", Style::default().fg(border_color));
            top.push(
                format!("[{num}] "),
                Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
            );
            top.push(
                input.display_label().to_string(),
                Style::default().fg(t.text).add_modifier(Modifier::BOLD),
            );
            if input.secret {
                top.push(" (secret)", Style::default().fg(t.muted));
            }
            if is_editing {
                top.push(
                    "  EDITING ",
                    Style::default().fg(t.amber).add_modifier(Modifier::BOLD),
                );
            } else if input.has_value() {
                top.push("  ✓ saved ", Style::default().fg(t.green));
            }
            top.push(" ", Style::default());
            top.push_pad_to(
                width.saturating_sub(1),
                '─',
                Style::default().fg(border_color),
            );
            top.push("╮", Style::default().fg(border_color));
            out.push(top.finish());

            let mut mid = LineBuilder::new();
            mid.push("│ ", Style::default().fg(border_color));
            let field_w = w.saturating_sub(4).max(8);

            if let Some((buf, cursor, reveal)) = editing_info {
                let (before, after) =
                    render_input_with_cursor(buf, cursor, input.secret && !reveal, field_w);
                mid.push(before, Style::default().fg(t.text));
                mid.push(
                    "▏",
                    Style::default().fg(t.amber).add_modifier(Modifier::BOLD),
                );
                mid.push(after, Style::default().fg(t.text));
            } else if let Some(val) = input.value.as_deref().filter(|v| !v.is_empty()) {
                let shown = if input.secret {
                    "•".repeat(val.chars().count().clamp(8, 24))
                } else {
                    truncate_display(val, field_w)
                };
                mid.push_hit(
                    shown,
                    Style::default().fg(t.text),
                    HitAction::EditInput(idx),
                );
            } else {
                let ph = input
                    .placeholder
                    .as_deref()
                    .unwrap_or("Click or press i to enter value…");
                mid.push_hit(
                    truncate_display(ph, field_w),
                    Style::default().fg(t.muted),
                    HitAction::EditInput(idx),
                );
            }

            // Make entire row clickable for this input
            mid.push_pad_to(width.saturating_sub(1), ' ', Style::default());
            mid.hits.push(RowHit {
                x_offset: 1,
                width: width.saturating_sub(2),
                action: HitAction::EditInput(idx),
            });
            mid.push("│", Style::default().fg(border_color));
            out.push(mid.finish());

            let mut bot = LineBuilder::new();
            bot.push("╰", Style::default().fg(border_color));
            for _ in 0..width.saturating_sub(2) {
                bot.push("─", Style::default().fg(border_color));
            }
            bot.push("╯", Style::default().fg(border_color));
            out.push(bot.finish());

            let end_line = out.len() as u16;
            app.action_line_ranges.push((start_line, end_line));
            action_idx += 1;
        }
    }

    // 10. User Note & Agent Reply
    if let Some(ref note) = step.note {
        out.push(LineBuilder::new().finish());
        for (idx, part) in wrap_text(note, w.saturating_sub(12).max(10))
            .iter()
            .enumerate()
        {
            let mut lb = LineBuilder::new();
            if idx == 0 {
                lb.push(
                    "✎ Your note: ",
                    Style::default().fg(t.amber).add_modifier(Modifier::BOLD),
                );
            } else {
                lb.push_pad_to(13, ' ', Style::default());
            }
            lb.push_hit(
                part.clone(),
                Style::default().fg(t.text),
                HitAction::OpenNote,
            );
            out.push(lb.finish());
        }
    }

    if let Some(ref agent_note) = step.agent_note {
        out.push(LineBuilder::new().finish());
        for (idx, part) in wrap_text(agent_note, w.saturating_sub(10).max(10))
            .iter()
            .enumerate()
        {
            let mut lb = LineBuilder::new();
            if idx == 0 {
                lb.push(
                    "◆ Agent: ",
                    Style::default().fg(t.purple).add_modifier(Modifier::BOLD),
                );
            } else {
                lb.push_pad_to(9, ' ', Style::default());
            }
            lb.push(part.clone(), Style::default().fg(t.pill_fg));
            out.push(lb.finish());
        }
    }

    out
}

fn render_footer(frame: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme;
    if area.height == 0 || area.width == 0 {
        return;
    }

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Length(1)])
        .split(area);

    // Row 1: clickable pill action bar
    let mut r1 = LineBuilder::new();
    let is_done = app
        .current_step()
        .is_some_and(|s| s.status == StepStatus::Done);
    let done_label = if is_done {
        " ○ Reopen "
    } else {
        " ✓ Done "
    };
    r1.push_hit(
        done_label,
        Style::default()
            .fg(t.green)
            .bg(t.surface_pill)
            .add_modifier(Modifier::BOLD),
        HitAction::ToggleDone,
    );
    r1.push(" ", Style::default());
    r1.push_hit(
        " ⊘ Skip ",
        Style::default().fg(t.muted).bg(t.surface_pill),
        HitAction::ToggleSkip,
    );
    r1.push(" ", Style::default());
    r1.push_hit(
        " ! Stuck ",
        Style::default().fg(t.amber).bg(t.surface_pill),
        HitAction::OpenBlockerNote,
    );
    r1.push(" ", Style::default());
    r1.push_hit(
        " + Note ",
        Style::default().fg(t.pill_fg).bg(t.surface_pill),
        HitAction::OpenNote,
    );
    r1.push(" ", Style::default());
    let send_label = if area.width < 68 {
        " ↗ Send "
    } else {
        " ↗ Send to Agent "
    };
    let help_label = if area.width < 62 { " ? " } else { " ? Help " };
    r1.push_hit(
        send_label,
        Style::default()
            .fg(t.accent)
            .bg(t.surface_pill)
            .add_modifier(Modifier::BOLD),
        HitAction::SendHandoff,
    );
    r1.push(" ", Style::default());
    r1.push_hit(
        help_label,
        Style::default().fg(t.muted).bg(t.surface_pill),
        HitAction::ToggleHelp,
    );

    let vl1 = r1.finish();
    register_line_hits(
        &mut app.hits,
        rows[0].x,
        rows[0].y,
        rows[0].width,
        &vl1.hits,
    );
    frame.render_widget(Paragraph::new(vl1.line), rows[0]);

    // Row 2: Search prompt OR Toast OR Context hints
    let r2_line = match &app.mode {
        Mode::Search { query } => Line::from(vec![
            Span::styled(
                " / ",
                Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
            ),
            Span::styled(query.clone(), Style::default().fg(t.text)),
            Span::styled("▏", Style::default().fg(t.amber)),
            Span::styled("   Enter confirm · Esc clear", Style::default().fg(t.muted)),
        ]),
        Mode::InsertInput { .. } => Line::from(vec![
            Span::styled(
                " INSERT ",
                Style::default()
                    .fg(t.amber)
                    .bg(t.surface_pill)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                " Enter/Esc save · Tab next field · Ctrl+R reveal · Ctrl+U clear",
                Style::default().fg(t.muted),
            ),
        ]),
        _ => {
            if let Some((msg, kind)) = app.active_toast() {
                let color = match kind {
                    ToastKind::Success => t.green,
                    ToastKind::Warn => t.amber,
                    ToastKind::Error => t.red,
                    ToastKind::Info => t.cyan,
                };
                Line::from(Span::styled(
                    format!(" {msg}"),
                    Style::default().fg(color).add_modifier(Modifier::BOLD),
                ))
            } else {
                Line::from(Span::styled(
                    " j/k step · h/l focus · Space done · o open · y copy · 1-9 item · i input · S send · / search · ? help · q quit",
                    Style::default().fg(t.muted),
                ))
            }
        }
    };
    frame.render_widget(Paragraph::new(r2_line), rows[1]);
}

fn render_help_modal(frame: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme;
    let modal = centered_rect(area, 78, 17);
    frame.render_widget(Clear, modal);

    let block = Block::default()
        .title(Span::styled(
            " Keyboard & Mouse Reference ",
            Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(t.border(true));
    let inner = block.inner(modal);
    frame.render_widget(block, modal);

    let rows = [
        (
            "j / k  or  ↓ / ↑",
            "Move step (sidebar) or action item (detail)",
        ),
        (
            "h / l  or  Tab",
            "Switch focus between Steps and Detail pane",
        ),
        ("gg / G", "Jump to first / last step or item"),
        ("J / K  or  Ctrl+d/u", "Scroll detail card down / up"),
        ("Space", "Toggle current step Done and jump to next"),
        ("s / b / u", "Skip step / Mark Blocked with note / Undo"),
        ("o / y / Y", "Open URL / Copy focused item / Copy full step"),
        ("1..9", "Trigger numbered URL, field, block, or input"),
        ("i / n", "Edit input field / Edit personal note"),
        ("S (Shift+S)", "Send progress & inputs back to Claude agent"),
        (
            "/  ·  p  ·  [ / ]",
            "Filter steps · Guide picker · Prev/next guide",
        ),
        (
            "Mouse",
            "Click steps, URLs, copy, inputs, buttons; wheel scroll",
        ),
        ("Esc / ? / q", "Close this help window"),
    ];

    let mut lines: Vec<Line<'static>> = Vec::new();
    for (k, desc) in rows {
        lines.push(Line::from(vec![
            Span::styled(
                format!(" {:<21}", k),
                Style::default().fg(t.cyan).add_modifier(Modifier::BOLD),
            ),
            Span::styled(desc.to_string(), Style::default().fg(t.text)),
        ]));
    }
    lines.push(Line::default());

    let mut close_lb = LineBuilder::new();
    close_lb.push(" ", Style::default());
    close_lb.push_hit(
        " [Esc] Close ",
        Style::default()
            .fg(t.pill_fg)
            .bg(t.surface_pill)
            .add_modifier(Modifier::BOLD),
        HitAction::CloseModal,
    );
    let vl = close_lb.finish();
    let close_y = inner.y + (lines.len() as u16).min(inner.height.saturating_sub(1));
    register_line_hits(&mut app.hits, inner.x, close_y, inner.width, &vl.hits);
    lines.push(vl.line);

    frame.render_widget(Paragraph::new(lines), inner);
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

    let modal = centered_rect(area, 68, 7);
    frame.render_widget(Clear, modal);

    let title = if mark_blocked {
        " ! Mark Step Blocked (reason for agent) "
    } else {
        " ✎ Step Note "
    };
    let border_color = if mark_blocked {
        t.amber
    } else {
        t.border_focus
    };

    let block = Block::default()
        .title(Span::styled(
            title,
            Style::default()
                .fg(border_color)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border_color));
    let inner = block.inner(modal);
    frame.render_widget(block, modal);

    if inner.height == 0 || inner.width < 4 {
        return;
    }

    let field_w = inner.width.saturating_sub(2) as usize;
    let (before, after) = render_input_with_cursor(buffer, cursor, false, field_w);

    let mut lines = vec![
        Line::from(Span::styled(
            if mark_blocked {
                " Describe what blocked you (sent to Claude on Enter):"
            } else {
                " Write a note or question for this step:"
            },
            Style::default().fg(t.muted),
        )),
        Line::default(),
        Line::from(vec![
            Span::raw(" "),
            Span::styled(before, Style::default().fg(t.text)),
            Span::styled(
                "▏",
                Style::default().fg(t.amber).add_modifier(Modifier::BOLD),
            ),
            Span::styled(after, Style::default().fg(t.text)),
        ]),
        Line::default(),
        Line::from(Span::styled(
            " Enter save · Esc cancel · Ctrl+U clear",
            Style::default().fg(t.muted),
        )),
    ];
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

    let modal = centered_rect(area, 72, 16);
    frame.render_widget(Clear, modal);

    let block = Block::default()
        .title(Span::styled(
            " Switch Guide (j/k + Enter, Esc close) ",
            Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(t.border(true));
    let inner = block.inner(modal);
    frame.render_widget(block, modal);

    if guides.is_empty() {
        frame.render_widget(
            Paragraph::new(Span::styled(
                " No saved guides",
                Style::default().fg(t.muted),
            )),
            inner,
        );
        return;
    }

    let active_id = app.guide.as_ref().map(|g| g.id.as_str());
    let mut lines = Vec::new();
    for (idx, g) in guides.iter().take(inner.height as usize).enumerate() {
        let is_sel = idx == selected;
        let is_cur = active_id == Some(g.id.as_str());
        let (done, total) = g.progress();
        let marker = if is_cur { "●" } else { " " };
        let bg = if is_sel {
            t.surface_sel
        } else {
            ratatui::style::Color::Reset
        };
        let label = format!(" {marker} {}  ({done}/{total})", g.title);
        let row_y = inner.y + idx as u16;
        app.hits.push(HitRegion {
            rect: Rect::new(inner.x, row_y, inner.width, 1),
            action: HitAction::SelectPickerGuide(idx),
        });
        lines.push(Line::from(Span::styled(
            pad_or_truncate(&label, inner.width as usize),
            Style::default()
                .fg(if is_sel { t.pill_fg } else { t.text })
                .bg(bg),
        )));
    }

    frame.render_widget(Paragraph::new(lines), inner);
}

fn register_line_hits(out: &mut Vec<HitRegion>, base_x: u16, y: u16, max_w: u16, hits: &[RowHit]) {
    for h in hits {
        if h.x_offset >= max_w {
            continue;
        }
        let avail = max_w - h.x_offset;
        let w = h.width.min(avail);
        if w > 0 {
            out.push(HitRegion {
                rect: Rect::new(base_x + h.x_offset, y, w, 1),
                action: h.action.clone(),
            });
        }
    }
}

fn status_color(t: crate::ui::theme::Theme, status: StepStatus) -> ratatui::style::Color {
    match status {
        StepStatus::Pending => t.muted,
        StepStatus::Active => t.accent,
        StepStatus::Done => t.green,
        StepStatus::Skipped => t.muted,
        StepStatus::Blocked => t.amber,
    }
}

fn centered_rect(area: Rect, max_w: u16, max_h: u16) -> Rect {
    let w = max_w.min(area.width.saturating_sub(2)).max(20);
    let h = max_h.min(area.height.saturating_sub(2)).max(6);
    let x = area.x + area.width.saturating_sub(w) / 2;
    let y = area.y + area.height.saturating_sub(h) / 2;
    Rect::new(x, y, w, h)
}

fn wrap_text(text: &str, max_width: usize) -> Vec<String> {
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

fn truncate_display(s: &str, max_width: usize) -> String {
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

fn pad_or_truncate(s: &str, target_width: usize) -> String {
    let mut out = truncate_display(s, target_width);
    let w = UnicodeWidthStr::width(out.as_str());
    if w < target_width {
        out.extend(std::iter::repeat_n(' ', target_width - w));
    }
    out
}

fn render_input_with_cursor(
    buffer: &str,
    cursor_byte: usize,
    masked: bool,
    max_width: usize,
) -> (String, String) {
    let safe_byte = cursor_byte.min(buffer.len());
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::demo_guide;
    use crate::store::Store;
    use crate::ui::theme::ThemeMode;
    use crossterm::event::{
        Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
    };
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn test_app() -> (App, std::path::PathBuf) {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("stepwise-ui-{}-{nanos}", std::process::id()));
        let store = Store::with_root(dir.clone());
        let mut guide = demo_guide();
        store.save_new_or_replace(&mut guide).unwrap();
        store.set_current(&guide.id).unwrap();
        let app = App::new(store, None, ThemeMode::Auto);
        (app, dir)
    }

    #[test]
    fn wide_and_narrow_render_and_interactions() {
        let (mut app, dir) = test_app();

        // Render wide 120x36
        let backend = TestBackend::new(120, 36);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| render(f, &mut app)).unwrap();
        let buf = terminal.backend().buffer().clone();
        let content: String = buf.content().iter().map(|c| c.symbol()).collect();
        assert!(content.contains("stepwise"));
        assert!(content.contains("Configure GitHub OAuth"));
        assert!(content.contains("Register a new GitHub OAuth App"));
        assert!(content.contains("https://github.com/settings/applications/new"));

        // Verify hit regions exist for steps and footer buttons
        assert!(app
            .hits
            .iter()
            .any(|h| matches!(h.action, HitAction::SelectStep(1))));
        assert!(app
            .hits
            .iter()
            .any(|h| matches!(h.action, HitAction::ToggleDone)));
        assert!(app
            .hits
            .iter()
            .any(|h| matches!(h.action, HitAction::SendHandoff)));

        // Click step 2 (index 1) via mouse hit
        let step2_rect = app
            .hits
            .iter()
            .find(|h| matches!(h.action, HitAction::SelectStep(1)))
            .unwrap()
            .rect;
        app.handle_event(Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: step2_rect.x + 1,
            row: step2_rect.y,
            modifiers: KeyModifiers::NONE,
        }));
        assert_eq!(app.selected_step, 1);

        // Render step 2 and enter InsertInput mode via 'i'
        terminal.draw(|f| render(f, &mut app)).unwrap();
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('i'))));
        assert!(matches!(app.mode, Mode::InsertInput { input_idx: 0, .. }));

        // Paste a Client ID, Tab to secret, paste secret, press Enter
        app.handle_event(Event::Paste("Ov23liTestClientId\n".to_string()));
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Tab)));
        assert!(matches!(app.mode, Mode::InsertInput { input_idx: 1, .. }));
        app.handle_event(Event::Paste("super-secret-token".to_string()));
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Enter)));
        assert_eq!(app.mode, Mode::Normal);

        let g = app.guide.as_ref().unwrap();
        assert_eq!(
            g.steps[1].inputs[0].value.as_deref(),
            Some("Ov23liTestClientId")
        );
        assert_eq!(
            g.steps[1].inputs[1].value.as_deref(),
            Some("super-secret-token")
        );

        // Toggle done with Space and undo with u
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char(' '))));
        assert_eq!(
            app.guide.as_ref().unwrap().steps[1].status,
            StepStatus::Done
        );
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('u'))));
        assert_eq!(
            app.guide.as_ref().unwrap().steps[1].status,
            StepStatus::Pending
        );

        // Handoff with S
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('S'))));
        assert_eq!(
            app.guide
                .as_ref()
                .unwrap()
                .handoff
                .as_ref()
                .map(|h| h.sequence),
            Some(1)
        );

        // Render narrow 60x28
        let narrow_backend = TestBackend::new(60, 28);
        let mut narrow_term = Terminal::new(narrow_backend).unwrap();
        narrow_term.draw(|f| render(f, &mut app)).unwrap();

        let _ = std::fs::remove_dir_all(dir);
    }
}
