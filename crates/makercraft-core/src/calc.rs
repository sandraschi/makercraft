//! Built-in Maker Engineering Calculators (Tier 12):
//! - CNC feeds & speeds (hardwood, plywood, MDF, acrylic, aluminum)
//! - Metric & wood screw clearance/pilot drill table
//! - Electronics (LED current-limiting resistor, voltage divider)
//! - Cylindrical disc magnet axial field B(z) for Hall-effect switches (e.g. DRV5023AJ)

use serde_json::{json, Value};

/// Compute CNC feeds & speeds for common makerspace materials.
#[must_use]
pub fn cnc_feeds_speeds(material: &str, tool_dia_mm: f64, flutes: u32, rpm: f64) -> Value {
    let dia = tool_dia_mm.clamp(0.5, 25.0);
    let fl = flutes.clamp(1, 6);
    let rpm = rpm.clamp(1000.0, 30000.0);

    let (mat_label, chip_load_mm, doc_factor, plunge_ratio, notes) =
        match material.trim().to_ascii_lowercase().as_str() {
            "plywood" | "birch" => (
                "Birch Plywood",
                0.08 * (dia / 6.0).clamp(0.4, 1.5),
                0.5,
                0.35,
                "Downcut or compression bit avoids top tear-out.",
            ),
            "mdf" => (
                "MDF",
                0.10 * (dia / 6.0).clamp(0.4, 1.5),
                0.6,
                0.4,
                "Dust extraction mandatory; avoid dwelling to prevent scorching.",
            ),
            "acrylic" | "pmma" => (
                "Cast Acrylic (PMMA)",
                0.06 * (dia / 6.0).clamp(0.4, 1.4),
                0.4,
                0.25,
                "Single-flute O-flute bit strongly preferred to prevent melting.",
            ),
            "aluminum" | "aluminium" | "alu" => (
                "6061 Aluminum",
                0.025 * (dia / 6.0).clamp(0.35, 1.3),
                0.15,
                0.2,
                "Use air blast / mist coolant and 1-2 flute uncoated or ZrN carbide.",
            ),
            _ => (
                "Hardwood (Beech / Maple / Oak)",
                0.07 * (dia / 6.0).clamp(0.4, 1.5),
                0.5,
                0.35,
                "Climb vs conventional: finish pass 0.3 mm prevents tear-out.",
            ),
        };

    let feed_mm_min = (rpm * f64::from(fl) * chip_load_mm).round();
    let plunge_mm_min = (feed_mm_min * plunge_ratio).round();
    let max_doc_mm = ((dia * doc_factor) * 10.0).round() / 10.0;
    let surface_m_min = ((std::f64::consts::PI * dia * rpm / 1000.0) * 10.0).round() / 10.0;

    json!({
        "material": mat_label,
        "tool_dia_mm": dia,
        "flutes": fl,
        "rpm": rpm,
        "chip_load_mm": (chip_load_mm * 1000.0).round() / 1000.0,
        "feedrate_mm_min": feed_mm_min,
        "plunge_mm_min": plunge_mm_min,
        "max_doc_mm": max_doc_mm,
        "surface_speed_m_min": surface_m_min,
        "notes": notes,
    })
}

/// Reference table for ISO metric M2-M8 tap/clearance drills + common wood screw pilots.
#[must_use]
pub fn screw_drill_table() -> Value {
    json!({
        "metric": [
            {"size": "M2", "pitch_mm": 0.4, "tap_drill_mm": 1.6, "close_fit_mm": 2.2, "free_fit_mm": 2.4},
            {"size": "M2.5", "pitch_mm": 0.45, "tap_drill_mm": 2.05, "close_fit_mm": 2.7, "free_fit_mm": 2.9},
            {"size": "M3", "pitch_mm": 0.5, "tap_drill_mm": 2.5, "close_fit_mm": 3.2, "free_fit_mm": 3.4},
            {"size": "M4", "pitch_mm": 0.7, "tap_drill_mm": 3.3, "close_fit_mm": 4.3, "free_fit_mm": 4.5},
            {"size": "M5", "pitch_mm": 0.8, "tap_drill_mm": 4.2, "close_fit_mm": 5.3, "free_fit_mm": 5.5},
            {"size": "M6", "pitch_mm": 1.0, "tap_drill_mm": 5.0, "close_fit_mm": 6.4, "free_fit_mm": 6.6},
            {"size": "M8", "pitch_mm": 1.25, "tap_drill_mm": 6.8, "close_fit_mm": 8.4, "free_fit_mm": 9.0}
        ],
        "wood_screws": [
            {"size": "3 x 12 (brass/A2)", "softwood_pilot_mm": 1.5, "hardwood_pilot_mm": 2.0, "shank_clearance_mm": 3.2},
            {"size": "4 x 20 (wood)", "softwood_pilot_mm": 2.0, "hardwood_pilot_mm": 2.5, "shank_clearance_mm": 4.2},
            {"size": "5 x 40 (structural)", "softwood_pilot_mm": 2.5, "hardwood_pilot_mm": 3.2, "shank_clearance_mm": 5.2}
        ]
    })
}

/// Electronics bench helper: LED current-limiting resistor + voltage divider.
#[must_use]
pub fn electronics_calc(
    v_supply: f64,
    v_forward: f64,
    i_ma: f64,
    r1_ohm: f64,
    r2_ohm: f64,
) -> Value {
    let i_a = (i_ma.max(0.1)) / 1000.0;
    let v_drop = (v_supply - v_forward).max(0.0);
    let r_exact = (v_drop / i_a).round();
    let power_mw = ((v_drop * i_a * 1000.0) * 10.0).round() / 10.0;
    let v_div = if (r1_ohm + r2_ohm) > 0.0 {
        ((v_supply * r2_ohm / (r1_ohm + r2_ohm)) * 1000.0).round() / 1000.0
    } else {
        0.0
    };

    json!({
        "led": {
            "v_supply": v_supply,
            "v_forward": v_forward,
            "i_ma": i_ma,
            "resistor_ohm": r_exact,
            "power_mw": power_mw,
            "quarter_watt_safe": power_mw < 150.0,
        },
        "voltage_divider": {
            "v_in": v_supply,
            "r1_ohm": r1_ohm,
            "r2_ohm": r2_ohm,
            "v_out": v_div,
        }
    })
}

/// Axial magnetic flux density B(z) in mT on the axis of a cylindrical disc magnet.
/// Used to verify Hall-effect switch gaps (e.g. TI DRV5023AJ: operate <= 12 mT, release >= 1.0 mT).
/// Typical Br for N42 NdFeB is ~1300 mT (1.3 T).
#[must_use]
pub fn hall_magnet_field_mt(diameter_mm: f64, thickness_mm: f64, br_mt: f64, gap_mm: f64) -> Value {
    let r = (diameter_mm.max(0.5)) / 2.0;
    let h = thickness_mm.max(0.2);
    let z = gap_mm.max(0.0);
    let br = br_mt.clamp(100.0, 1600.0);

    let term1 = (z + h) / (r * r + (z + h) * (z + h)).sqrt();
    let term2 = z / (r * r + z * z).sqrt();
    let b_mt = ((br / 2.0) * (term1 - term2) * 100.0).round() / 100.0;

    let drv5023aj_verdict = if b_mt < 1.0 {
        "RELEASED (safe rest gap: below 1.0 mT worst-case release)"
    } else if b_mt > 12.0 {
        "OPERATED (guaranteed trigger: above 12.0 mT worst-case operate)"
    } else if b_mt >= 6.9 {
        "TRANSITION (above 6.9 mT typical operate, below 12 mT worst-case)"
    } else {
        "HYSTERESIS BAND (between 1.0 mT and 6.9 mT: unsafe for guaranteed rest)"
    };

    json!({
        "diameter_mm": diameter_mm,
        "thickness_mm": thickness_mm,
        "br_mt": br,
        "gap_mm": z,
        "field_mt": b_mt,
        "drv5023aj_verdict": drv5023aj_verdict,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hall_magnet_matches_pedalboard_n42_physics() {
        // OrganCraft pedalboard: 4x2 mm N42 disc magnet (Br ~1300 mT)
        // Rest gap 17.2 mm -> < 1.0 mT; pressed gap 3.5 mm -> > 12 mT
        let rest = hall_magnet_field_mt(4.0, 2.0, 1300.0, 17.2);
        let rest_b = rest
            .get("field_mt")
            .and_then(|v| v.as_f64())
            .unwrap_or(99.0);
        assert!(rest_b < 1.0, "expected < 1.0 mT at 17.2 mm, got {rest_b}");

        let down = hall_magnet_field_mt(4.0, 2.0, 1300.0, 3.5);
        let down_b = down.get("field_mt").and_then(|v| v.as_f64()).unwrap_or(0.0);
        assert!(down_b > 12.0, "expected > 12.0 mT at 3.5 mm, got {down_b}");
    }

    #[test]
    fn cnc_and_electronics_calcs_return_sane_numbers() {
        let cnc = cnc_feeds_speeds("plywood", 6.0, 2, 18000.0);
        assert!(
            cnc.get("feedrate_mm_min")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0)
                > 500.0
        );
        let elec = electronics_calc(5.0, 2.0, 10.0, 10000.0, 10000.0);
        assert_eq!(
            elec.get("led")
                .and_then(|l| l.get("resistor_ohm"))
                .and_then(|v| v.as_f64()),
            Some(300.0)
        );
    }
}
