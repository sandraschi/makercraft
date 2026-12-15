//! Data-driven skins, WCAG 2.1 contrast gate, and Workshop Bench mode (roadmap E18).
//!
//! Pure Rust with zero `egui` dependency (L1): `makercraft-app` converts [`Skin`] into
//! `egui::Visuals` and `egui::Style`.

use serde::{Deserialize, Serialize};

/// Minimum WCAG 2.1 AA contrast ratio for normal body text and status labels.
pub const MIN_CONTRAST_AA: f64 = 4.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Relative luminance per WCAG 2.1 (0.0 = black, 1.0 = white).
    #[must_use]
    pub fn relative_luminance(self) -> f64 {
        fn channel(v: u8) -> f64 {
            let s = f64::from(v) / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * channel(self.r) + 0.7152 * channel(self.g) + 0.0722 * channel(self.b)
    }

    /// WCAG 2.1 contrast ratio in `[1.0, 21.0]`.
    #[must_use]
    pub fn contrast_ratio(self, other: Self) -> f64 {
        let l1 = self.relative_luminance();
        let l2 = other.relative_luminance();
        let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
        (hi + 0.05) / (lo + 0.05)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkinPalette {
    pub bg_canvas: Rgb,
    pub bg_panel: Rgb,
    pub bg_widget: Rgb,
    pub bg_widget_hover: Rgb,
    pub text_primary: Rgb,
    pub text_muted: Rgb,
    pub accent: Rgb,
    pub accent_text: Rgb,
    pub ok: Rgb,
    pub warn: Rgb,
    pub danger: Rgb,
    pub border: Rgb,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Skin {
    pub id: String,
    pub name: String,
    pub dark: bool,
    #[serde(default)]
    pub bench_mode: bool,
    #[serde(default = "default_ui_scale")]
    pub ui_scale_default: f32,
    #[serde(default = "default_button_height")]
    pub min_button_height: f32,
    pub palette: SkinPalette,
}

const fn default_ui_scale() -> f32 {
    1.0
}

const fn default_button_height() -> f32 {
    24.0
}

impl Skin {
    /// Built-in Dark Studio skin (default).
    #[must_use]
    pub fn dark_studio() -> Self {
        Self {
            id: "dark_studio".to_string(),
            name: "Dark Studio".to_string(),
            dark: true,
            bench_mode: false,
            ui_scale_default: 1.0,
            min_button_height: 24.0,
            palette: SkinPalette {
                bg_canvas: Rgb::new(18, 21, 27),
                bg_panel: Rgb::new(24, 28, 36),
                bg_widget: Rgb::new(36, 42, 54),
                bg_widget_hover: Rgb::new(48, 56, 72),
                text_primary: Rgb::new(236, 240, 248),
                text_muted: Rgb::new(165, 175, 192),
                accent: Rgb::new(56, 139, 253),
                accent_text: Rgb::new(12, 16, 22),
                ok: Rgb::new(72, 206, 114),
                warn: Rgb::new(242, 185, 64),
                danger: Rgb::new(255, 112, 112),
                border: Rgb::new(62, 72, 88),
            },
        }
    }

    /// Built-in High-Contrast Light skin (zero light-grey-on-white).
    #[must_use]
    pub fn light_high_contrast() -> Self {
        Self {
            id: "light_high_contrast".to_string(),
            name: "High-Contrast Light".to_string(),
            dark: false,
            bench_mode: false,
            ui_scale_default: 1.0,
            min_button_height: 24.0,
            palette: SkinPalette {
                bg_canvas: Rgb::new(246, 248, 251),
                bg_panel: Rgb::new(255, 255, 255),
                bg_widget: Rgb::new(234, 239, 246),
                bg_widget_hover: Rgb::new(218, 226, 238),
                text_primary: Rgb::new(16, 22, 32),
                text_muted: Rgb::new(66, 76, 92),
                accent: Rgb::new(16, 86, 184),
                accent_text: Rgb::new(255, 255, 255),
                ok: Rgb::new(14, 116, 52),
                warn: Rgb::new(146, 84, 0),
                danger: Rgb::new(186, 28, 28),
                border: Rgb::new(128, 140, 158),
            },
        }
    }

    /// Built-in Workshop Bench skin: high-contrast dark with large touch/dirty-hand targets.
    #[must_use]
    pub fn workshop_bench() -> Self {
        Self {
            id: "workshop_bench".to_string(),
            name: "Workshop Bench (Large Targets)".to_string(),
            dark: true,
            bench_mode: true,
            ui_scale_default: 1.15,
            min_button_height: 36.0,
            palette: SkinPalette {
                bg_canvas: Rgb::new(14, 15, 17),
                bg_panel: Rgb::new(22, 24, 28),
                bg_widget: Rgb::new(38, 41, 48),
                bg_widget_hover: Rgb::new(54, 58, 68),
                text_primary: Rgb::new(248, 246, 238),
                text_muted: Rgb::new(186, 182, 170),
                accent: Rgb::new(245, 176, 36),
                accent_text: Rgb::new(14, 15, 17),
                ok: Rgb::new(82, 220, 126),
                warn: Rgb::new(255, 198, 66),
                danger: Rgb::new(255, 116, 116),
                border: Rgb::new(92, 96, 108),
            },
        }
    }

    /// Verify every required foreground/background pair meets WCAG 2.1 AA (`>= 4.5:1`).
    /// Returns a list of human-readable failure descriptions (empty = PASS).
    #[must_use]
    pub fn check_contrast(&self) -> Vec<String> {
        let p = &self.palette;
        let pairs: [(&str, Rgb, Rgb); 9] = [
            ("text_primary on bg_canvas", p.text_primary, p.bg_canvas),
            ("text_primary on bg_panel", p.text_primary, p.bg_panel),
            ("text_primary on bg_widget", p.text_primary, p.bg_widget),
            ("text_muted on bg_canvas", p.text_muted, p.bg_canvas),
            ("text_muted on bg_panel", p.text_muted, p.bg_panel),
            ("accent_text on accent", p.accent_text, p.accent),
            ("ok on bg_panel", p.ok, p.bg_panel),
            ("warn on bg_panel", p.warn, p.bg_panel),
            ("danger on bg_panel", p.danger, p.bg_panel),
        ];
        let mut failures = Vec::new();
        for (label, fg, bg) in pairs {
            let ratio = fg.contrast_ratio(bg);
            if ratio < MIN_CONTRAST_AA {
                failures.push(format!(
                    "{}: {label} contrast {:.2}:1 < {:.1}:1",
                    self.id, ratio, MIN_CONTRAST_AA
                ));
            }
        }
        failures
    }
}

/// All built-in skins in display order.
#[must_use]
pub fn builtin_skins() -> Vec<Skin> {
    vec![
        Skin::dark_studio(),
        Skin::light_high_contrast(),
        Skin::workshop_bench(),
    ]
}

/// Resolve a skin by id, falling back to `dark_studio`.
#[must_use]
pub fn skin_by_id(id: &str) -> Skin {
    builtin_skins()
        .into_iter()
        .find(|s| s.id == id.trim())
        .unwrap_or_else(Skin::dark_studio)
}

/// Parse a data-driven `skin` TOML file and validate its contrast ratio.
pub fn parse_skin_toml(text: &str) -> Result<Skin, String> {
    let skin: Skin = toml::from_str(text).map_err(|e| format!("invalid skin TOML: {e}"))?;
    let issues = skin.check_contrast();
    if !issues.is_empty() {
        return Err(format!("skin failed contrast gate: {}", issues.join("; ")));
    }
    Ok(skin)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_builtin_skin_passes_wcag_aa_contrast_gate() {
        for skin in builtin_skins() {
            let failures = skin.check_contrast();
            assert!(
                failures.is_empty(),
                "skin '{}' failed contrast gate:\n{}",
                skin.id,
                failures.join("\n")
            );
        }
    }

    #[test]
    fn light_grey_on_white_is_rejected_by_contrast_gate() {
        let mut bad = Skin::light_high_contrast();
        bad.id = "bad_grey".to_string();
        bad.palette.text_muted = Rgb::new(190, 190, 190);
        let failures = bad.check_contrast();
        assert!(
            failures
                .iter()
                .any(|f| f.contains("text_muted on bg_panel")),
            "expected light-grey-on-white failure, got {failures:?}"
        );
    }

    #[test]
    fn parse_skin_toml_round_trips_and_validates() {
        let skin = Skin::workshop_bench();
        let text = toml::to_string(&skin).unwrap_or_default();
        let parsed = parse_skin_toml(&text);
        assert!(parsed.is_ok(), "{parsed:?}");
    }
}
