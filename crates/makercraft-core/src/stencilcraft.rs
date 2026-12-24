//! StencilCraft adapter: turns a `.stencilcraft` document into a DXF for the laser, or into a
//! job file for the Graphtec CE7000-130 knife plotter at Happylab (`packs/vienna`).
//!
//! Files only. The plan never contains StencilCraft's `--device` flag, so nothing is sent to a
//! machine. Kerf is refused: StencilCraft 0.1.0 grows a hole that is its own shape instead of
//! shrinking it (measured 2026-12-23), so a compensated part would come out with oversized holes.

use crate::geometry_source::{find_on_path, GeometrySource, GeometrySourceKind, PlannedCommand};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const BINARY: &str = "stencilcraft-cli";
const PLOTTER_MODEL: &str = "graphtec-ce7000-130";
/// Published cutting width at Happylab (1270 mm). StencilCraft itself lists the 1372 mm media
/// width; given a media size it refuses any design wider than that. 50 m stands in for a roll.
const PLOTTER_MEDIA_MM: &str = "1270x50000";

pub struct StencilCraftAdapter;

fn extension(path: &str) -> Option<String> {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
}

/// `out` naming a `.dxf` or `.plt` file is used as given; otherwise it is the folder
/// (default `dxf`) for `<stem>.dxf`.
fn out_file(script_rel: &str, out: Option<&str>) -> String {
    let out = out
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("dxf");
    if matches!(extension(out).as_deref(), Some("dxf" | "plt")) {
        return out.to_string();
    }
    let stem = Path::new(script_rel)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("part");
    format!("{}/{stem}.dxf", out.trim_end_matches(['/', '\\']))
}

/// Kerf can be saved in the document, for the whole file or for one cut operation, and is then
/// applied on export without any flag.
fn has_saved_kerf(doc: &Value) -> bool {
    let positive = |v: &Value| v.as_f64().is_some_and(|mm| mm > 0.0);
    let whole_file = doc["kerf"]["apply_to_exports"] == true && positive(&doc["kerf"]["width_mm"]);
    let one_operation = doc["operations"].as_array().is_some_and(|ops| {
        ops.iter()
            .any(|op| op["kind"] == "cut" && positive(&op["settings"]["kerf_mm"]))
    });
    whole_file || one_operation
}

impl GeometrySource for StencilCraftAdapter {
    fn kind(&self) -> GeometrySourceKind {
        GeometrySourceKind::StencilCraft
    }

    fn tool_binary(&self) -> &'static str {
        BINARY
    }

    /// The Windows installer does not add StencilCraft to `PATH`, so look in its folder too.
    fn locate(&self) -> Option<PathBuf> {
        find_on_path(BINARY).or_else(|| {
            let exe = PathBuf::from(std::env::var_os("ProgramFiles")?)
                .join("StencilCraft")
                .join(format!("{BINARY}.exe"));
            exe.is_file().then_some(exe)
        })
    }

    fn check(
        &self,
        source: &Path,
        out_dir: Option<&str>,
        params: &BTreeMap<String, String>,
    ) -> Result<(), String> {
        if !params.is_empty() {
            return Err(
                "StencilCraft documents take no parameters here (kerf stays off and nothing is \
                 sent to a machine)"
                    .to_string(),
            );
        }
        if let Some(ext) = out_dir.and_then(|o| extension(o.trim())) {
            if !matches!(ext.as_str(), "dxf" | "plt") {
                return Err(format!(
                    "StencilCraft output must be a folder or a .dxf or .plt file, not .{ext}"
                ));
            }
        }
        let text = std::fs::read_to_string(source).map_err(|e| e.to_string())?;
        let doc: Value = serde_json::from_str(&text)
            .map_err(|e| format!("not a readable StencilCraft document: {e}"))?;
        if has_saved_kerf(&doc) {
            return Err(
                "this document has kerf compensation switched on, and StencilCraft makes separate \
                 holes larger instead of smaller; set kerf to 0 in StencilCraft and save"
                    .to_string(),
            );
        }
        Ok(())
    }

    fn plan_command(
        &self,
        root: &Path,
        script_rel: &str,
        out_dir: Option<&str>,
        _params: &BTreeMap<String, String>,
    ) -> PlannedCommand {
        let out = out_file(script_rel, out_dir);
        let args: Vec<&str> = if extension(&out).as_deref() == Some("plt") {
            vec![
                "cut",
                "--in",
                script_rel,
                "--model",
                PLOTTER_MODEL,
                "--media-size",
                PLOTTER_MEDIA_MM,
                "--out",
                &out,
            ]
        } else {
            vec!["run", "--in", script_rel, "--export", &out]
        };
        PlannedCommand {
            adapter: self.kind(),
            program: BINARY.to_string(),
            args: args.into_iter().map(str::to_string).collect(),
            cwd: root.to_string_lossy().replace('\\', "/"),
        }
    }

    /// StencilCraft does not create the output folder.
    fn prepare(&self, root: &Path, planned: &PlannedCommand) -> Result<(), String> {
        let folder = planned.args.last().and_then(|out| Path::new(out).parent());
        folder.map_or(Ok(()), |dir| {
            std::fs::create_dir_all(root.join(dir)).map_err(|e| e.to_string())
        })
    }
}
