//! The machines a program is checked against: work envelope, feed, depth and temperature limits.

use crate::MakerError;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProfileKind {
    Printer,
    Cnc,
    Laser,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MachineProfile {
    pub name: String,
    pub kind: ProfileKind,
    /// Work envelope in mm.
    pub bed_x_mm: f64,
    pub bed_y_mm: f64,
    pub max_z_mm: f64,
    /// How far the tool can go in front of the bed (Y below zero), in mm. Some printers clean the
    /// nozzle there.
    #[serde(default)]
    pub front_mm: f64,
    pub max_feedrate_mm_min: f64,
    /// Rapids at or above this Z are assumed crash-free.
    pub safe_z_mm: f64,
    /// CNC only: deepest allowed cut below stock top (positive mm).
    pub max_cut_depth_mm: f64,
    /// Printer only: hotend safety ceiling.
    pub max_nozzle_temp_c: f64,
}

impl MachineProfile {
    pub fn default_printer() -> Self {
        Self {
            name: "Ender-3 class (Klipper)".to_string(),
            kind: ProfileKind::Printer,
            bed_x_mm: 220.0,
            bed_y_mm: 220.0,
            max_z_mm: 250.0,
            front_mm: 0.0,
            max_feedrate_mm_min: 6000.0,
            safe_z_mm: 10.0,
            max_cut_depth_mm: 0.0,
            max_nozzle_temp_c: 300.0,
        }
    }

    pub fn prusa_mk4s() -> Self {
        Self {
            name: "Prusa MK4S (PrusaLink/Marlin)".to_string(),
            kind: ProfileKind::Printer,
            bed_x_mm: 250.0,
            bed_y_mm: 210.0,
            max_z_mm: 220.0,
            // Prusa's own MK4S start code cleans the nozzle at Y-4 (profile in PrusaSlicer 2.9.8).
            front_mm: 4.0,
            // M203 X300 Y300 (mm per second) in the same profile.
            max_feedrate_mm_min: 18000.0,
            safe_z_mm: 10.0,
            max_cut_depth_mm: 0.0,
            max_nozzle_temp_c: 290.0,
        }
    }

    pub fn bambu_x1c() -> Self {
        Self {
            name: "Bambu Lab X1C/P1S (CoreXY)".to_string(),
            kind: ProfileKind::Printer,
            bed_x_mm: 256.0,
            bed_y_mm: 256.0,
            max_z_mm: 256.0,
            front_mm: 0.0,
            max_feedrate_mm_min: 18000.0,
            safe_z_mm: 10.0,
            max_cut_depth_mm: 0.0,
            max_nozzle_temp_c: 300.0,
        }
    }

    pub fn voron_24() -> Self {
        Self {
            name: "Voron 2.4 350 (Klipper CoreXY)".to_string(),
            kind: ProfileKind::Printer,
            bed_x_mm: 350.0,
            bed_y_mm: 350.0,
            max_z_mm: 330.0,
            front_mm: 0.0,
            max_feedrate_mm_min: 18000.0,
            safe_z_mm: 10.0,
            max_cut_depth_mm: 0.0,
            max_nozzle_temp_c: 310.0,
        }
    }

    pub fn default_cnc() -> Self {
        Self {
            name: "3018 class (GRBL 1.1h)".to_string(),
            kind: ProfileKind::Cnc,
            bed_x_mm: 300.0,
            bed_y_mm: 180.0,
            max_z_mm: 45.0,
            front_mm: 0.0,
            max_feedrate_mm_min: 2000.0,
            safe_z_mm: 5.0,
            max_cut_depth_mm: 12.0,
            max_nozzle_temp_c: 0.0,
        }
    }

    pub fn prusa_xl() -> Self {
        Self {
            name: "Prusa XL (Happylab / Multi-Tool)".to_string(),
            kind: ProfileKind::Printer,
            bed_x_mm: 360.0,
            bed_y_mm: 360.0,
            max_z_mm: 360.0,
            // Y-8 and 400 mm per second in Prusa's own XL profile (PrusaSlicer 2.9.8).
            front_mm: 8.0,
            max_feedrate_mm_min: 24000.0,
            safe_z_mm: 10.0,
            max_cut_depth_mm: 0.0,
            max_nozzle_temp_c: 290.0,
        }
    }

    pub fn happylab_portal_cnc() -> Self {
        Self {
            name: "Portal CNC 1300x2500 (Happylab)".to_string(),
            kind: ProfileKind::Cnc,
            bed_x_mm: 1300.0,
            bed_y_mm: 2500.0,
            max_z_mm: 150.0,
            front_mm: 0.0,
            max_feedrate_mm_min: 6000.0,
            safe_z_mm: 15.0,
            max_cut_depth_mm: 25.0,
            max_nozzle_temp_c: 0.0,
        }
    }

    pub fn happylab_laser() -> Self {
        Self {
            name: "CO2 Laser 1600x1000 (Happylab)".to_string(),
            kind: ProfileKind::Laser,
            bed_x_mm: 1600.0,
            bed_y_mm: 1000.0,
            max_z_mm: 50.0,
            front_mm: 0.0,
            max_feedrate_mm_min: 12000.0,
            safe_z_mm: 0.0,
            max_cut_depth_mm: 0.0,
            max_nozzle_temp_c: 0.0,
        }
    }
}

/// Resolve a profile name without panicking. Unknown => CNC default.
#[must_use]
pub fn pick_profile(name: &str) -> MachineProfile {
    find_profile(name).unwrap_or_else(|_| MachineProfile::default_cnc())
}

/// The machine of that name. An empty name means the small CNC, an unknown one is an error: a
/// safety check against the wrong machine is worth nothing.
pub fn find_profile(name: &str) -> Result<MachineProfile, MakerError> {
    let lower = name.trim().to_lowercase();
    Ok(match lower.as_str() {
        "printer" | "ender-3" | "ender3" | "ender_3" => MachineProfile::default_printer(),
        "prusa" | "mk4" | "mk4s" | "prusa_mk4s" | "prusa-mk4s" => MachineProfile::prusa_mk4s(),
        "prusa-xl" | "prusa_xl" | "xl" => MachineProfile::prusa_xl(),
        "bambu" | "x1c" | "p1s" | "bambu_x1c" => MachineProfile::bambu_x1c(),
        "voron" | "voron24" | "voron_24" => MachineProfile::voron_24(),
        "happylab-cnc" | "happylab_cnc" | "portal-cnc" | "portal_cnc" => {
            MachineProfile::happylab_portal_cnc()
        }
        "laser" | "happylab-laser" | "happylab_laser" => MachineProfile::happylab_laser(),
        "" | "cnc" | "3018" | "cnc-3018" | "cnc_3018" => MachineProfile::default_cnc(),
        _ => {
            return Err(MakerError::Parse(format!(
                "unknown machine profile '{name}': use cnc, happylab-cnc, laser, printer, \
                 prusa_mk4s, prusa_xl, bambu_x1c or voron_24"
            )))
        }
    })
}
