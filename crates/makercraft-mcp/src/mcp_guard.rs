//! What an MCP client may touch, and what counts as a failure.
//!
//! - [`lock`]: the folder lock (`--allow-path`). Every argument that names a file or folder is
//!   resolved the way the core will resolve it, checked, and handed on in its resolved form, so
//!   what was checked is what gets opened. Places a tool would pick by itself are checked too.
//! - [`needs_confirm`]: tools that write or send at once in the core answer with a preview here
//!   until `confirm=true`.
//! - [`failed`]: whether a result that came back as JSON is a failure.
//!
//! The lock is about files. It does not limit serial ports, network addresses, or what a
//! project's own scripts do once a person has confirmed running them.

use craft_biz::confine::{lexical_safety_check, Confinement};
use makercraft_core::{bench::BenchConfig, builds, geom2d, packs};
use serde_json::{json, Value};
use std::path::{Component, Path, PathBuf};

/// The listed spelling of a tool name; the core also takes `job_queue.list` and the like.
#[must_use]
pub fn listed_name(name: &str) -> String {
    match name {
        "ports.list" => "list_ports".to_string(),
        "stl.batch_audit" => "batch_stl_audit".to_string(),
        other => other.replace('.', "_"),
    }
}

fn text<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn confirmed(args: &Value) -> bool {
    args.get("confirm").and_then(Value::as_bool) == Some(true)
}

fn shown(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// A path that may not exist yet: its nearest existing folder decides.
fn check_target(lock: &Confinement, path: &Path) -> Result<PathBuf, String> {
    let whole = shown(path);
    lexical_safety_check(&whole)?;
    if path.file_name().is_none() {
        return lock.check(&whole, false);
    }
    let mut missing = Vec::new();
    let mut at = path.to_path_buf();
    loop {
        let parent = match at.parent() {
            Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
            _ => PathBuf::from("."),
        };
        if parent.exists() {
            break;
        }
        // A `..` below a folder that does not exist cannot be resolved, so it is not guessed.
        let Some(Component::Normal(name)) = at.components().next_back() else {
            return Err(format!("{whole}: this path cannot be resolved"));
        };
        missing.push(name.to_os_string());
        at = parent;
    }
    if at.file_name().is_none() {
        return Err(format!("{whole}: this path cannot be resolved"));
    }
    let mut resolved = lock.check(&shown(&at), true)?;
    for name in missing.iter().rev() {
        resolved.push(name);
    }
    Ok(resolved)
}

fn need(args: &Value, key: &str, otherwise: &str) -> Result<(), String> {
    if text(args, key).is_some() {
        return Ok(());
    }
    Err(format!(
        "{key} is required while this server is locked to folders (without it {otherwise} would be used)"
    ))
}

/// Check one call against the folder lock. Returns the arguments with their paths resolved.
///
/// # Errors
/// When a path leaves the allowed folders, an argument is not in the tool's schema, or the tool
/// would use a place of its own outside them.
pub fn lock(
    lock: &Confinement,
    name: &str,
    args: &Value,
    schema: Option<&Value>,
) -> Result<Value, String> {
    if lock.0.is_none() {
        return Ok(args.clone());
    }
    let tool = listed_name(name);
    let known = schema.and_then(|s| s["properties"].as_object());
    for key in args.as_object().into_iter().flat_map(|o| o.keys()) {
        if !known.is_some_and(|k| k.contains_key(key)) {
            return Err(format!(
                "{tool} has no argument `{key}`; while this server is locked to folders, unknown arguments are refused"
            ));
        }
    }

    let mut out = args.clone();
    let regenerates = matches!(
        tool.as_str(),
        "geometry_regenerate" | "geometry_regenerate_audit"
    );

    // Folders and files that are read, or must exist.
    for key in ["dir", "project_dir", "path", "uf2_path", "vcd_file"] {
        if let Some(raw) = text(args, key) {
            let new_folder =
                key == "dir" && matches!(tool.as_str(), "instrument_capture" | "job_queue_add");
            let resolved = if new_folder {
                check_target(lock, Path::new(raw))?
            } else {
                lock.check(raw, false)?
            };
            out[key] = json!(shown(&resolved));
        }
    }
    // Only written down in the queue, so it keeps the spelling it was given.
    if let Some(raw) = text(args, "file_path") {
        lock.check(raw, false)?;
    }
    // `pack_read.file` is relative to the pack and confined in the core.
    if tool != "pack_read" {
        if let Some(raw) = text(args, "file") {
            let (file, page) = geom2d::split_page(Path::new(raw));
            let resolved = lock.check(&shown(&file), false)?;
            out["file"] = json!(if raw.contains("#page=") && file != Path::new(raw) {
                format!("{}#page={page}", shown(&resolved))
            } else {
                shown(&resolved)
            });
        }
    }

    // Places inside the project: the core refuses absolute ones, links are resolved here.
    let project = text(&out, "dir").map(PathBuf::from);
    let inside = |raw: &str| match &project {
        Some(dir) => dir.join(raw),
        None => PathBuf::from(raw),
    };
    for key in ["stl", "script", "config", "firmware_dir"] {
        if let Some(raw) = text(args, key) {
            lock.check(&shown(&inside(raw)), false)?;
        }
    }

    // Places that are written.
    for key in ["out_dir", "out", "out_gcode", "drive"] {
        if let Some(raw) = text(args, key) {
            let in_project =
                (key == "out_dir" && regenerates) || (key == "out_gcode" && tool == "slicer_slice");
            if in_project {
                check_target(lock, &inside(raw))?;
            } else {
                out[key] = json!(shown(&check_target(lock, Path::new(raw))?));
            }
        }
    }

    if let Some(params) = args.get("params").and_then(Value::as_object) {
        for (key, value) in params {
            check_script_argument(lock, project.as_deref(), key, value)?;
        }
    }

    own_places(lock, &tool, args, &mut out)?;

    // The core adds names of its own below these folders (`journal`, `stl`, `gcode` ...), so no
    // link in them may lead outside.
    for key in ["dir", "project_dir", "out_dir", "path"] {
        if let Some(raw) = text(&out, key) {
            let in_project = key == "out_dir" && regenerates;
            let folder = if in_project {
                inside(raw)
            } else {
                PathBuf::from(raw)
            };
            check_links(lock, &folder)?;
        }
    }
    Ok(out)
}

/// Most entries looked at in one folder tree before giving up.
const MAX_ENTRIES: usize = 200_000;

/// Refuse a folder tree with a link that leads out of the allowed folders. Build output and
/// package folders are not looked into: no tool reads or writes there by itself.
fn check_links(lock: &Confinement, folder: &Path) -> Result<(), String> {
    let mut open = vec![folder.to_path_buf()];
    let mut seen = 0_usize;
    let mut followed = std::collections::HashSet::new();
    while let Some(dir) = open.pop() {
        // Not a folder, not there yet, or not readable: then nothing can be reached through it.
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > MAX_ENTRIES {
                return Err(format!(
                    "{} holds too many files to check for links; name a smaller folder",
                    folder.display()
                ));
            }
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if is_link(&meta) {
                // A link to nowhere is refused too: writing through it would create its target.
                let real = lock
                    .check(&shown(&path), false)
                    .map_err(|e| format!("{} is a link: {e}", path.display()))?;
                // Its target may lie elsewhere in the allowed folders and hold links of its own.
                if followed.insert(real.clone()) {
                    open.push(real);
                }
            } else if meta.is_dir() {
                let skip = matches!(
                    entry.file_name().to_str(),
                    Some("target" | ".git" | "node_modules" | ".venv")
                );
                if !skip {
                    open.push(path);
                }
            }
        }
    }
    Ok(())
}

fn is_link(meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Junctions are reparse points, not symlinks. Files kept in the cloud are too; they
        // resolve to themselves and pass.
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    meta.file_type().is_symlink()
}

/// A value handed to a project's script as `--key value`.
fn check_script_argument(
    lock: &Confinement,
    project: Option<&Path>,
    key: &str,
    value: &Value,
) -> Result<(), String> {
    if !key
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(format!("parameter name `{key}` is not allowed"));
    }
    let plain = value
        .as_str()
        .map_or_else(|| value.to_string(), |s| s.trim().to_string());
    let bytes = plain.as_bytes();
    let drive = bytes.first().is_some_and(u8::is_ascii_alphabetic) && bytes.get(1) == Some(&b':');
    let slashes = plain.replace('\\', "/");
    // `wall / 2` stays below the project whatever it means; these forms could leave it.
    let leaves = slashes.starts_with('/')
        || slashes.contains(":/")
        || plain == ".."
        || (slashes.contains('/') && slashes.contains(".."));
    if !(drive || leaves) {
        return Ok(());
    }
    let path = Path::new(&plain);
    lexical_safety_check(&plain).map_err(|e| format!("parameter {key}: {e}"))?;
    let full = project.map_or_else(|| path.to_path_buf(), |dir| dir.join(path));
    check_target(lock, &full)
        .map(|_| ())
        .map_err(|e| format!("parameter {key}: {e}"))
}

/// Places a tool picks by itself when the call names none.
fn own_places(lock: &Confinement, tool: &str, args: &Value, out: &mut Value) -> Result<(), String> {
    match tool {
        "job_queue_add" | "job_queue_list" | "job_queue_update" => {
            need(args, "dir", "the job list in your home folder")
        }
        "instrument_capture" => need(args, "dir", "the capture folder"),
        "laser_kerf_list" => need(args, "project_dir", "the server's own folder"),
        "mcu_flash_uf2" if confirmed(args) => {
            need(args, "drive", "the first board found in flash mode")
        }
        "makerspace_pack" => need(args, "out_dir", "the temp folder"),
        "laser_job" if confirmed(args) && text(args, "out_dir").is_none() => {
            let Some(folder) = text(out, "file")
                .and_then(|f| Path::new(f).parent())
                .map(|p| p.join("laser"))
            else {
                return Ok(());
            };
            out["out_dir"] = json!(shown(&check_target(lock, &folder)?));
            Ok(())
        }
        "city_set_home" => check_target(lock, &BenchConfig::default_path())
            .map(|_| ())
            .map_err(|e| format!("the settings file: {e}")),
        "city_seen" | "city_find" | "city_import" if confirmed(args) => {
            let Some(folder) = packs::user_packs_dir() else {
                return Ok(());
            };
            check_target(lock, &folder)
                .map(|_| ())
                .map_err(|e| format!("your pack folder: {e}"))
        }
        "gate_run" | "build_book" | "build_limits" => {
            if tool != "gate_run" && !confirmed(args) {
                return Ok(());
            }
            let dir = text(out, "dir").unwrap_or("");
            let Some(root) = builds::build_folder(dir, text(args, "id").unwrap_or("")) else {
                return Ok(());
            };
            lock.check(&shown(&root), false)
                .map_err(|e| format!("the folder of this build: {e}"))?;
            check_links(lock, &root)?;
            if tool == "build_book" {
                let rel = text(args, "out_rel").unwrap_or("BUILD_BOOK.md");
                check_target(lock, &root.join(rel))?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// A preview for tools that would write or send at once, until `confirm=true`.
#[must_use]
pub fn needs_confirm(name: &str, args: &Value) -> Option<Value> {
    if confirmed(args) {
        return None;
    }
    let given = |key: &str| text(args, key).unwrap_or("").to_string();
    match listed_name(name).as_str() {
        "serial_exchange" => text(args, "send_line").map(|line| {
            json!({
                "live": false,
                "confirmed": false,
                "port": given("port"),
                "would_send": line,
                "message": "confirm=true required to send a line: it can move a machine. Without send_line the port is only read.",
            })
        }),
        "makerspace_pack" => Some(json!({
            "confirmed": false,
            "dry_run": true,
            "project_dir": given("project_dir"),
            "out_dir": given("out_dir"),
            "message": "confirm=true required to write the pack (stl, drawings, MAKERSPACE_CHECKLIST.md). Without out_dir it goes to makercraft-pack in the temp folder.",
        })),
        "instrument_capture" => Some(json!({
            "confirmed": false,
            "dry_run": true,
            "source": given("source"),
            "dir": given("dir"),
            "message": "confirm=true required to write the demo capture file. Without dir it goes to the capture folder.",
        })),
        _ => None,
    }
}

/// Tools that ask a device whether it is there. "Not reachable" is their answer, not a failure.
const PROBES: [&str; 12] = [
    "printer_live",
    "cnc_probe",
    "bus_probe",
    "scope_idn",
    "logic_capture",
    "scope_usb",
    "logic_usb",
    "printer_octoprint",
    "printer_prusalink",
    "printer_marlin",
    "dmm_scpi",
    "fgen_scpi",
];

/// Whether a result means the call did not do what it was asked.
#[must_use]
pub fn failed(name: &str, args: &Value, value: &Value) -> bool {
    let tool = listed_name(name);
    if PROBES.contains(&tool.as_str()) {
        return false;
    }
    let error = &value["error"];
    if !error.is_null() && error.as_str() != Some("") {
        return true;
    }
    if value["blocked_by_safety_lint"] == true {
        return true;
    }
    // These have no findings to report: `ok: false` means the request itself was wrong.
    if matches!(
        tool.as_str(),
        "laser_box"
            | "laser_waffle_slice"
            | "laser_kit_generate"
            | "laser_kerf_coupon"
            | "laser_kerf_record"
            | "cam_tools"
    ) && value["ok"] == false
    {
        return true;
    }
    if !confirmed(args) {
        return false;
    }
    // `saved: false` is not in the list: a real failure to save also has an `error`, and
    // "nothing new to save" is an answer.
    if ["ok", "streamed", "uploaded", "flashed"]
        .iter()
        .any(|key| value[*key] == false)
    {
        return true;
    }
    // GRBL answers every line with `ok`, or with `error:` or `ALARM:`. Anything else means nobody
    // knows whether the machine moved, and a following step must not count on it.
    if tool == "grbl_jog" {
        let reply = value["reply"].as_str().unwrap_or("").to_ascii_lowercase();
        return reply.contains("error")
            || reply.contains("alarm")
            || !reply.lines().any(|l| l.trim() == "ok");
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_sent_only_after_confirm_and_reading_needs_none() {
        let line = json!({"port": "COM4", "send_line": "$J=G91 X50 F3000"});
        assert_eq!(
            needs_confirm("serial_exchange", &line).map(|v| v["would_send"].clone()),
            Some(json!("$J=G91 X50 F3000"))
        );
        assert!(needs_confirm("serial.exchange", &line).is_some());
        assert!(needs_confirm("serial_exchange", &json!({"port": "COM4"})).is_none());
        let yes = json!({"port": "COM4", "send_line": "?", "confirm": true});
        assert!(needs_confirm("serial_exchange", &yes).is_none());
        assert!(needs_confirm("makerspace_pack", &json!({"confirm": false})).is_some());
        assert!(needs_confirm("instrument_capture", &json!({"confirm": "true"})).is_some());
    }

    #[test]
    fn a_failure_with_details_is_a_failure_and_an_offline_probe_is_not() {
        let go = json!({"confirm": true});
        let no = json!({});
        let is = |tool: &str, args: &Value, v: Value| failed(tool, args, &v);
        assert!(is(
            "grbl_stream_gcode",
            &go,
            json!({"streamed": false, "error": "x"})
        ));
        assert!(is(
            "grbl_stream_gcode",
            &no,
            json!({"streamed": false, "blocked_by_safety_lint": true})
        ));
        assert!(is("laser_box", &go, json!({"ok": false, "errors": ["x"]})));
        assert!(!is(
            "grbl_stream_gcode",
            &no,
            json!({"streamed": false, "confirmed": false})
        ));
        assert!(!is(
            "printer_live",
            &no,
            json!({"live": false, "error": "offline"})
        ));
        assert!(!is("status", &no, json!({"error": null})));
        assert!(!is("city_import", &go, json!({"saved": false})));
        assert!(is("cam_tools", &no, json!({"ok": false, "errors": ["x"]})));
        assert!(!is("laser_preflight", &no, json!({"ok": false})));
    }

    #[test]
    fn a_jog_counts_only_when_grbl_says_ok() {
        let go = json!({"confirm": true});
        let jog = |reply: &str| failed("grbl_jog", &go, &json!({"live": true, "reply": reply}));
        assert!(!jog("ok"));
        assert!(!jog("Grbl 1.1h ['$' for help]\r\nok"));
        assert!(jog("error:15"));
        assert!(jog("ALARM:1"));
        assert!(jog("ok\r\nALARM:2"));
        assert!(jog("read timeout/err: timed out"));
        assert!(jog(""));
        assert!(!failed(
            "grbl_jog",
            &json!({}),
            &json!({"confirmed": false})
        ));
    }
}
