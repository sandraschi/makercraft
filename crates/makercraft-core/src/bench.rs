//! Persistent bench configuration, gear tiers, and location presets.
//!
//! Lets an enthusiast maker switch seamlessly between an apartment desk,
//! a home den, or a shared makerspace (Happylab, Metalab) without editing
//! environment variables on every launch.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Enthusiast maker gear level — adapts UI guidance and defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum GearTier {
    /// Laptop + soldering iron + DMM + MCU; uses makerspace for mechanical fabrication.
    Apartment,
    /// 1-2 printers, desktop CNC or laser, USB bench instruments.
    #[default]
    HomeDen,
    /// Prepares portable DXF/STL/G-code packs for shared makerspace machines.
    MakerspaceCommuter,
    /// Full lab with LAN SCPI gear, Klipper farm, and JTAG/SWD probes.
    FullLab,
}

impl GearTier {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Apartment => "Apartment / Kitchen Table",
            Self::HomeDen => "Home Den",
            Self::MakerspaceCommuter => "Makerspace Commuter",
            Self::FullLab => "Full Lab",
        }
    }

    #[must_use]
    pub const fn summary(self) -> &'static str {
        match self {
            Self::Apartment => {
                "Focus on BOM, electronics bring-up, and preparing preflighted files for a makerspace."
            }
            Self::HomeDen => {
                "Local 3D printer / desktop CNC + USB instruments, with makerspace overflow for large stock."
            }
            Self::MakerspaceCommuter => {
                "Preflight STLs, DXFs, and G-code for shared portal CNCs, laser cutters, and Prusa XL beds."
            }
            Self::FullLab => {
                "Direct LAN SCPI instruments, multi-firmware printer probes, and live serial/GRBL control."
            }
        }
    }

    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::Apartment,
            Self::HomeDen,
            Self::MakerspaceCommuter,
            Self::FullLab,
        ]
    }
}

/// Persistent bench connection and location configuration (`bench.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchConfig {
    pub active_location: String,
    pub gear_tier: GearTier,
    pub printer_firmware: String,
    pub printer_url: String,
    pub printer_api_key: String,
    pub printer_port: String,
    pub grbl_port: String,
    pub bus_pirate_port: String,
    pub scope_addr: String,
    pub dmm_addr: String,
    pub fgen_addr: String,
    pub default_profile: String,
}

impl Default for BenchConfig {
    fn default() -> Self {
        Self {
            active_location: "Home Den".to_string(),
            gear_tier: GearTier::HomeDen,
            printer_firmware: "moonraker".to_string(),
            printer_url: std::env::var("MOONRAKER_URL").unwrap_or_default(),
            printer_api_key: String::new(),
            printer_port: std::env::var("MARLIN_PORT").unwrap_or_default(),
            grbl_port: std::env::var("GRBL_PORT").unwrap_or_default(),
            bus_pirate_port: std::env::var("BUS_PIRATE_PORT").unwrap_or_default(),
            scope_addr: std::env::var("SCOPE_ADDR").unwrap_or_default(),
            dmm_addr: std::env::var("DMM_ADDR").unwrap_or_default(),
            fgen_addr: std::env::var("FGEN_ADDR").unwrap_or_default(),
            default_profile: "cnc".to_string(),
        }
    }
}

impl BenchConfig {
    /// Default per-user path for `bench.json`.
    #[must_use]
    pub fn default_path() -> PathBuf {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("makercraft").join("bench.json");
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join(".config")
                .join("makercraft")
                .join("bench.json");
        }
        std::env::temp_dir().join("makercraft-bench.json")
    }

    /// Load `bench.json` from `path`, falling back to `Default` if missing or unreadable.
    #[must_use]
    pub fn load_or_default(path: &Path) -> Self {
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    /// Save `bench.json` to `path`, creating parent directories as needed.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("create config dir failed: {e}"))?;
        }
        let body = serde_json::to_string_pretty(self)
            .map_err(|e| format!("serialize bench config failed: {e}"))?;
        std::fs::write(path, body).map_err(|e| format!("write bench config failed: {e}"))
    }

    /// Apply a quick location preset (updates location label, gear tier, and default profile).
    pub fn apply_location_preset(&mut self, preset: &str) {
        match preset {
            "Happylab Wien" => {
                self.active_location = "Happylab Wien".to_string();
                self.gear_tier = GearTier::MakerspaceCommuter;
                self.default_profile = "happylab-cnc".to_string();
            }
            "Metalab" => {
                self.active_location = "Metalab".to_string();
                self.gear_tier = GearTier::MakerspaceCommuter;
                self.default_profile = "prusa-mk4s".to_string();
            }
            "Apartment" => {
                self.active_location = "Apartment".to_string();
                self.gear_tier = GearTier::Apartment;
                self.default_profile = "prusa-xl".to_string();
            }
            _ => {
                self.active_location = "Home Den".to_string();
                self.gear_tier = GearTier::HomeDen;
                self.default_profile = "cnc".to_string();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bench_config_round_trip() {
        let dir = std::env::temp_dir().join("makercraft-bench-test");
        let path = dir.join("bench.json");
        let mut cfg = BenchConfig::default();
        cfg.apply_location_preset("Happylab Wien");
        cfg.dmm_addr = "192.168.1.51:5025".to_string();
        assert!(cfg.save(&path).is_ok());

        let loaded = BenchConfig::load_or_default(&path);
        assert_eq!(loaded.active_location, "Happylab Wien");
        assert_eq!(loaded.gear_tier, GearTier::MakerspaceCommuter);
        assert_eq!(loaded.dmm_addr, "192.168.1.51:5025");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
