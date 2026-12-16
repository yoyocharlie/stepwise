use clap::ValueEnum;
use ratatui::style::{Color, Modifier, Style};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, ValueEnum)]
pub enum ThemeMode {
    #[default]
    Auto,
    #[value(aliases = ["field-chalk", "field", "light"])]
    Chalk,
    #[value(aliases = [
        "synth-carbon",
        "synth",
        "dark",
        "tokyo",
        "tokyonight",
        "tokyo-night",
        "catppuccin",
        "mocha",
        "rose",
        "rose-pine",
        "mono"
    ])]
    Carbon,
    #[value(aliases = ["radar", "radar-phosphor", "nord"])]
    Phosphor,
    #[value(alias = "16")]
    Ansi,
}

impl ThemeMode {
    pub fn resolve(cli_opt: Option<ThemeMode>, saved_name: Option<&str>) -> Self {
        let no_color = std::env::var_os("NO_COLOR").is_some();
        let term_dumb = matches!(std::env::var("TERM").as_deref(), Ok("dumb"));
        Self::resolve_with_env(cli_opt, saved_name, no_color, term_dumb)
    }

    pub fn resolve_with_env(
        cli_opt: Option<ThemeMode>,
        saved_name: Option<&str>,
        no_color: bool,
        term_dumb: bool,
    ) -> Self {
        if let Some(explicit) = cli_opt {
            if explicit != ThemeMode::Auto {
                return explicit;
            }
        }
        if no_color || term_dumb {
            return ThemeMode::Ansi;
        }
        if let Some(name) = saved_name {
            if let Some(parsed) = Self::from_name(name) {
                if parsed != ThemeMode::Auto {
                    return parsed;
                }
            }
        }
        ThemeMode::Chalk
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(ThemeMode::Auto),
            "chalk" | "field-chalk" | "field" | "light" => Some(ThemeMode::Chalk),
            "carbon" | "synth-carbon" | "synth" | "dark" | "tokyo" | "tokyonight"
            | "tokyo-night" | "catppuccin" | "mocha" | "cat" | "rose" | "rose-pine"
            | "rosepine" | "mono" | "minimal" => Some(ThemeMode::Carbon),
            "phosphor" | "radar" | "radar-phosphor" | "nord" => Some(ThemeMode::Phosphor),
            "ansi" | "16" => Some(ThemeMode::Ansi),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            ThemeMode::Auto | ThemeMode::Chalk => "chalk",
            ThemeMode::Carbon => "carbon",
            ThemeMode::Phosphor => "phosphor",
            ThemeMode::Ansi => "ansi",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            ThemeMode::Auto | ThemeMode::Chalk => "Field Chalk",
            ThemeMode::Carbon => "Synth Carbon",
            ThemeMode::Phosphor => "Radar Phosphor",
            ThemeMode::Ansi => "ANSI",
        }
    }

    pub fn chip_name(self) -> &'static str {
        match self {
            ThemeMode::Auto | ThemeMode::Chalk => "Chalk",
            ThemeMode::Carbon => "Carbon",
            ThemeMode::Phosphor => "Phosphor",
            ThemeMode::Ansi => "ANSI",
        }
    }

    pub fn next(self) -> Self {
        match self {
            ThemeMode::Auto | ThemeMode::Chalk => ThemeMode::Carbon,
            ThemeMode::Carbon => ThemeMode::Phosphor,
            ThemeMode::Phosphor => ThemeMode::Ansi,
            ThemeMode::Ansi => ThemeMode::Chalk,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    #[allow(dead_code)]
    pub is_light: bool,
    pub is_ansi: bool,
    pub no_color: bool,
    pub chassis: Color,
    pub chassis_dark: Color,
    pub bezel: Color,
    pub pad: Color,
    pub pad_hover: Color,
    pub pad_border: Color,
    pub pad_shadow: Color,
    pub ink: Color,
    pub ink2: Color,
    pub muted: Color,
    pub accent: Color,
    pub accent_deep: Color,
    pub accent_fg: Color,
    pub accent_oled: Color,
    pub oled_bg: Color,
    pub oled_panel: Color,
    pub oled_rule: Color,
    pub oled_ink: Color,
    pub oled_muted: Color,
    pub oled_fault_bg: Color,
    pub oled_confirm_bg: Color,
    pub led_ok: Color,
    pub led_err: Color,
    pub led_warn: Color,
    pub led_off: Color,
    pub ok_ink: Color,
    pub err_ink: Color,
    pub warn_ink: Color,
    pub led_ok_fg: Color,
    pub led_warn_fg: Color,
}

impl Theme {
    pub fn from_mode(mode: ThemeMode) -> Self {
        let no_color = std::env::var_os("NO_COLOR").is_some()
            || matches!(std::env::var("TERM").as_deref(), Ok("dumb"));
        Self::from_mode_with_no_color(mode, no_color)
    }

    pub fn from_mode_with_no_color(mode: ThemeMode, no_color: bool) -> Self {
        let resolved = if mode == ThemeMode::Auto {
            ThemeMode::resolve_with_env(None, None, no_color, false)
        } else {
            mode
        };

        match resolved {
            ThemeMode::Ansi => {
                if no_color {
                    Self {
                        is_light: false,
                        is_ansi: true,
                        no_color: true,
                        chassis: Color::Reset,
                        chassis_dark: Color::Reset,
                        bezel: Color::Reset,
                        pad: Color::Reset,
                        pad_hover: Color::Reset,
                        pad_border: Color::Reset,
                        pad_shadow: Color::Reset,
                        ink: Color::Reset,
                        ink2: Color::Reset,
                        muted: Color::Reset,
                        accent: Color::Reset,
                        accent_deep: Color::Reset,
                        accent_fg: Color::Reset,
                        accent_oled: Color::Reset,
                        oled_bg: Color::Reset,
                        oled_panel: Color::Reset,
                        oled_rule: Color::Reset,
                        oled_ink: Color::Reset,
                        oled_muted: Color::Reset,
                        oled_fault_bg: Color::Reset,
                        oled_confirm_bg: Color::Reset,
                        led_ok: Color::Reset,
                        led_err: Color::Reset,
                        led_warn: Color::Reset,
                        led_off: Color::Reset,
                        ok_ink: Color::Reset,
                        err_ink: Color::Reset,
                        warn_ink: Color::Reset,
                        led_ok_fg: Color::Reset,
                        led_warn_fg: Color::Reset,
                    }
                } else {
                    Self {
                        is_light: false,
                        is_ansi: true,
                        no_color: false,
                        chassis: Color::Reset,
                        chassis_dark: Color::Reset,
                        bezel: Color::DarkGray,
                        pad: Color::Reset,
                        pad_hover: Color::DarkGray,
                        pad_border: Color::DarkGray,
                        pad_shadow: Color::DarkGray,
                        ink: Color::Reset,
                        ink2: Color::Gray,
                        muted: Color::DarkGray,
                        accent: Color::Yellow,
                        accent_deep: Color::DarkGray,
                        accent_fg: Color::Black,
                        accent_oled: Color::Yellow,
                        oled_bg: Color::Black,
                        oled_panel: Color::Black,
                        oled_rule: Color::DarkGray,
                        oled_ink: Color::White,
                        oled_muted: Color::Gray,
                        oled_fault_bg: Color::Black,
                        oled_confirm_bg: Color::Black,
                        led_ok: Color::Green,
                        led_err: Color::Red,
                        led_warn: Color::Yellow,
                        led_off: Color::DarkGray,
                        ok_ink: Color::Green,
                        err_ink: Color::Red,
                        warn_ink: Color::Yellow,
                        led_ok_fg: Color::Black,
                        led_warn_fg: Color::Black,
                    }
                }
            }
            ThemeMode::Carbon => Self {
                is_light: false,
                is_ansi: false,
                no_color: false,
                chassis: Color::Rgb(27, 27, 25),
                chassis_dark: Color::Rgb(20, 20, 18),
                bezel: Color::Rgb(46, 46, 42),
                pad: Color::Rgb(37, 37, 34),
                pad_hover: Color::Rgb(48, 48, 44),
                pad_border: Color::Rgb(60, 60, 54),
                pad_shadow: Color::Rgb(12, 12, 11),
                ink: Color::Rgb(236, 236, 229),
                ink2: Color::Rgb(184, 184, 175),
                muted: Color::Rgb(130, 130, 122),
                accent: Color::Rgb(224, 62, 0),
                accent_deep: Color::Rgb(158, 43, 0),
                accent_fg: Color::Rgb(255, 255, 255),
                accent_oled: Color::Rgb(255, 94, 36),
                oled_bg: Color::Rgb(8, 9, 8),
                oled_panel: Color::Rgb(17, 18, 16),
                oled_rule: Color::Rgb(37, 40, 35),
                oled_ink: Color::Rgb(242, 244, 238),
                oled_muted: Color::Rgb(124, 132, 121),
                oled_fault_bg: Color::Rgb(43, 16, 16),
                oled_confirm_bg: Color::Rgb(36, 20, 11),
                led_ok: Color::Rgb(44, 224, 117),
                led_err: Color::Rgb(255, 77, 77),
                led_warn: Color::Rgb(255, 176, 32),
                led_off: Color::Rgb(71, 71, 65),
                ok_ink: Color::Rgb(44, 224, 117),
                err_ink: Color::Rgb(255, 77, 77),
                warn_ink: Color::Rgb(255, 176, 32),
                led_ok_fg: Color::Rgb(4, 26, 11),
                led_warn_fg: Color::Rgb(26, 16, 0),
            },
            ThemeMode::Phosphor => Self {
                is_light: false,
                is_ansi: false,
                no_color: false,
                chassis: Color::Rgb(20, 25, 23),
                chassis_dark: Color::Rgb(14, 19, 17),
                bezel: Color::Rgb(36, 49, 44),
                pad: Color::Rgb(27, 36, 32),
                pad_hover: Color::Rgb(36, 48, 43),
                pad_border: Color::Rgb(47, 64, 57),
                pad_shadow: Color::Rgb(7, 10, 9),
                ink: Color::Rgb(220, 239, 229),
                ink2: Color::Rgb(159, 187, 169),
                muted: Color::Rgb(110, 138, 124),
                accent: Color::Rgb(245, 158, 11),
                accent_deep: Color::Rgb(154, 96, 4),
                accent_fg: Color::Rgb(20, 14, 2),
                accent_oled: Color::Rgb(251, 191, 36),
                oled_bg: Color::Rgb(6, 10, 8),
                oled_panel: Color::Rgb(12, 20, 16),
                oled_rule: Color::Rgb(30, 49, 40),
                oled_ink: Color::Rgb(209, 250, 229),
                oled_muted: Color::Rgb(102, 143, 123),
                oled_fault_bg: Color::Rgb(43, 17, 23),
                oled_confirm_bg: Color::Rgb(36, 27, 8),
                led_ok: Color::Rgb(52, 211, 153),
                led_err: Color::Rgb(251, 113, 133),
                led_warn: Color::Rgb(251, 191, 36),
                led_off: Color::Rgb(49, 69, 60),
                ok_ink: Color::Rgb(52, 211, 153),
                err_ink: Color::Rgb(251, 113, 133),
                warn_ink: Color::Rgb(251, 191, 36),
                led_ok_fg: Color::Rgb(4, 26, 11),
                led_warn_fg: Color::Rgb(26, 16, 0),
            },
            ThemeMode::Auto | ThemeMode::Chalk => Self {
                is_light: true,
                is_ansi: false,
                no_color: false,
                chassis: Color::Rgb(229, 229, 223),
                chassis_dark: Color::Rgb(216, 216, 209),
                bezel: Color::Rgb(189, 189, 180),
                pad: Color::Rgb(244, 244, 239),
                pad_hover: Color::Rgb(255, 255, 255),
                pad_border: Color::Rgb(180, 180, 170),
                pad_shadow: Color::Rgb(158, 158, 148),
                ink: Color::Rgb(24, 24, 22),
                ink2: Color::Rgb(66, 66, 61),
                muted: Color::Rgb(99, 99, 92),
                accent: Color::Rgb(224, 62, 0),
                accent_deep: Color::Rgb(168, 45, 0),
                accent_fg: Color::Rgb(255, 255, 255),
                accent_oled: Color::Rgb(255, 85, 26),
                oled_bg: Color::Rgb(16, 17, 15),
                oled_panel: Color::Rgb(24, 26, 23),
                oled_rule: Color::Rgb(43, 46, 41),
                oled_ink: Color::Rgb(240, 242, 236),
                oled_muted: Color::Rgb(138, 146, 135),
                oled_fault_bg: Color::Rgb(43, 18, 18),
                oled_confirm_bg: Color::Rgb(36, 22, 13),
                led_ok: Color::Rgb(34, 211, 102),
                led_err: Color::Rgb(255, 66, 66),
                led_warn: Color::Rgb(255, 168, 26),
                led_off: Color::Rgb(158, 158, 148),
                ok_ink: Color::Rgb(17, 122, 59),
                err_ink: Color::Rgb(196, 30, 30),
                warn_ink: Color::Rgb(154, 85, 0),
                led_ok_fg: Color::Rgb(4, 26, 11),
                led_warn_fg: Color::Rgb(26, 16, 0),
            },
        }
    }

    pub fn accent_keycap(&self) -> Style {
        if self.no_color {
            Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD)
        } else {
            Style::default()
                .fg(self.accent_fg)
                .bg(self.accent)
                .add_modifier(Modifier::BOLD)
        }
    }

    pub fn inv_badge(&self) -> Style {
        if self.is_ansi {
            Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD)
        } else {
            Style::default()
                .fg(self.pad)
                .bg(self.ink)
                .add_modifier(Modifier::BOLD)
        }
    }

    pub fn ok_keycap(&self) -> Style {
        if self.no_color {
            Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD)
        } else {
            Style::default()
                .fg(self.led_ok_fg)
                .bg(self.led_ok)
                .add_modifier(Modifier::BOLD)
        }
    }

    pub fn warn_keycap(&self) -> Style {
        if self.no_color {
            Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD)
        } else {
            Style::default()
                .fg(self.led_warn_fg)
                .bg(self.led_warn)
                .add_modifier(Modifier::BOLD)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_aliases_resolve_and_cycle_cleanly() {
        assert_eq!(ThemeMode::from_name("chalk"), Some(ThemeMode::Chalk));
        assert_eq!(ThemeMode::from_name("field-chalk"), Some(ThemeMode::Chalk));
        assert_eq!(ThemeMode::from_name("light"), Some(ThemeMode::Chalk));

        assert_eq!(ThemeMode::from_name("carbon"), Some(ThemeMode::Carbon));
        assert_eq!(ThemeMode::from_name("tokyo"), Some(ThemeMode::Carbon));
        assert_eq!(ThemeMode::from_name("catppuccin"), Some(ThemeMode::Carbon));
        assert_eq!(ThemeMode::from_name("rose"), Some(ThemeMode::Carbon));
        assert_eq!(ThemeMode::from_name("rose-pine"), Some(ThemeMode::Carbon));
        assert_eq!(ThemeMode::from_name("mono"), Some(ThemeMode::Carbon));

        assert_eq!(ThemeMode::from_name("phosphor"), Some(ThemeMode::Phosphor));
        assert_eq!(ThemeMode::from_name("radar"), Some(ThemeMode::Phosphor));
        assert_eq!(ThemeMode::from_name("nord"), Some(ThemeMode::Phosphor));

        assert_eq!(ThemeMode::from_name("ansi"), Some(ThemeMode::Ansi));
        assert_eq!(ThemeMode::from_name("16"), Some(ThemeMode::Ansi));
        assert_eq!(ThemeMode::from_name("unknown"), None);

        // Cycle order: Chalk -> Carbon -> Phosphor -> Ansi -> Chalk
        assert_eq!(ThemeMode::Chalk.next(), ThemeMode::Carbon);
        assert_eq!(ThemeMode::Carbon.next(), ThemeMode::Phosphor);
        assert_eq!(ThemeMode::Phosphor.next(), ThemeMode::Ansi);
        assert_eq!(ThemeMode::Ansi.next(), ThemeMode::Chalk);
    }

    #[test]
    fn theme_resolution_respects_cli_env_and_default_chalk() {
        assert_eq!(
            ThemeMode::resolve_with_env(None, None, false, false),
            ThemeMode::Chalk
        );
        assert_eq!(
            ThemeMode::resolve_with_env(None, Some("tokyo"), false, false),
            ThemeMode::Carbon
        );
        assert_eq!(
            ThemeMode::resolve_with_env(None, Some("chalk"), true, false),
            ThemeMode::Ansi
        );
        assert_eq!(
            ThemeMode::resolve_with_env(None, Some("chalk"), false, true),
            ThemeMode::Ansi
        );
        // Explicit CLI overrides NO_COLOR
        assert_eq!(
            ThemeMode::resolve_with_env(Some(ThemeMode::Phosphor), Some("chalk"), true, true),
            ThemeMode::Phosphor
        );
    }

    #[test]
    fn palettes_have_exact_specs() {
        let chalk = Theme::from_mode_with_no_color(ThemeMode::Chalk, false);
        assert!(chalk.is_light);
        assert!(!chalk.is_ansi);
        assert_eq!(chalk.chassis, Color::Rgb(229, 229, 223));
        assert_eq!(chalk.oled_bg, Color::Rgb(16, 17, 15));
        assert_eq!(chalk.accent, Color::Rgb(224, 62, 0));

        let carbon = Theme::from_mode_with_no_color(ThemeMode::Carbon, false);
        assert!(!carbon.is_light);
        assert_eq!(carbon.chassis, Color::Rgb(27, 27, 25));
        assert_eq!(carbon.oled_bg, Color::Rgb(8, 9, 8));

        let phosphor = Theme::from_mode_with_no_color(ThemeMode::Phosphor, false);
        assert!(!phosphor.is_light);
        assert_eq!(phosphor.chassis, Color::Rgb(20, 25, 23));
        assert_eq!(phosphor.accent, Color::Rgb(245, 158, 11));

        let no_col = Theme::from_mode_with_no_color(ThemeMode::Ansi, true);
        assert!(no_col.is_ansi);
        assert!(no_col.no_color);
        assert_eq!(no_col.oled_bg, Color::Reset);
        assert!(no_col
            .accent_keycap()
            .add_modifier
            .contains(Modifier::REVERSED));
    }
}
