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
    pub ok_shadow: Color,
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
                        ok_shadow: Color::Reset,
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
                        pad_border: Color::Gray,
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
                        ok_shadow: Color::DarkGray,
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
                bezel: Color::Rgb(54, 54, 49),
                pad: Color::Rgb(36, 36, 33),
                pad_hover: Color::Rgb(46, 46, 42),
                pad_border: Color::Rgb(72, 72, 66),
                pad_shadow: Color::Rgb(12, 12, 11),
                ink: Color::Rgb(234, 234, 227),
                ink2: Color::Rgb(181, 181, 172),
                muted: Color::Rgb(122, 122, 114),
                accent: Color::Rgb(255, 77, 0),
                accent_deep: Color::Rgb(179, 54, 0),
                accent_fg: Color::Rgb(255, 255, 255),
                accent_oled: Color::Rgb(255, 77, 0),
                oled_bg: Color::Rgb(8, 9, 8),
                oled_panel: Color::Rgb(17, 18, 16),
                oled_rule: Color::Rgb(42, 46, 40),
                oled_ink: Color::Rgb(242, 244, 238),
                oled_muted: Color::Rgb(115, 122, 112),
                oled_fault_bg: Color::Rgb(42, 14, 14),
                oled_confirm_bg: Color::Rgb(31, 18, 12),
                led_ok: Color::Rgb(44, 224, 117),
                led_err: Color::Rgb(255, 64, 64),
                led_warn: Color::Rgb(255, 176, 32),
                led_off: Color::Rgb(68, 68, 63),
                ok_ink: Color::Rgb(44, 224, 117),
                err_ink: Color::Rgb(255, 64, 64),
                warn_ink: Color::Rgb(255, 176, 32),
                ok_shadow: Color::Rgb(20, 130, 66),
                led_ok_fg: Color::Rgb(4, 26, 11),
                led_warn_fg: Color::Rgb(26, 16, 0),
            },
            ThemeMode::Phosphor => Self {
                is_light: false,
                is_ansi: false,
                no_color: false,
                chassis: Color::Rgb(20, 25, 23),
                chassis_dark: Color::Rgb(15, 20, 18),
                bezel: Color::Rgb(46, 62, 55),
                pad: Color::Rgb(26, 34, 31),
                pad_hover: Color::Rgb(35, 46, 42),
                pad_border: Color::Rgb(58, 80, 71),
                pad_shadow: Color::Rgb(8, 11, 10),
                ink: Color::Rgb(217, 237, 227),
                ink2: Color::Rgb(156, 184, 170),
                muted: Color::Rgb(100, 125, 113),
                accent: Color::Rgb(245, 158, 11),
                accent_deep: Color::Rgb(161, 98, 7),
                accent_fg: Color::Rgb(20, 14, 2),
                accent_oled: Color::Rgb(245, 158, 11),
                oled_bg: Color::Rgb(6, 10, 8),
                oled_panel: Color::Rgb(12, 20, 16),
                oled_rule: Color::Rgb(36, 58, 47),
                oled_ink: Color::Rgb(209, 250, 229),
                oled_muted: Color::Rgb(92, 130, 112),
                oled_fault_bg: Color::Rgb(43, 17, 23),
                oled_confirm_bg: Color::Rgb(36, 27, 8),
                led_ok: Color::Rgb(52, 211, 153),
                led_err: Color::Rgb(251, 113, 133),
                led_warn: Color::Rgb(251, 191, 36),
                led_off: Color::Rgb(47, 64, 56),
                ok_ink: Color::Rgb(52, 211, 153),
                err_ink: Color::Rgb(251, 113, 133),
                warn_ink: Color::Rgb(251, 191, 36),
                ok_shadow: Color::Rgb(22, 124, 88),
                led_ok_fg: Color::Rgb(4, 26, 11),
                led_warn_fg: Color::Rgb(26, 16, 0),
            },
            ThemeMode::Auto | ThemeMode::Chalk => Self {
                is_light: true,
                is_ansi: false,
                no_color: false,
                chassis: Color::Rgb(229, 229, 223),
                chassis_dark: Color::Rgb(216, 216, 209),
                bezel: Color::Rgb(199, 199, 191),
                pad: Color::Rgb(243, 243, 238),
                pad_hover: Color::Rgb(250, 250, 247),
                pad_border: Color::Rgb(184, 184, 175),
                pad_shadow: Color::Rgb(163, 163, 153),
                ink: Color::Rgb(26, 26, 24),
                ink2: Color::Rgb(70, 70, 66),
                muted: Color::Rgb(112, 112, 106),
                accent: Color::Rgb(255, 68, 0),
                accent_deep: Color::Rgb(196, 52, 0),
                accent_fg: Color::Rgb(255, 255, 255),
                accent_oled: Color::Rgb(255, 68, 0),
                oled_bg: Color::Rgb(16, 17, 15),
                oled_panel: Color::Rgb(23, 25, 22),
                oled_rule: Color::Rgb(48, 52, 46),
                oled_ink: Color::Rgb(240, 242, 236),
                oled_muted: Color::Rgb(126, 133, 123),
                oled_fault_bg: Color::Rgb(42, 14, 14),
                oled_confirm_bg: Color::Rgb(31, 18, 12),
                led_ok: Color::Rgb(34, 211, 102),
                led_err: Color::Rgb(255, 51, 51),
                led_warn: Color::Rgb(255, 153, 0),
                led_off: Color::Rgb(168, 168, 159),
                ok_ink: Color::Rgb(21, 153, 71),
                err_ink: Color::Rgb(214, 34, 34),
                warn_ink: Color::Rgb(176, 98, 0),
                ok_shadow: Color::Rgb(18, 138, 64),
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
        assert_eq!(chalk.chassis_dark, Color::Rgb(216, 216, 209));
        assert_eq!(chalk.bezel, Color::Rgb(199, 199, 191));
        assert_eq!(chalk.pad, Color::Rgb(243, 243, 238));
        assert_eq!(chalk.pad_border, Color::Rgb(184, 184, 175));
        assert_eq!(chalk.pad_shadow, Color::Rgb(163, 163, 153));
        assert_eq!(chalk.oled_bg, Color::Rgb(16, 17, 15));
        assert_eq!(chalk.oled_rule, Color::Rgb(48, 52, 46));
        assert_eq!(chalk.accent, Color::Rgb(255, 68, 0));

        let carbon = Theme::from_mode_with_no_color(ThemeMode::Carbon, false);
        assert!(!carbon.is_light);
        assert_eq!(carbon.chassis, Color::Rgb(27, 27, 25));
        assert_eq!(carbon.chassis_dark, Color::Rgb(20, 20, 18));
        assert_eq!(carbon.bezel, Color::Rgb(54, 54, 49));
        assert_eq!(carbon.pad, Color::Rgb(36, 36, 33));
        assert_eq!(carbon.pad_border, Color::Rgb(72, 72, 66));
        assert_eq!(carbon.pad_shadow, Color::Rgb(12, 12, 11));
        assert_eq!(carbon.oled_bg, Color::Rgb(8, 9, 8));
        assert_eq!(carbon.oled_rule, Color::Rgb(42, 46, 40));

        let phosphor = Theme::from_mode_with_no_color(ThemeMode::Phosphor, false);
        assert!(!phosphor.is_light);
        assert_eq!(phosphor.chassis, Color::Rgb(20, 25, 23));
        assert_eq!(phosphor.chassis_dark, Color::Rgb(15, 20, 18));
        assert_eq!(phosphor.bezel, Color::Rgb(46, 62, 55));
        assert_eq!(phosphor.pad, Color::Rgb(26, 34, 31));
        assert_eq!(phosphor.pad_border, Color::Rgb(58, 80, 71));
        assert_eq!(phosphor.pad_shadow, Color::Rgb(8, 11, 10));
        assert_eq!(phosphor.oled_rule, Color::Rgb(36, 58, 47));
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
