//! Kerf and fit test for the laser (E12): a coupon to cut first, and a journal of what was
//! measured, so the real parts are compensated with a number from this machine and this
//! sheet instead of a typical value.
//!
//! The coupon has two parts. A square of known size gives the kerf: the cut square comes out
//! smaller than drawn by one kerf width. A comb of slots, each a little wider than the last,
//! gives the fit: push an offcut of the same sheet into the slots and note which one holds.

use crate::geom2d::{rect_path, Drawing, Path2, Pt};
use serde::{Deserialize, Serialize};
use std::io::Write as _;
use std::path::{Path, PathBuf};

/// Side of the calibration square as drawn.
pub const SQUARE_MM: f64 = 20.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CouponSlot {
    /// 1 is the narrowest slot, nearest the notched corner.
    pub number: usize,
    /// Slot width as drawn.
    pub width_mm: f64,
    /// Drawn width minus sheet thickness.
    pub offset_mm: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KerfCoupon {
    pub thickness_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    pub slots: Vec<CouponSlot>,
    pub drawing: Drawing,
    pub instructions: Vec<String>,
}

/// Coupon for a sheet of `thickness_mm`: slots from 0.30 mm under to 0.10 mm over the
/// thickness in 0.05 mm steps, plus the calibration square.
pub fn kerf_coupon(thickness_mm: f64) -> Result<KerfCoupon, String> {
    let t = thickness_mm;
    if !(t.is_finite() && (0.5..=12.0).contains(&t)) {
        return Err(format!(
            "thickness must be between 0.5 and 12 mm for a coupon, got {t}"
        ));
    }
    let slot_depth = 12.0_f64.max(2.0 * t);
    let pitch = t + 8.0;
    let margin = 8.0;
    let offsets: Vec<f64> = (0..9).map(|i| -0.30 + 0.05 * f64::from(i)).collect();
    let comb_w = margin * 2.0 + pitch * offsets.len() as f64;
    let comb_h = slot_depth + 10.0;

    // Comb outline, counter-clockwise from the bottom left, with slots opening at the top.
    // The bottom left corner is cut off so the narrow end can be found without a label.
    let notch = 4.0;
    let mut pts = vec![
        Pt::new(notch, 0.0),
        Pt::new(comb_w, 0.0),
        Pt::new(comb_w, comb_h),
    ];
    let mut slots = Vec::new();
    for (i, off) in offsets.iter().enumerate().rev() {
        let width = t + off;
        let centre = margin + pitch * (i as f64 + 0.5);
        let (x0, x1) = (centre - width / 2.0, centre + width / 2.0);
        pts.extend([
            Pt::new(x1, comb_h),
            Pt::new(x1, comb_h - slot_depth),
            Pt::new(x0, comb_h - slot_depth),
            Pt::new(x0, comb_h),
        ]);
        slots.push(CouponSlot {
            number: i + 1,
            width_mm: (width * 1000.0).round() / 1000.0,
            offset_mm: (off * 1000.0).round() / 1000.0,
        });
    }
    slots.reverse();
    pts.extend([Pt::new(0.0, comb_h), Pt::new(0.0, notch)]);
    let mut comb = Path2::new(pts, true);
    comb.layer = "cut".to_string();

    let gap = 5.0;
    let mut square = rect_path(0.0, comb_h + gap, SQUARE_MM, SQUARE_MM);
    square.layer = "cut".to_string();
    // A score line across the square marks the X direction for measuring both ways.
    let mut mark = Path2::new(
        vec![
            Pt::new(4.0, comb_h + gap + SQUARE_MM / 2.0),
            Pt::new(SQUARE_MM - 4.0, comb_h + gap + SQUARE_MM / 2.0),
        ],
        false,
    );
    mark.layer = "score".to_string();

    let drawing = Drawing {
        paths: vec![comb, square, mark],
        units_known: true,
        ..Drawing::default()
    };
    let instructions = vec![
        "Cut the coupon from the same sheet as the real parts, with the same material entry and focus.".to_string(),
        format!(
            "Measure the small square with calipers along and across the score line. Kerf = {SQUARE_MM:.0} mm minus the measured size."
        ),
        "Push an offcut of the sheet into the comb. Slot 1 is next to the cut-off corner and is the narrowest; each slot is 0.05 mm wider.".to_string(),
        "Note the first slot the offcut enters with a firm push: that slot's offset is the fit for press joints.".to_string(),
        "Record both numbers with laser_kerf_record so the next job uses them.".to_string(),
    ];
    Ok(KerfCoupon {
        thickness_mm: t,
        width_mm: comb_w,
        height_mm: comb_h + gap + SQUARE_MM,
        slots,
        drawing,
        instructions,
    })
}

/// One measured kerf, as written to `journal/laser_kerf.jsonl`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KerfRecord {
    pub recorded_at: String,
    pub machine: String,
    pub material: String,
    pub thickness_mm: f64,
    pub kerf_mm: f64,
    /// Offset of the comb slot that held, if the fit test was done.
    pub fit_offset_mm: Option<f64>,
    pub note: String,
}

fn journal_path(project_dir: &Path) -> PathBuf {
    project_dir.join("journal").join("laser_kerf.jsonl")
}

fn key(s: &str) -> String {
    s.trim().to_ascii_lowercase()
}

/// What a person measured on the coupon.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct KerfMeasurement {
    pub machine: String,
    pub material: String,
    pub thickness_mm: f64,
    /// Measured side of the calibration square; the kerf is derived from it.
    pub measured_square_mm: Option<f64>,
    /// Kerf given directly, when it was measured another way.
    pub kerf_mm: Option<f64>,
    /// Number of the comb slot that held (1 to 9).
    pub slot: Option<usize>,
    pub note: String,
}

/// Append a measurement to the project's kerf journal.
pub fn record_kerf(project_dir: &Path, m: &KerfMeasurement) -> Result<KerfRecord, String> {
    if !project_dir.is_dir() {
        return Err(format!(
            "project folder not found: {}",
            project_dir.display()
        ));
    }
    if m.material.trim().is_empty() {
        return Err("material is required".to_string());
    }
    let kerf = match (m.kerf_mm, m.measured_square_mm) {
        (Some(k), _) => k,
        (None, Some(sq)) => SQUARE_MM - sq,
        (None, None) => {
            return Err("give measured_square_mm (the 20 mm square) or kerf_mm".to_string())
        }
    };
    // A CO2 laser kerf outside this range is a measuring or typing mistake.
    if !(0.02..=0.6).contains(&kerf) {
        return Err(format!(
            "kerf {kerf:.3} mm is outside the plausible range 0.02 to 0.6 mm; check the measurement"
        ));
    }
    let fit_offset_mm = match m.slot {
        None => None,
        Some(n) if (1..=9).contains(&n) => {
            Some(((-0.30 + 0.05 * (n as f64 - 1.0)) * 1000.0).round() / 1000.0)
        }
        Some(n) => return Err(format!("slot must be 1 to 9, got {n}")),
    };
    let record = KerfRecord {
        recorded_at: chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
        machine: m.machine.trim().to_string(),
        material: m.material.trim().to_string(),
        thickness_mm: m.thickness_mm,
        kerf_mm: (kerf * 1000.0).round() / 1000.0,
        fit_offset_mm,
        note: m.note.trim().to_string(),
    };
    let path = journal_path(project_dir);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let line = serde_json::to_string(&record).map_err(|e| e.to_string())?;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| e.to_string())?;
    writeln!(file, "{line}").map_err(|e| e.to_string())?;
    Ok(record)
}

/// Every record in the project's kerf journal, oldest first. Lines that do not parse are
/// skipped.
#[must_use]
pub fn read_kerf_journal(project_dir: &Path) -> Vec<KerfRecord> {
    std::fs::read_to_string(journal_path(project_dir))
        .map(|text| {
            text.lines()
                .filter_map(|l| serde_json::from_str(l).ok())
                .collect()
        })
        .unwrap_or_default()
}

/// The newest record for this material and thickness (within 0.05 mm); a record for the same
/// machine wins over one for another machine.
#[must_use]
pub fn latest_kerf(
    project_dir: &Path,
    machine: &str,
    material: &str,
    thickness_mm: f64,
) -> Option<KerfRecord> {
    let all = read_kerf_journal(project_dir);
    let matches = |r: &&KerfRecord| {
        key(&r.material) == key(material) && (r.thickness_mm - thickness_mm).abs() <= 0.05
    };
    all.iter()
        .rev()
        .filter(matches)
        .find(|r| key(&r.machine) == key(machine))
        .or_else(|| all.iter().rev().find(matches))
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mc_kerf_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn coupon_has_nine_slots_around_the_thickness_and_a_20_mm_square() {
        let c = kerf_coupon(4.0);
        assert!(c.is_ok(), "{c:?}");
        let Ok(c) = c else { return };
        assert_eq!(c.slots.len(), 9);
        assert_eq!((c.slots[0].number, c.slots[0].width_mm), (1, 3.7));
        assert_eq!((c.slots[6].number, c.slots[6].offset_mm), (7, 0.0));
        assert_eq!(c.slots[8].width_mm, 4.1);
        let comb = &c.drawing.paths[0];
        assert!(comb.closed);
        // Comb area = plate minus the corner notch minus the nine slots.
        let slot_area: f64 = c.slots.iter().map(|s| s.width_mm * 12.0).sum();
        let plate = (16.0 + 12.0 * 9.0) * 22.0;
        assert!((comb.area() - (plate - 8.0 - slot_area)).abs() < 1e-6);
        assert!((c.drawing.paths[1].area() - 400.0).abs() < 1e-9);
        assert!(!c.drawing.paths[2].closed);
    }

    #[test]
    fn coupon_refuses_stock_it_cannot_test() {
        assert!(kerf_coupon(0.1).is_err());
        assert!(kerf_coupon(f64::NAN).is_err());
    }

    #[test]
    fn kerf_comes_from_the_measured_square_and_the_latest_record_wins() {
        let dir = scratch("journal");
        let mut m = KerfMeasurement {
            machine: "Speedy 400".to_string(),
            material: "Birch plywood".to_string(),
            thickness_mm: 4.0,
            measured_square_mm: Some(19.84),
            slot: Some(5),
            ..KerfMeasurement::default()
        };
        let first = record_kerf(&dir, &m);
        assert!(first.is_ok(), "{first:?}");
        if let Ok(r) = &first {
            assert!((r.kerf_mm - 0.16).abs() < 1e-9);
            assert_eq!(r.fit_offset_mm, Some(-0.1));
        }
        m.measured_square_mm = Some(19.80);
        m.machine = "Q500".to_string();
        assert!(record_kerf(&dir, &m).is_ok());

        // Same machine wins over a newer record from another machine.
        let speedy = latest_kerf(&dir, "speedy 400", "birch plywood", 4.02);
        assert!(speedy.is_some_and(|r| (r.kerf_mm - 0.16).abs() < 1e-9));
        // Unknown machine: the newest record for the material.
        let other = latest_kerf(&dir, "", "Birch plywood", 4.0);
        assert!(other.is_some_and(|r| (r.kerf_mm - 0.2).abs() < 1e-9));
        assert!(latest_kerf(&dir, "", "Birch plywood", 6.0).is_none());
        assert_eq!(read_kerf_journal(&dir).len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn implausible_measurements_are_refused() {
        let dir = scratch("refuse");
        let base = KerfMeasurement {
            material: "MDF".to_string(),
            thickness_mm: 3.0,
            ..KerfMeasurement::default()
        };
        // 20.0 measured means zero kerf: the square was not cut by this laser.
        let zero = record_kerf(
            &dir,
            &KerfMeasurement {
                measured_square_mm: Some(20.0),
                ..base.clone()
            },
        );
        assert!(zero.is_err_and(|e| e.contains("plausible range")));
        assert!(record_kerf(&dir, &base).is_err_and(|e| e.contains("measured_square_mm")));
        let slot = record_kerf(
            &dir,
            &KerfMeasurement {
                kerf_mm: Some(0.15),
                slot: Some(12),
                ..base
            },
        );
        assert!(slot.is_err_and(|e| e.contains("slot must be 1 to 9")));
        assert!(read_kerf_journal(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
