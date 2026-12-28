//! The home city through the real program, with a settings folder of its own.
#![allow(clippy::expect_used)]

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

fn run(settings: &Path, args: &[&str]) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_makercraft-mcp"))
        .args(args)
        .env("APPDATA", settings)
        .env("HOME", settings)
        .env("MAKERCRAFT_PACKS_DIR", settings.join("packs"))
        .output()
        .expect("run");
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    serde_json::from_str(&text).unwrap_or(Value::String(text))
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
    std::fs::write(path, text).expect("write");
}

#[test]
fn the_planner_follows_the_home_city() {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("makercraft-home-city-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let project = dir.join("project");
    write(
        &project.join("demo/pack.toml"),
        "kind = \"build\"\nid = \"demo\"\ntitle = \"Demo\"\nversion = \"0.1.0\"\n",
    );
    write(
        &project.join("demo/build.toml"),
        "status = \"design\"\nassemblies = [\"frame\"]\n",
    );
    write(
        &project.join("demo/assemblies/frame.toml"),
        "title = \"Frame\"\n\n[[part]]\nname = \"lid\"\nqty = 1\nprocess = \"laser\"\n",
    );
    write(
        &dir.join("packs/lyon/pack.toml"),
        "kind = \"city\"\nid = \"lyon\"\ntitle = \"Lyon\"\nversion = \"0.1.0\"\n",
    );
    write(
        &dir.join("packs/lyon/spaces/a.toml"),
        "title = \"Atelier\"\n[[fact]]\nkey = \"laser\"\nvalue = \"yes\"\nsource = \"s\"\nchecked = \"2026-12-28\"\nconfidence = \"unconfirmed\"\n",
    );
    let project = project.to_string_lossy().to_string();
    let plan = |more: &[&str]| {
        let mut args = vec!["build", "plan", "--dir", project.as_str()];
        args.extend_from_slice(more);
        run(&dir, &args)
    };

    // Nothing chosen: no city, and it says so.
    let none = plan(&[]);
    assert!(none["city_id"].is_null(), "{none}");
    assert!(none["city_note"].is_string());
    assert_eq!(none["unresolved_parts"].as_array().map(Vec::len), Some(1));

    let list = run(&dir, &["city", "list"]);
    assert_eq!(list["chosen"], false);
    // Lyon beside the prepared Vienna, London, Paris and New York.
    assert_eq!(list["cities"].as_array().map(Vec::len), Some(5), "{list}");

    assert_eq!(run(&dir, &["city", "home", "atlantis"])["saved"], false);
    assert_eq!(run(&dir, &["city", "home", "lyon"])["saved"], true);
    let lyon = plan(&[]);
    assert_eq!(lyon["city_id"], "lyon", "{lyon}");
    assert_eq!(lyon["routes"][0]["location"], "Atelier");
    assert_eq!(lyon["routes"][0]["ask_first"], true);
    assert_eq!(run(&dir, &["city", "show"])["id"], "lyon");

    assert_eq!(plan(&["--city", "vienna"])["city_id"], "vienna");
    assert!(plan(&["--city", "nowhere"])["error"].is_string());

    assert_eq!(run(&dir, &["city", "home", "none"])["saved"], true);
    assert!(plan(&[])["city_id"].is_null());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_someone_saw_can_be_kept_shared_and_taken_in() {
    let base = std::env::temp_dir().join(format!("makercraft-seen-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (anna, ben) = (base.join("anna"), base.join("ben"));
    let out = base.join("out").to_string_lossy().to_string();
    let say = [
        "city",
        "seen",
        "metalab",
        "laser",
        "--city",
        "vienna",
        "--value",
        "Two lasers",
    ];
    let looked = run(&anna, &say);
    assert_eq!(looked["saved"], false, "{looked}");
    assert_eq!(looked["now"]["confidence"], "on-site");
    assert!(!anna.join("packs/.corrections").exists());
    let confirmed: Vec<&str> = say.iter().copied().chain(["--confirm"]).collect();
    assert_eq!(run(&anna, &confirmed)["saved"], true);

    let sent = run(
        &anna,
        &["city", "export", &out, "--id", "vienna", "--confirm"],
    );
    assert_eq!(sent["seen_on_site"], 1, "{sent}");
    let folder = sent["folder"].as_str().expect("folder");
    let look = run(&ben, &["city", "import", folder]);
    assert_eq!(look["saved"], false, "{look}");
    assert_eq!(look["taken"][0]["fact"]["value"], "Two lasers");
    assert_eq!(
        run(&ben, &["city", "import", folder, "--confirm"])["saved"],
        true
    );
    assert_eq!(
        run(&ben, &["city", "show", "vienna"])["fact_summary"]["on_site"],
        1
    );
    let undo = [
        "city",
        "seen",
        "metalab",
        "laser",
        "--city",
        "vienna",
        "--undo",
        "--confirm",
    ];
    assert_eq!(run(&ben, &undo)["taken_back"], true);
    assert_eq!(
        run(&ben, &["city", "show", "vienna"])["fact_summary"]["on_site"],
        0
    );
    let _ = std::fs::remove_dir_all(&base);
}
