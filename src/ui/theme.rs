use clap::ValueEnum;
use ratatui::style::{Color, Modifier, Style};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, ValueEnum)]
pub enum ThemeMode {
    #[default]
    Auto,
    Tokyo,
    Catppuccin,
    Rose,
    Nord,
    Mono,
    Ansi,
}

impl ThemeMode {
    pub fn resolve(cli_opt: Option<ThemeMode>, saved_name: Option<&str>) -> Self {
        if let Some(explicit) = cli_opt {
            if explicit != ThemeMode::Auto {
                return explicit;
            }
        }
        if std::env::var_os("NO_COLOR").is_some()
            || matches!(std::env::var("TERM").as_deref(), Ok("dumb"))
        {
            return ThemeMode::Ansi;
        }
        if let Some(name) = saved_name {
            if let Some(parsed) = Self::from_name(name) {
                return parsed;
            }
        }
        ThemeMode::Tokyo
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(ThemeMode::Auto),
            "tokyo" | "tokyonight" | "tokyo-night" => Some(ThemeMode::Tokyo),
            "catppuccin" | "mocha" | "cat" => Some(ThemeMode::Catppuccin),
            "rose" | "rose-pine" | "rosepine" => Some(ThemeMode::Rose),
            "nord" => Some(ThemeMode::Nord),
            "mono" | "minimal" => Some(ThemeMode::Mono),
            "ansi" | "16" => Some(ThemeMode::Ansi),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            ThemeMode::Auto | ThemeMode::Tokyo => "tokyo",
            ThemeMode::Catppuccin => "catppuccin",
            ThemeMode::Rose => "rose",
            ThemeMode::Nord => "nord",
            ThemeMode::Mono => "mono",
            ThemeMode::Ansi => "ansi",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            ThemeMode::Auto | ThemeMode::Tokyo => "Tokyo",
            ThemeMode::Catppuccin => "Catppuccin",
            ThemeMode::Rose => "Rosé Pine",
            ThemeMode::Nord => "Nord",
            ThemeMode::Mono => "Mono",
            ThemeMode::Ansi => "ANSI",
        }
    }

    pub fn next(self) -> Self {
        match self {
            ThemeMode::Auto | ThemeMode::Tokyo => ThemeMode::Catppuccin,
            ThemeMode::Catppuccin => ThemeMode::Rose,
            ThemeMode::Rose => ThemeMode::Nord,
            ThemeMode::Nord => ThemeMode::Mono,
            ThemeMode::Mono => ThemeMode::Ansi,
            ThemeMode::Ansi => ThemeMode::Tokyo,
        }
    }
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
    pub surface_hover: Color,
    pub surface_pill: Color,
    pub surface_card: Color,
    pub pill_fg: Color,
}

impl Theme {
    pub fn from_mode(mode: ThemeMode) -> Self {
        let resolved = if mode == ThemeMode::Auto {
            ThemeMode::resolve(None, None)
        } else {
            mode
        };

        match resolved {
            ThemeMode::Ansi => Self {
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
                surface_hover: Color::DarkGray,
                surface_pill: Color::Black,
                surface_card: Color::Reset,
                pill_fg: Color::White,
            },
            ThemeMode::Catppuccin => Self {
                border_dim: Color::Rgb(88, 91, 112),
                border_focus: Color::Rgb(180, 190, 254),
                accent: Color::Rgb(180, 190, 254),
                cyan: Color::Rgb(137, 220, 235),
                green: Color::Rgb(166, 227, 161),
                amber: Color::Rgb(249, 226, 175),
                red: Color::Rgb(243, 139, 168),
                purple: Color::Rgb(203, 166, 247),
                text: Color::Reset,
                muted: Color::Rgb(147, 153, 178),
                surface_sel: Color::Rgb(49, 50, 68),
                surface_hover: Color::Rgb(69, 71, 90),
                surface_pill: Color::Rgb(42, 43, 60),
                surface_card: Color::Rgb(30, 30, 46),
                pill_fg: Color::Rgb(205, 214, 244),
            },
            ThemeMode::Rose => Self {
                border_dim: Color::Rgb(110, 106, 134),
                border_focus: Color::Rgb(196, 167, 231),
                accent: Color::Rgb(235, 188, 186),
                cyan: Color::Rgb(156, 207, 216),
                green: Color::Rgb(156, 207, 216),
                amber: Color::Rgb(246, 193, 119),
                red: Color::Rgb(235, 111, 146),
                purple: Color::Rgb(196, 167, 231),
                text: Color::Reset,
                muted: Color::Rgb(144, 140, 170),
                surface_sel: Color::Rgb(42, 39, 63),
                surface_hover: Color::Rgb(57, 53, 82),
                surface_pill: Color::Rgb(38, 35, 58),
                surface_card: Color::Rgb(31, 29, 46),
                pill_fg: Color::Rgb(224, 222, 244),
            },
            ThemeMode::Nord => Self {
                border_dim: Color::Rgb(76, 86, 106),
                border_focus: Color::Rgb(136, 192, 208),
                accent: Color::Rgb(129, 161, 193),
                cyan: Color::Rgb(136, 192, 208),
                green: Color::Rgb(163, 190, 140),
                amber: Color::Rgb(235, 203, 139),
                red: Color::Rgb(191, 97, 106),
                purple: Color::Rgb(180, 142, 173),
                text: Color::Reset,
                muted: Color::Rgb(129, 140, 160),
                surface_sel: Color::Rgb(59, 66, 82),
                surface_hover: Color::Rgb(67, 76, 94),
                surface_pill: Color::Rgb(46, 52, 64),
                surface_card: Color::Rgb(41, 46, 57),
                pill_fg: Color::Rgb(229, 233, 240),
            },
            ThemeMode::Mono => Self {
                border_dim: Color::Rgb(90, 90, 96),
                border_focus: Color::Rgb(220, 220, 228),
                accent: Color::Rgb(220, 220, 228),
                cyan: Color::Rgb(190, 205, 220),
                green: Color::Rgb(175, 215, 175),
                amber: Color::Rgb(225, 205, 155),
                red: Color::Rgb(225, 145, 155),
                purple: Color::Rgb(200, 190, 225),
                text: Color::Reset,
                muted: Color::Rgb(130, 130, 138),
                surface_sel: Color::Rgb(48, 48, 54),
                surface_hover: Color::Rgb(62, 62, 70),
                surface_pill: Color::Rgb(38, 38, 44),
                surface_card: Color::Rgb(30, 30, 34),
                pill_fg: Color::Rgb(235, 235, 240),
            },
            ThemeMode::Auto | ThemeMode::Tokyo => Self {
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
                surface_hover: Color::Rgb(54, 60, 86),
                surface_pill: Color::Rgb(36, 40, 59),
                surface_card: Color::Rgb(30, 34, 50),
                pill_fg: Color::Rgb(192, 202, 245),
            },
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

    pub fn progress_color(&self, pct: usize) -> Color {
        if pct >= 100 {
            self.green
        } else if pct >= 50 {
            self.cyan
        } else {
            self.accent
        }
    }
}
