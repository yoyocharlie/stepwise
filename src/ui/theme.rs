use clap::ValueEnum;
use ratatui::style::{Color, Modifier, Style};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, ValueEnum)]
pub enum ThemeMode {
    #[default]
    Auto,
    Ansi,
}

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub border_dim: Color,
    pub border_focus: Color,
    pub accent: Color,
    pub cyan: Color,
    pub green: Color,
    pub amber: Color,
    pub red: Color,
    pub purple: Color,
    pub text: Color,
    pub muted: Color,
    pub surface_sel: Color,
    pub surface_pill: Color,
    pub surface_card: Color,
    pub pill_fg: Color,
}

impl Theme {
    pub fn from_mode(mode: ThemeMode) -> Self {
        let use_ansi = match mode {
            ThemeMode::Ansi => true,
            ThemeMode::Auto => {
                std::env::var_os("NO_COLOR").is_some()
                    || matches!(std::env::var("TERM").as_deref(), Ok("dumb"))
            }
        };

        if use_ansi {
            Self {
                border_dim: Color::DarkGray,
                border_focus: Color::Blue,
                accent: Color::Blue,
                cyan: Color::Cyan,
                green: Color::Green,
                amber: Color::Yellow,
                red: Color::Red,
                purple: Color::Magenta,
                text: Color::Reset,
                muted: Color::DarkGray,
                surface_sel: Color::DarkGray,
                surface_pill: Color::Black,
                surface_card: Color::Reset,
                pill_fg: Color::White,
            }
        } else {
            Self {
                border_dim: Color::Rgb(86, 95, 137),
                border_focus: Color::Rgb(122, 162, 247),
                accent: Color::Rgb(122, 162, 247),
                cyan: Color::Rgb(125, 207, 255),
                green: Color::Rgb(158, 206, 106),
                amber: Color::Rgb(224, 175, 104),
                red: Color::Rgb(247, 118, 142),
                purple: Color::Rgb(187, 154, 247),
                text: Color::Reset,
                muted: Color::Rgb(120, 124, 153),
                surface_sel: Color::Rgb(41, 46, 66),
                surface_pill: Color::Rgb(36, 40, 59),
                surface_card: Color::Rgb(30, 34, 50),
                pill_fg: Color::Rgb(192, 202, 245),
            }
        }
    }

    pub fn border(&self, focused: bool) -> Style {
        Style::default().fg(if focused {
            self.border_focus
        } else {
            self.border_dim
        })
    }

    pub fn title(&self, focused: bool) -> Style {
        Style::default()
            .fg(if focused { self.accent } else { self.muted })
            .add_modifier(Modifier::BOLD)
    }
}
