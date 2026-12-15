//! Build Book (E11) & City-Pack Capability Planner (E9 slice 1) integration tests.

use makercraft_core::bench::GearTier;
use makercraft_core::build_book::{book_json, generate_build_book};
use makercraft_core::builds::load_build;
use makercraft_core::packs::{load_layers, PackKind};
use makercraft_core::planner::{plan_build_capabilities, plan_json};
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("makercraft-e9e11-{}-{name}", std::process::id()));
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
fn build_book_renders_markdown_and_only_writes_when_confirmed() {
    let root = scratch("book");
    let b = root.join("box");
    write(
        &b.join("pack.toml"),
        "kind = \"build\"\nid = \"box\"\ntitle = \"Test Box\"\nversion = \"0.1.0\"\n",
    );
    write(
        &b.join("build.toml"),
        "status = \"design\"\nsummary = \"A small test box.\"\nassemblies = [\"body\"]\n",
    );
    write(
        &b.join("assemblies/body.toml"),
        "title = \"Body\"\n\n[[part]]\nname = \"shell\"\nqty = 2\nprocess = \"print\"\nmaterial = \"PETG\"\n",
    );

    let dir_str = root.to_string_lossy().to_string();
    let preview = book_json(&dir_str, "box", "prusa-mk4s", "BUILD_BOOK.md", false);
    assert!(preview["markdown"]
        .as_str()
        .unwrap_or("")
        .contains("# Test Box - Build Book"));
    assert!(preview["written_path"].is_null());
    assert!(!b.join("BUILD_BOOK.md").exists());

    let written = book_json(&dir_str, "box", "prusa-mk4s", "BUILD_BOOK.md", true);
    assert!(written["written_path"].as_str().is_some(), "{written}");
    assert!(b.join("BUILD_BOOK.md").is_file());

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn capability_planner_routes_build_using_builtin_vienna_and_custom_second_city_data() {
    let root = scratch("planner");
    // Build with print (home), saw (makerspace wood shop), laser (makerspace laser), and buy.
    let b = root.join("demo-build");
    write(
        &b.join("pack.toml"),
        "kind = \"build\"\nid = \"demo-build\"\ntitle = \"Demo\"\nversion = \"0.1.0\"\n",
    );
    write(
        &b.join("build.toml"),
        "status = \"design\"\nassemblies = [\"frame\"]\n",
    );
    write(
        &b.join("assemblies/frame.toml"),
        "title = \"Frame\"\n\n\
[[part]]\nname = \"bracket\"\nqty = 4\nprocess = \"print\"\n\n\
[[part]]\nname = \"plywood base\"\nqty = 1\nprocess = \"saw\"\n\n\
[[part]]\nname = \"acrylic lid\"\nqty = 1\nprocess = \"laser\"\nsource = \"dxf/lid.dxf\"\n",
    );
    write(&b.join("dxf/lid.dxf"), "0\nEOF\n");

    // Second city pack loaded purely from data (no Rust change).
    let graz = root.join("graz");
    write(
        &graz.join("pack.toml"),
        "kind = \"city\"\nid = \"graz\"\ntitle = \"Graz\"\nversion = \"0.1.0\"\n",
    );
    write(
        &graz.join("spaces/murwerk.toml"),
        "title = \"Murwerk Graz\"\n\n\
[[fact]]\nkey = \"laser_cutter\"\nvalue = \"100W CO2 Laser; Laser briefing required\"\nsource = \"https://example.org/murwerk\"\nchecked = \"2026-12-15\"\nconfidence = \"published\"\n\n\
[[fact]]\nkey = \"wood_workshop_briefing\"\nvalue = \"Wood workshop requires Wood Safety briefing\"\nsource = \"https://example.org/murwerk\"\nchecked = \"2026-12-15\"\nconfidence = \"published\"\n",
    );

    let (reg, _) = load_layers(Some(&root));
    let build_pack = reg
        .by_kind(PackKind::Build)
        .into_iter()
        .find(|p| p.manifest.id == "demo-build");
    let vienna = reg
        .by_kind(PackKind::City)
        .into_iter()
        .find(|p| p.manifest.id == "vienna");
    let graz_pack = reg
        .by_kind(PackKind::City)
        .into_iter()
        .find(|p| p.manifest.id == "graz");

    assert!(build_pack.is_some());
    assert!(vienna.is_some());
    assert!(graz_pack.is_some());

    if let (Some(bp), Some(vp), Some(gp)) = (build_pack, vienna, graz_pack) {
        let build_res = load_build(bp);
        assert!(build_res.is_ok(), "{build_res:?}");
        if let Ok(build) = build_res {
            let book = generate_build_book(bp, &build, "printer");
            assert!(book.is_ok());

            let plan_vienna =
                plan_build_capabilities("demo-build", &build, Some(vp), GearTier::HomeDen);
            assert_eq!(plan_vienna.city_id.as_deref(), Some("vienna"));
            assert!(plan_vienna.unresolved_parts.is_empty());
            assert!(plan_vienna
                .briefings_to_book
                .iter()
                .any(|b| b.contains("ASU Holz")));
            assert!(plan_vienna
                .files_for_makerspace_usb
                .contains(&"dxf/lid.dxf".to_string()));

            // Second city works from data alone!
            let plan_graz =
                plan_build_capabilities("demo-build", &build, Some(gp), GearTier::HomeDen);
            assert_eq!(plan_graz.city_id.as_deref(), Some("graz"));
            assert!(plan_graz.unresolved_parts.is_empty());
            assert!(plan_graz
                .routes
                .iter()
                .any(|r| r.location == "Murwerk Graz"));
        }
    }

    let j = plan_json(&root.to_string_lossy(), "demo-build", "graz", "home_den");
    assert_eq!(j["city_id"], "graz", "{j}");

    let _ = std::fs::remove_dir_all(&root);
}
