use crate::demo::demo_guide;
use crate::model::{utc_now_iso, CommandResult, Guide, OledRole};
use crate::store::Store;
use crate::ui::app::{App, HwMode, Mode};
use crate::ui::render::render;
use crate::ui::runner::CommandRunner;
use crate::ui::theme::ThemeMode;
use crossterm::event::{Event, KeyCode, KeyEvent};
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};
use ratatui::Terminal;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use unicode_width::UnicodeWidthStr;

fn color_to_css(color: Color, default_css: &str) -> String {
    match color {
        Color::Rgb(r, g, b) => format!("rgb({r},{g},{b})"),
        Color::Reset => default_css.to_string(),
        Color::Black => "#10110f".to_string(),
        Color::Red => "#e04040".to_string(),
        Color::Green => "#22c55e".to_string(),
        Color::Yellow => "#eab308".to_string(),
        Color::Blue => "#3b82f6".to_string(),
        Color::Magenta => "#a855f7".to_string(),
        Color::Cyan => "#06b6d4".to_string(),
        Color::Gray => "#a3a3a3".to_string(),
        Color::DarkGray => "#666666".to_string(),
        Color::LightRed => "#f87171".to_string(),
        Color::LightGreen => "#4ade80".to_string(),
        Color::LightYellow => "#fde047".to_string(),
        Color::LightBlue => "#60a5fa".to_string(),
        Color::LightMagenta => "#c084fc".to_string(),
        Color::LightCyan => "#22d3ee".to_string(),
        Color::White => "#f5f5f5".to_string(),
        Color::Indexed(n) => format!("rgb({n},{n},{n})"),
    }
}

fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

fn block_cell_gradient(sym: &str, fg: &str, bg: &str) -> Option<String> {
    // Match real terminal emulators (iTerm2, Ghostty, Kitty, WezTerm, Alacritty),
    // which draw Unicode block elements flush across 100% of the cell box with zero gaps.
    let css = match sym {
        "█" => format!("background:{fg};"),
        "▀" => format!("background:linear-gradient(to bottom,{fg} 50%,{bg} 50%);"),
        "▄" => format!("background:linear-gradient(to bottom,{bg} 50%,{fg} 50%);"),
        "▁" => format!("background:linear-gradient(to bottom,{bg} 86%,{fg} 86%);"),
        "▔" => format!("background:linear-gradient(to bottom,{fg} 14%,{bg} 14%);"),
        "▌" => format!("background:linear-gradient(to right,{fg} 50%,{bg} 50%);"),
        "▐" => format!("background:linear-gradient(to right,{bg} 50%,{fg} 50%);"),
        "▏" => format!("background:linear-gradient(to right,{fg} 16%,{bg} 16%);"),
        "▎" => format!("background:linear-gradient(to right,{fg} 28%,{bg} 28%);"),
        "▘" => format!(
            "background:linear-gradient(to right,{fg} 50%,transparent 50%) top/100% 50% no-repeat,{bg};"
        ),
        "▝" => format!(
            "background:linear-gradient(to right,transparent 50%,{fg} 50%) top/100% 50% no-repeat,{bg};"
        ),
        "▖" => format!(
            "background:linear-gradient(to right,{fg} 50%,transparent 50%) bottom/100% 50% no-repeat,{bg};"
        ),
        "▗" => format!(
            "background:linear-gradient(to right,transparent 50%,{fg} 50%) bottom/100% 50% no-repeat,{bg};"
        ),
        _ => return None,
    };
    Some(css)
}

pub fn buffer_to_html(buf: &Buffer, title: &str, subtitle: &str) -> String {
    let area = buf.area;
    let mut rows_html = String::new();

    for y in area.y..area.y + area.height {
        rows_html.push_str("<div class=\"row\">");
        let mut x = area.x;
        let mut cur_style: Option<(String, String, bool, bool)> = None;
        let mut cur_text = String::new();

        let flush = |out: &mut String,
                     style_opt: &mut Option<(String, String, bool, bool)>,
                     text: &mut String| {
            if let Some((fg, bg, bold, dim)) = style_opt.take() {
                if !text.is_empty() {
                    let w_ch = text.len();
                    let mut css = format!("color:{fg};background:{bg};width:{w_ch}ch;");
                    if bold {
                        css.push_str("font-weight:700;");
                    }
                    if dim {
                        css.push_str("opacity:0.65;");
                    }
                    out.push_str(&format!(
                        "<span style=\"{css}\">{}</span>",
                        escape_html(text)
                    ));
                    text.clear();
                }
            }
        };

        while x < area.x + area.width {
            let cell = &buf[(x, y)];
            let sym = if cell.symbol().is_empty() {
                " "
            } else {
                cell.symbol()
            };
            let reversed = cell.modifier.contains(Modifier::REVERSED);
            let bold = cell.modifier.contains(Modifier::BOLD);
            let dim = cell.modifier.contains(Modifier::DIM);

            let (fg_c, bg_c) = if reversed {
                (cell.bg, cell.fg)
            } else {
                (cell.fg, cell.bg)
            };
            let fg = color_to_css(fg_c, "#f0f2ec");
            let bg = color_to_css(bg_c, "#10110f");
            let step = UnicodeWidthStr::width(sym).max(1) as u16;

            if let Some(block_css) = block_cell_gradient(sym, &fg, &bg) {
                flush(&mut rows_html, &mut cur_style, &mut cur_text);
                rows_html.push_str(&format!(
                    "<span class=\"cell\" style=\"{block_css}\"> </span>"
                ));
            } else if !sym.is_ascii() {
                flush(&mut rows_html, &mut cur_style, &mut cur_text);
                let mut css = format!("color:{fg};background:{bg};width:{step}ch;");
                if bold {
                    css.push_str("font-weight:700;");
                }
                if dim {
                    css.push_str("opacity:0.65;");
                }
                rows_html.push_str(&format!(
                    "<span class=\"cell\" style=\"{css}\">{}</span>",
                    escape_html(sym)
                ));
            } else {
                let key = (fg, bg, bold, dim);
                if cur_style.as_ref() != Some(&key) {
                    flush(&mut rows_html, &mut cur_style, &mut cur_text);
                    cur_style = Some(key);
                }
                cur_text.push_str(sym);
            }

            x = x.saturating_add(step);
        }
        flush(&mut rows_html, &mut cur_style, &mut cur_text);
        rows_html.push_str("</div>");
    }

    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8" />
<meta name="viewport" content="width=device-width, initial-scale=1.0" />
<title>{title}</title>
<style>
  body {{
    margin: 0;
    padding: 24px;
    background: #0d0e0d;
    color: #d4d6cf;
    font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
  }}
  .meta {{
    max-width: fit-content;
    margin: 0 auto 14px auto;
  }}
  .meta h1 {{
    margin: 0 0 4px 0;
    font-size: 16px;
    font-weight: 600;
    color: #f3f4ef;
  }}
  .meta p {{
    margin: 0;
    font-size: 12px;
    color: #8f948a;
  }}
  .frame {{
    display: inline-block;
    border-radius: 10px;
    overflow: hidden;
    border: 1px solid #2b2e29;
    box-shadow: 0 18px 48px rgba(0, 0, 0, 0.55);
  }}
  .screen {{
    display: flex;
    flex-direction: column;
    font-family: ui-monospace, "JetBrains Mono", "SF Mono", "Fira Code", Menlo, Consolas, "DejaVu Sans Mono", monospace;
    font-size: 13px;
    line-height: 1.3;
    font-variant-ligatures: none;
    background: #10110f;
  }}
  .row {{
    white-space: pre;
    height: 1.3em;
    line-height: 1.3em;
    overflow: hidden;
    display: flex;
    align-items: stretch;
  }}
  .row span {{
    display: inline-block;
    height: 100%;
    vertical-align: top;
    flex-shrink: 0;
  }}
  .row span.cell {{
    width: 1ch;
    text-align: center;
    overflow: hidden;
  }}
  .wrap {{
    text-align: center;
  }}
</style>
</head>
<body>
  <div class="meta">
    <h1>{title}</h1>
    <p>{subtitle} — {w}×{h}</p>
  </div>
  <div class="wrap">
    <div class="frame">
      <div class="screen">{rows_html}</div>
    </div>
  </div>
</body>
</html>
"#,
        title = escape_html(title),
        subtitle = escape_html(subtitle),
        w = area.width,
        h = area.height,
        rows_html = rows_html,
    )
}

fn temp_snapshot_store(tag: &str) -> (Store, PathBuf) {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "stepwise-snap-{tag}-{}-{nanos}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    (Store::with_root(dir.clone()), dir)
}

fn draw_to_buffer(app: &mut App, w: u16, h: u16) -> Buffer {
    let backend = TestBackend::new(w, h);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|f| render(f, app)).unwrap();
    terminal.backend().buffer().clone()
}

fn buffer_text(buf: &Buffer) -> String {
    buf.content().iter().map(|c| c.symbol()).collect()
}

fn write_snapshot_gallery(dir: &Path, entries: &[(&str, &str, &str, String)]) {
    fs::create_dir_all(dir).unwrap();
    let mut cards = String::new();
    for (file, title, subtitle, html) in entries {
        fs::write(dir.join(file), html).unwrap();
        cards.push_str(&format!(
            r#"<div class="card">
  <div class="card-hdr">
    <strong>{title}</strong>
    <span>{subtitle}</span>
    <a href="{file}" target="_blank">Open full ↗</a>
  </div>
  <iframe src="{file}" loading="lazy"></iframe>
</div>
"#,
            title = escape_html(title),
            subtitle = escape_html(subtitle),
            file = escape_html(file),
        ));
    }

    let index_html = format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8" />
<title>stepwise — Hardware Deck Visual Snapshot Gallery</title>
<style>
  body {{ margin: 0; padding: 28px; background: #0c0d0c; color: #e5e7e1; font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif; }}
  h1 {{ margin: 0 0 6px 0; font-size: 20px; }}
  .lead {{ margin: 0 0 24px 0; font-size: 13px; color: #91978c; }}
  .grid {{ display: flex; flex-direction: column; gap: 28px; max-width: 1560px; margin: 0 auto; }}
  .card {{ background: #141613; border: 1px solid #2b2e29; border-radius: 12px; overflow: hidden; }}
  .card-hdr {{ display: flex; justify-content: space-between; align-items: center; gap: 12px; padding: 12px 16px; border-bottom: 1px solid #262924; font-size: 13px; }}
  .card-hdr span {{ color: #8c9288; flex: 1; }}
  .card-hdr a {{ color: #ff551a; text-decoration: none; font-weight: 600; }}
  iframe {{ width: 100%; height: 680px; border: 0; background: #0d0e0d; }}
</style>
</head>
<body>
  <div class="grid">
    <div>
      <h1>stepwise — Tactile Field Deck &amp; Recessed OLED</h1>
      <p class="lead">8 canonical QA visual snapshots rendered straight from ratatui TestBackend buffers.</p>
    </div>
    {cards}
  </div>
</body>
</html>
"#
    );
    fs::write(dir.join("index.html"), index_html).unwrap();
}

#[test]
fn generate_visual_snapshots() {
    let mut outputs: Vec<(&str, &str, &str, String)> = Vec::new();
    let mut temp_dirs: Vec<PathBuf> = Vec::new();

    // 1. 01_chalk_coop_ch1.html (120x36, Field Chalk, CO-OP, CH 01 with 2-col pads, 1 copied)
    {
        let (store, dir) = temp_snapshot_store("01");
        temp_dirs.push(dir);
        let mut g = demo_guide();
        store.save_new_or_replace(&mut g).unwrap();
        store.set_current(&g.id).unwrap();
        let mut app = App::new(store, None, Some(ThemeMode::Chalk));
        app.hw_mode = HwMode::Coop;
        app.started_at = Instant::now() - Duration::from_secs(261); // 04:21
        app.copied_values.insert((
            "register-app".to_string(),
            "http://localhost:3000".to_string(),
        ));
        let buf = draw_to_buffer(&mut app, 120, 36);
        let txt = buffer_text(&buf);
        assert!(txt.contains("stepwise"));
        assert!(txt.contains("1/3 copied"));
        assert!(txt.contains("Application name"));
        assert!(txt.contains("Homepage URL"));
        assert!(txt.contains("Authorization callback URL"));
        assert!(txt.contains("Expected"));
        outputs.push((
            "01_chalk_coop_ch1.html",
            "01 — Field Chalk · CO-OP · CH 01",
            "120×36 · 2-column pads, 1/3 copied, block-art stopwatch & OLED Co-Pilot",
            buffer_to_html(
                &buf,
                "01 — Field Chalk · CO-OP · CH 01",
                "120×36 · Tactile 2-column pads, 1/3 copied",
            ),
        ));
    }

    // 2. 02_chalk_coop_ch2_confirm.html (120x36, Field Chalk, CO-OP, CH 02 inputs + inline OLED ConfirmHandoff)
    {
        let (store, dir) = temp_snapshot_store("02");
        temp_dirs.push(dir);
        let mut g = demo_guide();
        g.steps[1].inputs[0].value = Some("Ov23liK8mP9qXz4r2T1v".to_string());
        g.steps[1].inputs[1].value = Some("ghs_superSecretToken9876".to_string());
        store.save_new_or_replace(&mut g).unwrap();
        store.set_current(&g.id).unwrap();
        let mut app = App::new(store, None, Some(ThemeMode::Chalk));
        app.hw_mode = HwMode::Coop;
        app.selected_step = 1;
        app.started_at = Instant::now() - Duration::from_secs(315);
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('S'))));
        assert!(matches!(app.mode, Mode::ConfirmHandoff(_)));

        let buf = draw_to_buffer(&mut app, 120, 36);
        let txt = buffer_text(&buf);
        assert!(txt.contains("Confirm handoff to Claude"));
        assert!(txt.contains("Ov23liK8mP9qXz4r2T1v"));
        assert!(!txt.contains("ghs_superSecretToken9876"));
        assert!(txt.contains("••••••••••••"));
        outputs.push((
            "02_chalk_coop_ch2_confirm.html",
            "02 — Field Chalk · CO-OP · CH 02 Confirm Handoff",
            "120×36 · Captured credentials + masked inline OLED ConfirmHandoff tray",
            buffer_to_html(
                &buf,
                "02 — Field Chalk · CO-OP · CH 02 Confirm Handoff",
                "120×36 · Masked secrets in inline OLED confirmation tray",
            ),
        ));
    }

    // 3. 03_chalk_coop_ch3_fault.html (120x36, Field Chalk, CO-OP, CH 03 Fault LED + OLED fault + Ask Claude to fix)
    {
        let (store, dir) = temp_snapshot_store("03");
        temp_dirs.push(dir);
        let mut g = demo_guide();
        store.save_new_or_replace(&mut g).unwrap();
        store.set_current(&g.id).unwrap();
        let runner = CommandRunner::with_executor(Arc::new(|cmd, _, _, _| {
            (
                CommandResult {
                    command: cmd.to_string(),
                    exit_code: 1,
                    stdout: String::new(),
                    stderr: "ERROR: relation \"auth_sessions\" does not exist\nHINT: run npx prisma migrate dev first".to_string(),
                    duration_ms: 14,
                    ran_at: utc_now_iso(),
                },
                false,
            )
        }));
        let mut app = App::with_runner(store, None, Some(ThemeMode::Chalk), runner);
        app.hw_mode = HwMode::Deck;
        app.selected_step = 2;
        app.started_at = Instant::now() - Duration::from_secs(428);
        app.handle_event(Event::Key(KeyEvent::from(KeyCode::Char('v'))));
        let deadline = Instant::now() + Duration::from_secs(2);
        while app.runner.is_running() && Instant::now() < deadline {
            app.drain_runner_events();
            std::thread::sleep(Duration::from_millis(10));
        }
        app.drain_runner_events();
        assert_eq!(app.hw_mode, HwMode::Coop);

        let buf = draw_to_buffer(&mut app, 120, 36);
        let txt = buffer_text(&buf);
        assert!(txt.contains("FAULT"));
        assert!(txt.contains("Ask Claude to fix"));
        assert!(txt.contains("auth_sessions"));
        outputs.push((
            "03_chalk_coop_ch3_fault.html",
            "03 — Field Chalk · CO-OP · CH 03 Fault Telemetry",
            "120×36 · Failing verify lights Fault LED, OLED fault card & Ask Claude to fix",
            buffer_to_html(
                &buf,
                "03 — Field Chalk · CO-OP · CH 03 Fault Telemetry",
                "120×36 · Fault LED + OLED auto-diagnosis",
            ),
        ));
    }

    // 4. 04_carbon_coop_ch1.html (120x36, Synth Carbon, CO-OP, CH 01)
    {
        let (store, dir) = temp_snapshot_store("04");
        temp_dirs.push(dir);
        let mut g = demo_guide();
        store.save_new_or_replace(&mut g).unwrap();
        store.set_current(&g.id).unwrap();
        let mut app = App::new(store, None, Some(ThemeMode::Carbon));
        app.hw_mode = HwMode::Coop;
        app.started_at = Instant::now() - Duration::from_secs(94);
        let buf = draw_to_buffer(&mut app, 120, 36);
        let txt = buffer_text(&buf);
        assert!(txt.contains("Carbon"));
        assert!(txt.contains("Register a new GitHub OAuth App"));
        outputs.push((
            "04_carbon_coop_ch1.html",
            "04 — Synth Carbon · CO-OP · CH 01",
            "120×36 · Dark hardware faceplate with recessed black OLED",
            buffer_to_html(
                &buf,
                "04 — Synth Carbon · CO-OP · CH 01",
                "120×36 · Synth Carbon dark faceplate",
            ),
        ));
    }

    // 5. 05_phosphor_oled_full.html (120x36, Radar Phosphor, OLED mode)
    {
        let (store, dir) = temp_snapshot_store("05");
        temp_dirs.push(dir);
        let mut g = demo_guide();
        g.push_message(
            OledRole::User,
            Some("register-app".to_string()),
            "Switch callback URLs to port 3001",
        );
        g.push_message(
            OledRole::Claude,
            Some("register-app".to_string()),
            "Updated Homepage URL and Authorization callback URL on step 01 to localhost:3001.",
        );
        store.save_new_or_replace(&mut g).unwrap();
        store.set_current(&g.id).unwrap();
        let mut app = App::new(store, None, Some(ThemeMode::Phosphor));
        app.hw_mode = HwMode::Oled;
        app.started_at = Instant::now() - Duration::from_secs(182);
        let buf = draw_to_buffer(&mut app, 120, 36);
        let txt = buffer_text(&buf);
        assert!(txt.contains("Phosphor"));
        assert!(txt.contains("Switch callback URLs to port 3001"));
        assert!(txt.contains("Shift+Tab  Split"));
        outputs.push((
            "05_phosphor_oled_full.html",
            "05 — Radar Phosphor · Full OLED",
            "120×36 · Radar Phosphor faceplate in full OLED Co-Pilot mode",
            buffer_to_html(
                &buf,
                "05 — Radar Phosphor · Full OLED",
                "120×36 · Radar Phosphor full OLED screen",
            ),
        ));
    }

    // 6. 06_chalk_deck_narrow.html (72x26, Field Chalk, Narrow layout, DECK mode)
    {
        let (store, dir) = temp_snapshot_store("06");
        temp_dirs.push(dir);
        let mut g = demo_guide();
        store.save_new_or_replace(&mut g).unwrap();
        store.set_current(&g.id).unwrap();
        let mut app = App::new(store, None, Some(ThemeMode::Chalk));
        app.hw_mode = HwMode::Deck;
        app.started_at = Instant::now() - Duration::from_secs(65);
        let buf = draw_to_buffer(&mut app, 72, 26);
        let txt = buffer_text(&buf);
        assert!(txt.contains("Open OLED"));
        assert!(txt.contains("Register a new GitHub OAuth App"));
        outputs.push((
            "06_chalk_deck_narrow.html",
            "06 — Field Chalk · Narrow DECK Mode",
            "72×26 · Horizontal channel rack + full-width pads + collapsed OLED ticker",
            buffer_to_html(
                &buf,
                "06 — Field Chalk · Narrow DECK Mode",
                "72×26 · Narrow horizontal rack & DECK ticker",
            ),
        ));
    }

    // 7. 07_chalk_empty_standby.html (110x32, Field Chalk, Empty standby OLED)
    {
        let (store, dir) = temp_snapshot_store("07");
        temp_dirs.push(dir);
        let mut app = App::new(store, None, Some(ThemeMode::Chalk));
        let buf = draw_to_buffer(&mut app, 110, 32);
        let txt = buffer_text(&buf);
        assert!(txt.contains("Standby"));
        assert!(txt.contains("Load demo guide"));
        outputs.push((
            "07_chalk_empty_standby.html",
            "07 — Field Chalk · Empty Standby",
            "110×32 · Centered recessed OLED standby bay with raised keycaps",
            buffer_to_html(
                &buf,
                "07 — Field Chalk · Empty Standby",
                "110×32 · Recessed OLED standby screen",
            ),
        ));
    }

    // 8. 08_phosphor_widescreen_git.html (170x46, Radar Phosphor, real-world Git guide on widescreen)
    {
        let (store, dir) = temp_snapshot_store("08");
        temp_dirs.push(dir);
        let mut g: Guide = serde_json::from_str(
            r#"{
                "id": "init-git-github",
                "title": "Init Git repo & push to GitHub",
                "summary": "Initialize a local git repository on main, commit files, create the remote repo on GitHub, and push.",
                "cwd": "/Users/michellepixler/repos/stepwise-test",
                "steps": [
                    {
                        "id": "init-repo",
                        "title": "Initialize local git repo",
                        "action": "Run the command below to initialize git on branch main inside your workspace directory, then run Verify.",
                        "items": [
                            {
                                "kind": "command",
                                "label": "Init repo",
                                "content": "cd /Users/michellepixler/repos/stepwise-test && git init -b main"
                            }
                        ],
                        "verify": "git -C /Users/michellepixler/repos/stepwise-test rev-parse --is-inside-work-tree",
                        "expect": "Git outputs true and creates a fresh .git directory targeting branch main."
                    },
                    {
                        "id": "initial-commit",
                        "title": "Stage files & create initial commit",
                        "action": "Stage all tracked project files and record your first commit.",
                        "items": [
                            {
                                "kind": "command",
                                "label": "Initial commit",
                                "content": "cd /Users/michellepixler/repos/stepwise-test && git add . && git commit -m \"Initial commit\""
                            }
                        ]
                    },
                    {
                        "id": "create-remote",
                        "title": "Create GitHub repository",
                        "action": "Open GitHub to create an empty repository without README or license.",
                        "urls": [
                            {
                                "label": "New GitHub Repository",
                                "url": "https://github.com/new"
                            }
                        ]
                    },
                    {
                        "id": "push-main",
                        "title": "Add origin & push main",
                        "action": "Connect your local branch to the remote origin and push main.",
                        "items": [
                            {
                                "kind": "command",
                                "label": "Push main",
                                "content": "git push -u origin main"
                            }
                        ]
                    }
                ]
            }"#,
        )
        .unwrap();
        g.push_message(
            OledRole::Claude,
            Some("init-repo".to_string()),
            "Ready to initialize /Users/michellepixler/repos/stepwise-test on branch main. Press x to run Init repo or v to verify.",
        );
        store.save_new_or_replace(&mut g).unwrap();
        store.set_current(&g.id).unwrap();

        let mut app = App::new(store, None, Some(ThemeMode::Phosphor));
        app.hw_mode = HwMode::Coop;
        app.started_at = Instant::now() - Duration::from_secs(15); // 00:15
        let buf = draw_to_buffer(&mut app, 170, 46);
        let txt = buffer_text(&buf);
        assert!(txt.contains("◆ stepwise"));
        assert!(txt.contains("Init Git repo & push to GitHub"));
        assert!(txt.contains("CH 01"));
        assert!(txt.contains("Initialize local git repo"));
        assert!(txt.contains("Init repo"));
        assert!(txt.contains("Verify"));
        assert!(txt.contains("Expected"));
        assert!(txt.contains("Phosphor"));
        outputs.push((
            "08_phosphor_widescreen_git.html",
            "08 — Radar Phosphor · Widescreen Real-World Git Guide",
            "170×46 · 34-col Patchbay, 112-col capped framed Deck cards, high-contrast Radar Phosphor",
            buffer_to_html(
                &buf,
                "08 — Radar Phosphor · Widescreen Real-World Git Guide",
                "170×46 · Real-world iTerm2 widescreen comparison",
            ),
        ));
    }

    if std::env::var_os("STEPWISE_WRITE_SNAPSHOTS").as_deref() == Some(OsStr::new("1")) {
        let out_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/ui-snapshots");
        write_snapshot_gallery(&out_dir, &outputs);
    }

    for dir in temp_dirs {
        let _ = fs::remove_dir_all(dir);
    }
}
