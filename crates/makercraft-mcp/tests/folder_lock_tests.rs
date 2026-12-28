//! The folder lock (`--allow-path`) and the confirm rules, through the real MCP server, with a
//! home, settings and temp folder of their own.
#![allow(clippy::expect_used)]

use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const DXF: &str = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\nCUT\n10\n0\n20\n0\n11\n40\n21\n0\n0\nLINE\n8\nCUT\n10\n40\n20\n0\n11\n40\n21\n40\n0\nLINE\n8\nCUT\n10\n40\n20\n40\n11\n0\n21\n0\n0\nENDSEC\n0\nEOF\n";

struct Bench {
    base: PathBuf,
}

impl Bench {
    /// `base/ok` is allowed, `base/other` is not.
    fn new(name: &str) -> Self {
        // Not the temp folder: on GitHub its path holds a short name (RUNNER~1), which is refused.
        let base = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("folder-lock-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        for dir in ["ok", "other", "home", "tmp"] {
            std::fs::create_dir_all(base.join(dir)).expect("dir");
        }
        std::fs::write(base.join("ok/a.dxf"), DXF).expect("write");
        std::fs::write(base.join("other/secret.dxf"), DXF).expect("write");
        Self { base }
    }

    fn at(&self, rel: &str) -> String {
        self.base.join(rel).to_string_lossy().into_owned()
    }

    fn command(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_makercraft-mcp"));
        cmd.current_dir(self.base.join("other"))
            .env("USERPROFILE", self.base.join("home"))
            .env("HOME", self.base.join("home"))
            .env("APPDATA", self.base.join("home"))
            .env("LOCALAPPDATA", self.base.join("home"))
            .env_remove("CODEX_HOME")
            .env_remove("XDG_CONFIG_HOME")
            .env("TEMP", self.base.join("tmp"))
            .env("TMP", self.base.join("tmp"))
            .env("TMPDIR", self.base.join("tmp"))
            .env("MAKERCRAFT_PACKS_DIR", self.base.join("home/packs"))
            .env_remove("MAKERCRAFT_CAPTURE_DIR");
        cmd
    }

    fn talk(&self, options: &[&str], calls: &[(&str, Value)]) -> Vec<(bool, String)> {
        let mut child = self
            .command()
            .arg("mcp")
            .args(options)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("start");
        let mut lines = String::new();
        for (id, (name, args)) in calls.iter().enumerate() {
            let call = json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
                "params": {"name": name, "arguments": args}});
            lines.push_str(&format!("{call}\n"));
        }
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(lines.as_bytes())
            .expect("send");
        let out = child.wait_with_output().expect("end");
        let answers: Vec<(bool, String)> = String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter(|v| v["id"].is_number())
            .map(|v| {
                let text = v["result"]["content"][0]["text"].as_str().unwrap_or("");
                (v["result"]["isError"] == true, text.to_string())
            })
            .collect();
        assert_eq!(answers.len(), calls.len(), "one answer for each call");
        answers
    }

    fn locked(&self, calls: &[(&str, Value)]) -> Vec<(bool, String)> {
        let ok = self.at("ok");
        self.talk(&["--require-allow-path", "--allow-path", &ok], calls)
    }

    /// Every file under the bench, with forward slashes.
    fn files(&self) -> Vec<String> {
        fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).expect("list").flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, base, out);
                } else if let Ok(rel) = path.strip_prefix(base) {
                    out.push(rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.base, &self.base, &mut out);
        out.sort();
        out
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

#[test]
fn nothing_outside_the_folder_is_read_or_written() {
    let b = Bench::new("refuse");
    let before = b.files();
    let ok = b.at("ok");
    let good = b.at("ok/a.dxf");
    let hidden = format!("{good}#x/../../other/secret.dxf");
    let mill = |file: &str, out: &str| json!({"file": file, "tool": "em_3_175_2f", "stock": "plywood", "depth_mm": 3.0, "out": out, "confirm": true});
    let calls = [
        ("dxf_inspect", json!({"path": b.at("other/secret.dxf")})),
        ("dxf_inspect", json!({"path": "secret.dxf"})),
        (
            "dxf_inspect",
            json!({"path": "http://../../other/secret.dxf"}),
        ),
        ("cam_mill", mill(&good, "http://../../other/x.nc")),
        ("cam_mill", mill(&good, "x.nc")),
        ("cam_mill", mill(&hidden, &b.at("ok/x.nc"))),
        (
            "laser_job",
            json!({"file": hidden, "material": "plywood", "confirm": true}),
        ),
        (
            "makerspace_pack",
            json!({"project_dir": ok, "out_dir": "pack", "confirm": true}),
        ),
        (
            "makerspace_pack",
            json!({"project_dir": ok, "confirm": true}),
        ),
        ("job_queue_list", json!({})),
        ("job_queue_add", json!({"title": "t"})),
        (
            "job_queue_add",
            json!({"title": "t", "dir": b.at("other/new")}),
        ),
        (
            "instrument_capture",
            json!({"source": "oscilloscope", "confirm": true}),
        ),
        ("logic_usb", json!({"driver": "d", "cli": "x.exe"})),
        (
            "mcu_flash_uf2",
            json!({"uf2_path": b.at("ok/a.dxf"), "confirm": true}),
        ),
        ("laser_kerf_list", json!({})),
        ("city_set_home", json!({"id": "vienna"})),
        (
            "city_seen",
            json!({"city": "vienna", "space": "metalab", "key": "laser", "value": "gone", "confirm": true}),
        ),
        (
            "geometry_regenerate",
            json!({"dir": ok, "script": "a.py", "params": {"out": b.at("other/x.stl")}}),
        ),
        (
            "geometry_regenerate",
            json!({"dir": ok, "script": "a.py", "params": {"out": "../other/x.stl"}}),
        ),
        (
            "geometry_regenerate",
            json!({"dir": ok, "script": "a.py", "params": {"out=../other/x.stl": "1"}}),
        ),
        (
            "laser_box",
            json!({"width_mm": 80, "depth_mm": 60, "height_mm": 40, "thickness_mm": 3,
                "out_dir": b.at("ok/../other"), "confirm": true}),
        ),
    ];
    std::fs::write(b.base.join("ok/a.py"), "print(1)\n").expect("write");
    for ((name, args), (failed, text)) in calls.iter().zip(b.locked(&calls)) {
        assert!(failed, "{name} {args} was let through: {text}");
        // Refused by the lock, not by chance. `a.dxf#x/..` is a real path on Windows only;
        // elsewhere the lock finds nothing there.
        let nowhere = !cfg!(windows) && args["file"] == hidden.as_str();
        assert!(
            ["outside", "locked", "refused", "resolved", "parameter"]
                .iter()
                .any(|w| text.contains(w))
                || (nowhere && text.contains("No such file")),
            "{name} {args}: {text}"
        );
    }
    std::fs::remove_file(b.base.join("ok/a.py")).expect("remove");
    assert_eq!(b.files(), before);
}

#[cfg(windows)]
fn link_folder(at: &Path, to: &Path) {
    // A junction: unlike a symlink it needs no special rights.
    let native = |p: &Path| p.to_string_lossy().replace('/', "\\");
    let done = Command::new("cmd")
        .args(["/c", "mklink", "/J", &native(at), &native(to)])
        .output()
        .expect("mklink");
    assert!(done.status.success(), "{done:?}");
}

#[cfg(unix)]
fn link_folder(at: &Path, to: &Path) {
    std::os::unix::fs::symlink(to, at).expect("link");
}

#[test]
fn a_link_in_the_folder_does_not_lead_out() {
    let b = Bench::new("links");
    let record = json!({"dir": b.at("ok"), "title": "t"});
    std::fs::create_dir_all(b.base.join("ok/real")).expect("dir");
    link_folder(&b.base.join("ok/inner"), &b.base.join("ok/real"));
    let inside = b.locked(&[("job_queue_list", json!({"dir": b.at("ok")}))]);
    assert!(!inside[0].0, "a link that stays inside is fine: {inside:?}");

    // Two allowed folders: the link in the first leads to the second, whose link leads out.
    std::fs::create_dir_all(b.base.join("ok2/deep")).expect("dir");
    std::fs::create_dir_all(b.base.join("ok3")).expect("dir");
    link_folder(&b.base.join("ok3/loop"), &b.base.join("ok3"));
    link_folder(&b.base.join("ok3/journal"), &b.base.join("ok2"));
    let two = ["--allow-path", &b.at("ok2"), "--allow-path", &b.at("ok3")];
    let list = [("job_queue_list", json!({"dir": b.at("ok3")}))];
    assert!(!b.talk(&two, &list)[0].0, "a loop inside is fine");
    link_folder(&b.base.join("ok2/deep/out"), &b.base.join("other"));
    let (failed, text) = b.talk(&two, &list).remove(0);
    assert!(failed && text.contains("is a link"), "{text}");

    link_folder(&b.base.join("ok/journal"), &b.base.join("other"));
    let answers = b.locked(&[
        ("job_queue_add", record),
        ("project_inspect", json!({"dir": b.at("ok")})),
    ]);
    for (failed, text) in &answers {
        assert!(*failed && text.contains("is a link"), "{text}");
    }
    let other = std::fs::read_dir(b.base.join("other"))
        .expect("list")
        .count();
    assert_eq!(other, 1);
    // Take the links away first, so cleaning up cannot follow them.
    for link in [
        "ok/journal",
        "ok/inner",
        "ok2/deep/out",
        "ok3/journal",
        "ok3/loop",
    ] {
        let at = b.base.join(link);
        if cfg!(windows) {
            std::fs::remove_dir(at).expect("unlink");
        } else {
            std::fs::remove_file(at).expect("unlink");
        }
    }
}

#[test]
fn a_build_in_the_users_own_folder_is_outside_too() {
    let b = Bench::new("builds");
    for place in ["home/packs/mine", "ok/packs/yours"] {
        let dir = b.base.join(place);
        std::fs::create_dir_all(dir.join("assemblies")).expect("dir");
        let id = dir
            .file_name()
            .expect("name")
            .to_string_lossy()
            .into_owned();
        std::fs::write(
            dir.join("pack.toml"),
            format!("kind = \"build\"\nid = \"{id}\"\ntitle = \"T\"\nversion = \"0.1.0\"\n"),
        )
        .expect("write");
        std::fs::write(
            dir.join("build.toml"),
            "status = \"design\"\nassemblies = [\"frame\"]\n",
        )
        .expect("write");
        std::fs::write(
            dir.join("assemblies/frame.toml"),
            "title = \"Frame\"\n\n[[part]]\nname = \"lid\"\nqty = 1\nprocess = \"laser\"\n",
        )
        .expect("write");
    }
    let dir = b.at("ok/packs");
    let answers = b.locked(&[
        (
            "build_book",
            json!({"dir": dir, "id": "mine", "confirm": true}),
        ),
        ("build_book", json!({"id": "mine", "confirm": true})),
        (
            "gate_run",
            json!({"dir": dir, "id": "mine", "assembly": "frame", "gate": "printable"}),
        ),
        (
            "build_book",
            json!({"dir": dir, "id": "yours", "confirm": true}),
        ),
    ]);
    for (failed, text) in answers.iter().take(3) {
        assert!(*failed && text.contains("outside"), "{text}");
    }
    assert!(
        answers.last().is_some_and(|(failed, _)| !failed),
        "{answers:?}"
    );
    assert!(b.base.join("ok/packs/yours/BUILD_BOOK.md").is_file());
    assert!(!b.base.join("home/packs/mine/BUILD_BOOK.md").exists());
}

#[test]
fn work_inside_the_folder_goes_on() {
    let b = Bench::new("allow");
    let ok = b.at("ok");
    let answers = b.locked(&[
        ("dxf_inspect", json!({"path": b.at("ok/a.dxf")})),
        ("job_queue_list", json!({"dir": ok})),
        ("job_queue_add", json!({"dir": ok, "title": "Lid"})),
        ("job_queue_list", json!({"dir": ok})),
        (
            "makerspace_pack",
            json!({"project_dir": ok, "out_dir": b.at("ok/usb/stick"), "confirm": true}),
        ),
        (
            "instrument_capture",
            json!({"source": "oscilloscope", "dir": b.at("ok/captures"), "confirm": true}),
        ),
        ("build_plan", json!({"id": "nothing"})),
        ("status", json!({})),
    ]);
    for (i, (failed, text)) in answers.iter().enumerate() {
        assert_eq!(*failed, i == 6, "call {i}: {text}");
    }
    assert!(answers[1].1.contains("\"count\": 0"));
    assert!(answers[3].1.contains("Lid"));
    let files = b.files();
    assert!(files.contains(&"ok/usb/stick/MAKERSPACE_CHECKLIST.md".to_string()));
    assert!(files.contains(&"ok/captures/oscilloscope.json".to_string()));
    assert!(
        files
            .iter()
            .all(|f| f.starts_with("ok/") || f == "other/secret.dxf"),
        "{files:?}"
    );
}

#[test]
fn without_a_lock_writing_still_waits_for_confirm_and_listing_writes_nothing() {
    let b = Bench::new("confirm");
    let before = b.files();
    let answers = b.talk(
        &[],
        &[
            ("makerspace_pack", json!({"project_dir": b.at("ok")})),
            ("instrument_capture", json!({"source": "oscilloscope"})),
            ("job_queue_list", json!({})),
            (
                "serial_exchange",
                json!({"port": "NO_SUCH_PORT", "send_line": "$J=G91 X50 F3000"}),
            ),
            (
                "serial_exchange",
                json!({"port": "NO_SUCH_PORT", "send_line": "?", "confirm": true}),
            ),
        ],
    );
    assert_eq!(b.files(), before);
    assert!(answers[0].1.contains("confirm=true"));
    assert!(answers[3].1.contains("would_send") && !answers[3].0);
    assert!(answers[4].0 && answers[4].1.contains("serial open failed"));
}

#[test]
fn a_batch_stops_at_a_failed_machine_step() {
    let b = Bench::new("batch");
    let jog = |axis: &str| {
        json!({"command": "grbl_jog",
        "params": {"port": "NO_SUCH_PORT", "axis": axis, "step_mm": 10.0, "confirm": true}})
    };
    let answers = b.talk(&[], &[("batch", json!({"commands": [jog("Z"), jog("X")]}))]);
    let (failed, text) = &answers[0];
    assert!(*failed, "{text}");
    assert!(text.contains("Z10.000"), "{text}");
    assert!(!text.contains("X10.000"), "the X move was tried: {text}");
}

#[test]
fn setup_hands_the_lock_on_to_the_client() {
    let b = Bench::new("setup");
    let ok = b.at("ok");
    let run = |args: &[&str]| {
        b.command()
            .args(args)
            .args(["mcp", "setup", "--client", "cursor"])
            .output()
            .expect("run")
    };
    std::fs::create_dir_all(b.base.join("home/.cursor")).expect("dir");
    // A lock on a folder that is not there is an error, not a client without a lock.
    assert!(!run(&["--allow-path", &b.at("missing")]).status.success());
    assert!(!run(&["--require-allow-path"]).status.success());
    assert!(!b.base.join("home/.cursor").join("mcp.json").exists());

    assert!(
        run(&["--require-allow-path", "--allow-path", &ok, "--compact"])
            .status
            .success()
    );
    // Changing the lock of a registered client is not silently skipped.
    assert!(!run(&["--allow-path", &b.at("other")]).status.success());
    let text = b
        .files()
        .iter()
        .filter(|f| f.starts_with("home/"))
        .filter_map(|f| std::fs::read_to_string(b.base.join(f)).ok())
        .find(|t| t.contains("makercraft"))
        .expect("a client file was written");
    let config: Value = serde_json::from_str(&text).expect("json");
    let args = config["mcpServers"]["makercraft"]["args"].clone();
    let args: Vec<String> = serde_json::from_value(args).expect("args");
    assert_eq!(args.first().map(String::as_str), Some("mcp"), "{args:?}");
    for flag in ["--compact", "--require-allow-path", "--allow-path"] {
        assert!(args.iter().any(|a| a == flag), "{flag} missing in {args:?}");
    }
    let folder = args.last().expect("folder");
    // It can be removed without naming the old folder, but says so when it was not.
    let remove = |more: &[&str]| {
        let mut cmd = b.command();
        cmd.args(["mcp", "setup", "--client", "cursor", "--remove"]);
        cmd.args(more).output().expect("run").status.success()
    };
    assert!(!remove(&[]));
    let same = ["--require-allow-path", "--allow-path", &ok, "--compact"];
    assert!(remove(&same));
    let left = std::fs::read_to_string(b.base.join("home/.cursor/mcp.json")).expect("read");
    assert!(!left.contains("makercraft"), "{left}");
    assert!(
        Path::new(folder).is_absolute() && folder.ends_with("ok"),
        "{folder}"
    );
}
