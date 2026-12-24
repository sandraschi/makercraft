//! Integration tests for E16 Agentic Workflows, E14 Onboarding Probe, and E4 G-code Engine v2.

use makercraft_core::gcode_v2::{analyze_layers, diff_gcode};
use makercraft_core::onboarding::run_onboarding_probe;
use makercraft_core::workflows::{builtin_workflows, plan_json};

#[test]
fn workflows_are_dry_run_and_flag_confirm_checkpoints() {
    let all = builtin_workflows();
    assert!(all.len() >= 4);
    let plan = plan_json("geometry_to_checked_plates", "/tmp/build");
    assert_eq!(plan["dry_run"], true);
    assert!(plan["confirm_checkpoints"]
        .as_array()
        .is_some_and(|a| !a.is_empty()));

    let bad = plan_json("nonexistent_wf", "");
    assert!(bad["error"].as_str().is_some());
}

#[test]
fn onboarding_probe_never_panics_and_reports_usable_without_llm() {
    let rep = run_onboarding_probe();
    assert!(rep.app_usable_without_llm);
    assert!(rep.tools.len() >= 10);
    assert!(rep.tools.iter().any(|t| t.name == "stencilcraft-cli"));
    assert!(rep.city_packs.contains(&"vienna".to_string()));
}

#[test]
fn gcode_v2_computes_per_layer_stats_and_diffs_two_programs() {
    let g1 = "\
G90
M82
G0 Z0.2 F3000
G1 X50 Y0 E2.5 F1200
G1 X50 Y50 E5.0 F1200
G0 Z0.4 F3000
G1 X0 Y50 E7.5 F1200
";
    let g2 = "\
G90
M82
G0 Z0.2 F3000
G1 X50 Y0 E2.5 F1200
G1 X50 Y50 E5.0 F1200
G0 Z0.4 F3000
G1 X0 Y50 E7.5 F1200
G0 Z0.6 F3000
G1 X0 Y0 E10.0 F1200
";
    let stats = analyze_layers(g1);
    assert_eq!(stats.layer_count, 2);
    assert!((stats.total_extrusion_mm - 150.0).abs() < 0.1);
    assert!((stats.total_filament_e_mm - 7.5).abs() < 0.01);

    let same = diff_gcode(g1, g1);
    assert!(same.identical);
    assert_eq!(same.differing_lines_count, 0);

    let d = diff_gcode(g1, g2);
    assert!(!d.identical);
    assert_eq!(d.layers_a, 2);
    assert_eq!(d.layers_b, 3);
    assert!((d.filament_delta_mm - 2.5).abs() < 0.01);
}
