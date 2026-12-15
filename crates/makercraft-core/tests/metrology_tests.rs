//! First-article metrology & "one before many" batch guard tests (roadmap E8 slice 1).

use makercraft_core::builds::{Assembly, Part, Process};
use makercraft_core::metrology::{
    check_batch_readiness, compensation_hints, read_measurements, record_measurement,
    MeasurementKind,
};
use std::path::PathBuf;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("makercraft-metro-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

#[test]
fn printing_28_spacers_is_blocked_until_one_measured_spacer_fits() {
    let root = scratch("one_before_many");
    let pivot = Assembly {
        id: "pivot".to_string(),
        title: "Pivot".to_string(),
        summary: String::new(),
        parts: vec![Part {
            name: "spacer_short".to_string(),
            qty: 28,
            process: Process::Print,
            source: Some("stl/spacer_short.stl".to_string()),
            material: Some("PETG".to_string()),
            size: None,
            place: None,
            note: None,
            optional: false,
        }],
    };

    // Before any measurement: blocked.
    let before = check_batch_readiness(&root, &pivot);
    assert!(before.is_ok(), "{before:?}");
    if let Ok(rep) = before {
        assert!(!rep.ready_for_batch);
        assert_eq!(rep.blocked_parts.len(), 1);
    }

    // Record a tight first article (8.0 mm nominal bore measured at 7.78 mm -> does NOT fit).
    let tight = record_measurement(
        &root,
        "pivot",
        "spacer_short",
        "prusa_mk4s",
        "PETG",
        MeasurementKind::HoleDiameter,
        8.0,
        7.78,
        0.10,
        None,
        "too tight on 8mm steel rod",
    );
    assert!(tight.is_ok(), "{tight:?}");
    if let Ok(rec) = tight {
        assert!(!rec.fits);
        assert!((rec.delta_mm - (-0.22)).abs() < 0.001);
    }
    let still_blocked = check_batch_readiness(&root, &pivot);
    assert!(still_blocked.is_ok());
    if let Ok(rep) = still_blocked {
        assert!(
            !rep.ready_for_batch,
            "failing measurement must not unblock batch"
        );
    }

    // Compensation hint should suggest positive XY hole compensation.
    let recs = read_measurements(&root).unwrap_or_default();
    let hints = compensation_hints(&recs);
    assert_eq!(hints.len(), 1);
    assert!(hints[0].suggested_xy_comp_mm > 0.09);
    assert!(hints[0].advice.contains("XY Hole Compensation"));

    // After applying compensation, record passing first article (8.04 mm -> fits 8mm rod!).
    let ok_rec = record_measurement(
        &root,
        "pivot",
        "spacer_short",
        "prusa_mk4s",
        "PETG",
        MeasurementKind::HoleDiameter,
        8.0,
        8.04,
        0.10,
        None,
        "slides cleanly on 8mm rod",
    );
    assert!(ok_rec.is_ok(), "{ok_rec:?}");
    if let Ok(rec) = ok_rec {
        assert!(rec.fits);
    }

    let after = check_batch_readiness(&root, &pivot);
    assert!(after.is_ok());
    if let Ok(rep) = after {
        assert!(
            rep.ready_for_batch,
            "passing first article must unblock batch"
        );
        assert!(rep.blocked_parts.is_empty());
        assert_eq!(rep.cleared_parts.len(), 1);
    }

    let _ = std::fs::remove_dir_all(&root);
}
