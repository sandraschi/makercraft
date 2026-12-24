//! Laser Workbench (E12 slice 1) & Build-Driven Kanban (E15 slice 1) integration tests.

use makercraft_core::builds::load_build;
use makercraft_core::gates::{run_gate, GateId};
use makercraft_core::kanban::{derive_build_kanban, KanbanColumn};
use makercraft_core::laser::{check_laser_material, preflight_laser_file, MaterialSafety};
use makercraft_core::packs::{load_layers, PackKind};
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("makercraft-e12e15-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, text);
}

#[test]
fn laser_workbench_refuses_pvc_abs_polycarbonate_and_allows_birch_plywood() {
    for bad in [
        "PVC sheet",
        "vinyl sticker",
        "ABS enclosure",
        "Polycarbonate 3mm",
        "FR4 PCB",
    ] {
        let rep = check_laser_material(bad);
        assert_eq!(
            rep.safety,
            MaterialSafety::Forbidden,
            "expected forbidden for {bad}"
        );
    }
    let ply = check_laser_material("4mm birch plywood");
    assert_eq!(ply.safety, MaterialSafety::Allowed);
    assert!(ply.typical_kerf_mm.is_some());

    let mystery = check_laser_material("unlabeled mystery polymer");
    assert_eq!(mystery.safety, MaterialSafety::Unknown);
}

#[test]
fn laser_preflight_refuses_pvc_and_unconverted_svg_text_and_produces_job_card_for_clean_svg() {
    let root = scratch("laser");
    let clean_svg = root.join("box.svg");
    write(
        &clean_svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"200mm\" height=\"120mm\"><path d=\"M0 0 L100 0\" stroke=\"#FF0000\" stroke-width=\"0.01\"/></svg>",
    );

    // PVC must be refused with no job card.
    let pvc = preflight_laser_file(&clean_svg, "PVC", 3.0, "happylab_laser");
    assert!(pvc.is_ok());
    if let Ok(r) = pvc {
        assert!(!r.ok);
        assert!(r.job_card_markdown.is_none());
        assert!(r.errors.iter().any(|e| e.contains("FORBIDDEN")));
    }

    // Birch plywood on clean SVG passes and emits a job card.
    let ok = preflight_laser_file(&clean_svg, "birch plywood", 4.0, "happylab_laser");
    assert!(ok.is_ok(), "{ok:?}");
    if let Ok(r) = ok {
        assert!(r.ok, "{r:?}");
        assert!(r.fits_bed);
        assert!(r
            .job_card_markdown
            .as_deref()
            .unwrap_or("")
            .contains("# Laser Job Card"));
    }

    // Live <text> in SVG must fail preflight.
    let text_svg = root.join("label.svg");
    write(
        &text_svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100mm\" height=\"50mm\"><text x=\"10\" y=\"20\">Hello</text></svg>",
    );
    let bad_text = preflight_laser_file(&text_svg, "cast acrylic", 3.0, "happylab_laser");
    assert!(bad_text.is_ok());
    if let Ok(r) = bad_text {
        assert!(!r.ok);
        assert!(r.errors.iter().any(|e| e.contains("<text>")));
    }

    let _ = std::fs::remove_dir_all(&root);
}

/// The size must come from the `<svg>` tag itself: an `<?xml ?>` line, a doctype or a
/// `stroke-width` attribute in front of it used to hide the real size, and an unread size
/// counted as fitting the bed.
#[test]
fn laser_preflight_refuses_oversized_svg_whatever_comes_before_its_size() {
    let root = scratch("laser-bed");
    let cases = [
        ("bare", "<svg width=\"9000mm\" height=\"9000mm\"></svg>"),
        (
            "xml-line",
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg width=\"9000mm\" height=\"9000mm\"></svg>",
        ),
        (
            "doctype",
            "<?xml version=\"1.0\"?>\n<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \"x.dtd\">\n<svg\n width=\"9000mm\"\n height=\"9000mm\"></svg>",
        ),
        (
            "stroke-width",
            "<svg stroke-width=\"1\" width=\"9000mm\" height=\"9000mm\"></svg>",
        ),
        (
            "single-quotes",
            "<?xml version='1.0'?><svg width='9000mm' height='9000mm'></svg>",
        ),
    ];
    for (name, svg) in cases {
        let path = root.join(format!("{name}.svg"));
        write(&path, svg);
        let rep = preflight_laser_file(&path, "birch plywood", 4.0, "happylab_laser");
        assert!(rep.is_ok(), "{name}: {rep:?}");
        if let Ok(r) = rep {
            assert_eq!(r.width_mm, Some(9000.0), "{name}");
            assert!(!r.fits_bed, "{name}");
            assert!(!r.ok, "{name}");
            assert!(r.job_card_markdown.is_none(), "{name}");
        }
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn build_kanban_moves_assembly_from_backlog_to_in_progress_and_flags_stale_as_blocked() {
    let root = scratch("kanban");
    let b = root.join("jig");
    write(
        &b.join("pack.toml"),
        "kind = \"build\"\nid = \"jig\"\ntitle = \"Router Jig\"\nversion = \"0.1.0\"\n",
    );
    write(
        &b.join("build.toml"),
        "status = \"design\"\nassemblies = [\"plate\"]\n",
    );
    write(
        &b.join("assemblies/plate.toml"),
        "title = \"Plate\"\n\n[[part]]\nname = \"base\"\nqty = 1\nprocess = \"laser\"\nsource = \"dxf/base.dxf\"\n",
    );
    write(
        &b.join("dxf/base.dxf"),
        "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n50\n21\n0\n0\nENDSEC\n0\nEOF\n",
    );

    let (reg, _) = load_layers(Some(&root));
    let pack = reg
        .by_kind(PackKind::Build)
        .into_iter()
        .find(|p| p.manifest.id == "jig");
    assert!(pack.is_some());
    if let Some(bp) = pack {
        let build_res = load_build(bp);
        assert!(build_res.is_ok());
        if let Ok(build) = build_res {
            // Initially Backlog
            let k1 = derive_build_kanban(bp, &build);
            assert!(k1.is_ok());
            if let Ok(board) = k1 {
                assert_eq!(board.backlog.len(), 1);
                assert_eq!(board.backlog[0].column, KanbanColumn::Backlog);
            }

            // Pass geometry_ready -> moves to InProgress
            let run = run_gate(bp, &build, "plate", GateId::GeometryReady);
            assert!(run.is_ok(), "{run:?}");
            let k2 = derive_build_kanban(bp, &build);
            assert!(k2.is_ok());
            if let Ok(board) = k2 {
                assert_eq!(board.in_progress.len(), 1);
                assert_eq!(board.in_progress[0].passing_gates, 1);
            }

            // Edit DXF -> geometry_ready turns Stale -> card moves to BlockedOrStale
            write(
                &b.join("dxf/base.dxf"),
                "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n80\n21\n0\n0\nENDSEC\n0\nEOF\n",
            );
            let k3 = derive_build_kanban(bp, &build);
            assert!(k3.is_ok());
            if let Ok(board) = k3 {
                assert_eq!(board.blocked_or_stale.len(), 1);
                assert!(board.blocked_or_stale[0].next_action.contains("stale"));
            }
        }
    }

    let _ = std::fs::remove_dir_all(&root);
}
