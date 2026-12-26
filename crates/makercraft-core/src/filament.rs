//! Filament length, weight and cost read from the E words of a program.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FilamentMaterial {
    Pla,
    Petg,
    AbsAsa,
    Tpu95a,
}

impl FilamentMaterial {
    pub const ALL: &'static [FilamentMaterial] =
        &[Self::Pla, Self::Petg, Self::AbsAsa, Self::Tpu95a];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Pla => "PLA (205C / 60C)",
            Self::Petg => "PETG (235C / 75C)",
            Self::AbsAsa => "ABS/ASA (255C / 100C, Enclosed)",
            Self::Tpu95a => "TPU 95A (225C / 50C, Slow)",
        }
    }

    #[must_use]
    pub fn density_g_cm3(self) -> f64 {
        match self {
            Self::Pla => 1.24,
            Self::Petg => 1.27,
            Self::AbsAsa => 1.04,
            Self::Tpu95a => 1.21,
        }
    }

    #[must_use]
    pub fn from_name(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "petg" => Self::Petg,
            "abs" | "asa" | "abs_asa" | "abs/asa" => Self::AbsAsa,
            "tpu" | "tpu95a" => Self::Tpu95a,
            _ => Self::Pla,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilamentEstimate {
    pub length_mm: f64,
    pub weight_g: f64,
    pub est_cost_eur: f64,
}

/// Estimate 1.75 mm filament usage from G-code `E` words (supports M82/M83).
#[must_use]
pub fn estimate_filament(gcode: &str, mat: FilamentMaterial) -> FilamentEstimate {
    let mut relative_e = false;
    let mut cur_e = 0.0_f64;
    let mut total_e = 0.0_f64;
    for raw in gcode.lines() {
        let line = raw.split(';').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let up = line.to_ascii_uppercase();
        if up.starts_with("M83") {
            relative_e = true;
            continue;
        }
        if up.starts_with("M82") {
            relative_e = false;
            continue;
        }
        if up.starts_with("G92") {
            for tok in up.split_whitespace() {
                if let Some(rest) = tok.strip_prefix('E') {
                    if let Ok(v) = rest.parse::<f64>() {
                        cur_e = v;
                    }
                }
            }
            continue;
        }
        if up.starts_with("G0") || up.starts_with("G1") {
            for tok in up.split_whitespace() {
                if let Some(rest) = tok.strip_prefix('E') {
                    if let Ok(v) = rest.parse::<f64>() {
                        if relative_e {
                            if v > 0.0 {
                                total_e += v;
                            }
                        } else {
                            if v > cur_e {
                                total_e += v - cur_e;
                            }
                            cur_e = v;
                        }
                    }
                }
            }
        }
    }
    let area_mm2 = std::f64::consts::PI * (1.75_f64 / 2.0).powi(2);
    let volume_cm3 = (total_e * area_mm2) / 1000.0;
    let weight_g = volume_cm3 * mat.density_g_cm3();
    let est_cost_eur = (weight_g / 1000.0) * 22.0;
    FilamentEstimate {
        length_mm: total_e,
        weight_g,
        est_cost_eur,
    }
}
