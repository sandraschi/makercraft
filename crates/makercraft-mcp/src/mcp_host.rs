//! MakerCraft MCP host built on `craft_biz::mcp` + `craft_mcp_connect`.
//!
//! Replaces the legacy hand-rolled JSON-RPC stdio loop with:
//! - Full MCP `2026-07-28`..`2024-11-05` negotiation, `instructions`, `ping`,
//!   bounded framing, BOM guard, and `notifications/cancelled`.
//! - Real MCP tool `annotations` on all 92 tools (`ToolEffect::ReadOnly`,
//!   `ToolEffect::Edits`, `ToolEffect::Files`).
//! - Compact Core mode (`--compact`: 13 tools = 4 meta-tools + 9 core tools)
//!   vs Full mode (default / `--all-tools`, exact 92-tool manifest parity).
//! - `resources/list` (8 `skill://` docs, SEP-1865 `ui://makercraft/dashboard.html`,
//!   `makercraft://status`), `resources/templates/list` (`makercraft://skill/{name}`,
//!   `makercraft://workflow/{id}`), `resources/subscribe` + revision tracking,
//!   workflow `prompts`, and `completion/complete`.
//! - Synchronous loopback Streamable HTTP (`--http`) via `craft_mcp_connect::http`
//!   (no Tokio runtime, keeping `reqwest::blocking` handlers safe).

use crate::mcp_app;
use craft_biz::confine::Confinement;
use craft_biz::mcp::{
    annotate_tool, CompletionRef, ParamCheck, Server, ServerOptions, ToolEffect, ToolHost,
    ToolMode, ToolOutput,
};
use craft_mcp_connect::http::{resolve_token, spawn_http, HttpConfig};
use makercraft_core::{dispatch, skills, Command};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// Runtime options for launching MakerCraft's MCP server (stdio or Streamable HTTP).
#[derive(Debug, Clone, Default)]
pub struct McpRunConfig {
    pub compact: bool,
    pub all_tools: bool,
    pub structured: bool,
    pub param_check: ParamCheck,
    pub allow_paths: Vec<PathBuf>,
    pub require_allow_path: bool,
    pub http_bind: Option<String>,
    pub http_info_file: Option<PathBuf>,
    pub http_token_file: Option<PathBuf>,
}

/// MakerCraft [`ToolHost`] implementation shared by stdio and Streamable HTTP.
pub struct MakerCraftHost {
    confinement: Confinement,
    revision: u64,
}

impl MakerCraftHost {
    #[must_use]
    pub fn new(confinement: Confinement) -> Self {
        Self {
            confinement,
            revision: 0,
        }
    }

    /// Explicit MCP effect classification for every MakerCraft tool.
    #[must_use]
    pub fn known_tool_effect(name: &str) -> Option<ToolEffect> {
        match name {
            // Pure read-only inspection, linting, calculation, probing, and catalog tools.
            "status"
            | "printer_status"
            | "cnc_status"
            | "bus_pins"
            | "gcode_lint"
            | "gcode_preview"
            | "gcode_check"
            | "gcode_estimate"
            | "instrument_sources"
            | "list_ports"
            | "project_inspect"
            | "batch_stl_audit"
            | "dxf_inspect"
            | "calc_feeds_speeds"
            | "calc_hall_magnet"
            | "calc_screw_drills"
            | "mcu_probe"
            | "makercraft_skill_read"
            | "packs_list"
            | "pack_read"
            | "build_show"
            | "build_gates"
            | "geometry_sources"
            | "slicer_probe"
            | "slicer_pack"
            | "metrology_report"
            | "device_bench_probe"
            | "build_plan"
            | "build_kanban"
            | "laser_material_check"
            | "laser_preflight"
            | "workflows_list"
            | "workflow_plan"
            | "onboarding_probe"
            | "gcode_layers"
            | "gcode_diff"
            | "job_queue_list"
            | "bench_measure_waveform"
            | "bench_decode_uart"
            | "bench_decode_spi"
            | "bench_export_vcd"
            | "laser_kerf_list"
            | "cam_tools"
            | "catalog_list"
            | "catalog_search"
            | "catalog_check"
            | "city_list"
            | "city_show"
            | "bench_decode_i2c"
            | mcp_app::TOOL_NAME => Some(ToolEffect::ReadOnly),

            // Scoped local journal / SQLite queue / gate / metrology mutations.
            "gate_run" | "metrology_record" | "midi_verify" | "job_queue_add"
            | "job_queue_update" | "laser_kerf_record" | "build_limits" | "city_set_home"
            | "city_seen" => Some(ToolEffect::Edits),

            // Hardware buses, SCPI/HTTP probes, machine actuation, subprocesses, and file generators.
            "printer_live"
            | "cnc_probe"
            | "bus_probe"
            | "scope_idn"
            | "logic_capture"
            | "scope_usb"
            | "logic_usb"
            | "instrument_capture"
            | "printer_octoprint"
            | "printer_prusalink"
            | "printer_marlin"
            | "dmm_scpi"
            | "fgen_scpi"
            | "grbl_jog"
            | "makerspace_pack"
            | "serial_exchange"
            | "mcu_flash_uf2"
            | "printer_upload_gcode"
            | "grbl_stream_gcode"
            | "geometry_regenerate"
            | "slicer_slice"
            | "firmware_build"
            | "build_book"
            | "cam_drill_dxf"
            | "laser_job"
            | "laser_box"
            | "laser_kerf_coupon"
            | "cam_mill"
            | "geometry_regenerate_audit"
            | "slicer_plates"
            | "city_find"
            | "city_export"
            | "city_import" => Some(ToolEffect::Files),

            _ => None,
        }
    }

    #[must_use]
    pub fn tool_effect(name: &str) -> ToolEffect {
        Self::known_tool_effect(name).unwrap_or(ToolEffect::Edits)
    }

    fn check_path_arg(
        &self,
        raw: &str,
        base: Option<&str>,
        allow_new_target: bool,
    ) -> Result<(), String> {
        if self.confinement.0.is_none() {
            return Ok(());
        }
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            return Ok(());
        }
        let joined = match base {
            Some(b) if !b.trim().is_empty() && !Path::new(trimmed).is_absolute() => {
                Path::new(b.trim()).join(trimmed)
            }
            _ => PathBuf::from(trimmed),
        };
        let candidate = joined.to_string_lossy();
        let write_mode = allow_new_target && joined.file_name().is_some();
        self.confinement.check(&candidate, write_mode).map(|_| ())
    }

    fn run_tool(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        self.pre_call_check(name, args)?;
        let value = crate::call_tool_value(name, args);
        let is_pure_error = value.as_object().is_some_and(|obj| {
            obj.len() == 1 && obj.get("error").and_then(Value::as_str).is_some()
        });
        if is_pure_error {
            let msg = value["error"]
                .as_str()
                .unwrap_or("makercraft tool error")
                .to_string();
            return Err(msg);
        }
        if value.get("error").is_none() && !matches!(Self::tool_effect(name), ToolEffect::ReadOnly)
        {
            self.revision = self.revision.saturating_add(1);
        }
        Ok(value)
    }
}

/// Complete annotated MakerCraft tool catalog (exact 92-tool parity with `mcpb/manifest.json`).
#[must_use]
pub fn annotated_tools() -> Vec<Value> {
    let list = crate::tools_list();
    let raw = list["tools"].as_array().cloned().unwrap_or_default();
    raw.into_iter()
        .map(|def| {
            let eff = def["name"]
                .as_str()
                .map(MakerCraftHost::tool_effect)
                .unwrap_or(ToolEffect::Edits);
            annotate_tool(def, eff)
        })
        .collect()
}

impl ToolHost for MakerCraftHost {
    fn server_name(&self) -> &str {
        "makercraft-mcp"
    }

    fn server_title(&self) -> Option<&str> {
        Some("MakerCraft")
    }

    fn server_version(&self) -> &str {
        env!("CARGO_PKG_VERSION")
    }

    fn instructions(&self) -> Option<String> {
        Some(
            "MakerCraft digital fabrication bench (3D printing, GRBL CNC, CO2 laser, \
             embedded MCU bring-up, and lab instruments). Start with status, project_inspect, \
             build_show, or gcode_lint. Meta-tools find_commands, describe_command, call_command, \
             and batch are callable by name in both full and --compact modes to search, inspect, \
             and pipeline any of the 92 tools. Hardware motion, flashing, slicing, and file \
             generators are dry-run by default and require confirm=true. Read bundled guides via \
             skill://makercraft-workflow/SKILL.md or makercraft://skill/{name}, or open the \
             interactive SEP-1865 bench UI with makercraft_dashboard."
                .into(),
        )
    }

    fn tools(&self) -> Vec<Value> {
        annotated_tools()
    }

    fn core_tool_names(&self) -> Vec<&str> {
        vec![
            "status",
            mcp_app::TOOL_NAME,
            "project_inspect",
            "build_show",
            "gcode_lint",
            "calc_feeds_speeds",
            "list_ports",
            "slicer_probe",
            "makercraft_skill_read",
        ]
    }

    fn pre_call_check(&self, name: &str, args: &Value) -> Result<(), String> {
        if self.confinement.0.is_none() {
            return Ok(());
        }
        let dir_arg = args
            .get("dir")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let project_dir_arg = args
            .get("project_dir")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let base_dir = dir_arg.or(project_dir_arg);

        if let Some(d) = dir_arg {
            let allow_new = name == "instrument_capture" && !Path::new(d).exists();
            self.check_path_arg(d, None, allow_new)?;
        }
        if let Some(pd) = project_dir_arg {
            self.check_path_arg(pd, None, false)?;
        }

        for key in ["path", "file_path", "uf2_path", "vcd_file"] {
            if let Some(raw) = args.get(key).and_then(Value::as_str) {
                self.check_path_arg(raw, None, false)?;
            }
        }

        // `pack_read.file` is pack-relative and validated inside makercraft-core.
        if name != "pack_read" {
            if let Some(raw) = args.get("file").and_then(Value::as_str) {
                let cleaned = if matches!(name, "laser_job" | "cam_mill") {
                    raw.split_once('#').map_or(raw, |(p, _)| p)
                } else {
                    raw
                };
                self.check_path_arg(cleaned, None, false)?;
            }
        }

        for key in ["stl", "script", "firmware_dir", "config"] {
            if let Some(raw) = args.get(key).and_then(Value::as_str) {
                self.check_path_arg(raw, base_dir, false)?;
            }
        }

        for key in ["out_dir", "out_gcode", "out", "out_rel", "drive"] {
            if let Some(raw) = args.get(key).and_then(Value::as_str) {
                self.check_path_arg(raw, base_dir, true)?;
            }
        }

        // Tools that fall back to `.` when `dir` is omitted must still respect confinement.
        if base_dir.is_none()
            && matches!(
                name,
                "instrument_capture" | "job_queue_add" | "job_queue_list" | "job_queue_update"
            )
        {
            self.check_path_arg(".", None, false)?;
        }

        Ok(())
    }

    fn is_local_only(&self, name: &str) -> bool {
        name == mcp_app::TOOL_NAME
    }

    fn is_dynamic_resource(&self, uri: &str) -> bool {
        !uri.starts_with("skill://")
            && !uri.starts_with("ui://")
            && !uri.starts_with("makercraft://skill/")
    }

    fn call(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        if name == mcp_app::TOOL_NAME {
            return Ok(mcp_app::call_dashboard());
        }
        self.run_tool(name, args)
    }

    fn call_rich(&mut self, name: &str, args: &Value, opts: &ServerOptions) -> ToolOutput {
        if name == mcp_app::TOOL_NAME {
            let raw = mcp_app::call_dashboard();
            return ToolOutput {
                content: raw["content"].as_array().cloned().unwrap_or_default(),
                structured_content: raw.get("structuredContent").cloned(),
                is_error: false,
            };
        }
        match self.run_tool(name, args) {
            Ok(v) => ToolOutput::json_value(&v, opts.compact_json, opts.structured_content),
            Err(e) => ToolOutput::error_text(e),
        }
    }

    fn resources(&self) -> Vec<Value> {
        let mut out: Vec<Value> = skills::skills_list()
            .iter()
            .map(|s| {
                json!({
                    "uri": format!("skill://{}/SKILL.md", s.name),
                    "name": s.name,
                    "description": s.description,
                    "mimeType": "text/markdown"
                })
            })
            .collect();
        out.push(mcp_app::resource_entry());
        out.push(json!({
            "uri": "makercraft://status",
            "name": "MakerCraft Bench Status",
            "description": "Live MakerCraft bench status and capability catalog (JSON).",
            "mimeType": "application/json"
        }));
        out
    }

    fn resource_templates(&self) -> Vec<Value> {
        vec![
            json!({
                "uriTemplate": "makercraft://skill/{name}",
                "name": "Bundled MakerCraft Skill",
                "description": "Read one of the 8 bundled MakerCraft fabrication skills by name.",
                "mimeType": "text/markdown"
            }),
            json!({
                "uriTemplate": "makercraft://workflow/{id}",
                "name": "MakerCraft Workflow Plan",
                "description": "Dry-run plan and confirm checkpoints for a named fabrication workflow.",
                "mimeType": "application/json"
            }),
        ]
    }

    fn read_resource(&self, uri: &str) -> Result<Vec<Value>, String> {
        if uri == mcp_app::APP_URI {
            return Ok(mcp_app::resource_read()["contents"]
                .as_array()
                .cloned()
                .unwrap_or_default());
        }
        if uri == "makercraft://status" {
            let st = dispatch(Command::Status);
            return Ok(vec![json!({
                "uri": uri,
                "mimeType": "application/json",
                "text": serde_json::to_string_pretty(&st).unwrap_or_else(|_| st.to_string())
            })]);
        }
        if let Some(skill_name) = uri.strip_prefix("makercraft://skill/") {
            let s = skills::skill_by_name(skill_name)
                .ok_or_else(|| format!("unknown skill resource: {uri}"))?;
            return Ok(vec![json!({
                "uri": uri,
                "mimeType": "text/markdown",
                "text": s.skill_md
            })]);
        }
        if let Some(workflow_id) = uri.strip_prefix("makercraft://workflow/") {
            let plan = dispatch(Command::WorkflowPlan {
                id: workflow_id.to_string(),
                dir: String::new(),
            });
            if let Some(err) = plan.get("error").and_then(Value::as_str) {
                return Err(err.to_string());
            }
            return Ok(vec![json!({
                "uri": uri,
                "mimeType": "application/json",
                "text": serde_json::to_string_pretty(&plan).unwrap_or_else(|_| plan.to_string())
            })]);
        }
        if let Some(s) = skills::skill_by_uri(uri) {
            return Ok(vec![json!({
                "uri": uri,
                "mimeType": "text/markdown",
                "text": s.skill_md
            })]);
        }
        Err(format!("resource not found: {uri}"))
    }

    fn revision(&self) -> u64 {
        self.revision
    }

    fn prompts(&self) -> Vec<Value> {
        vec![
            json!({
                "name": "print-preflight",
                "description": "Preflight a 3D print project: audit STLs, inspect build gates, pack plates, and lint G-code before printing.",
                "arguments": [
                    { "name": "dir", "description": "Project or build folder path", "required": false },
                    { "name": "profile", "description": "Printer profile (printer, ender3, prusa_mk4, bambu_p1s)", "required": false },
                    { "name": "material", "description": "Filament material (pla, petg, abs, asa, tpu)", "required": false }
                ]
            }),
            json!({
                "name": "cnc-setup",
                "description": "Prepare a safe GRBL CNC milling or drilling job: inspect DXF, compute feeds/speeds, generate toolpath, and verify gcode_lint.",
                "arguments": [
                    { "name": "material", "description": "Stock material (plywood, hardwood, mdf, acrylic, aluminum)", "required": false },
                    { "name": "file", "description": "DXF, SVG, or PDF drawing path", "required": false },
                    { "name": "profile", "description": "CNC profile (cnc, happylab_cnc, cnc_3018)", "required": false }
                ]
            }),
            json!({
                "name": "bench-debug",
                "description": "Probe electronics and lab instruments: list serial ports, inspect Bus Pirate/SCPI/logic captures, and decode UART/SPI/I2C.",
                "arguments": [
                    { "name": "bus", "description": "Target bus or instrument (uart, spi, i2c, scope, dmm, mcu)", "required": false }
                ]
            }),
        ]
    }

    fn get_prompt(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        match name {
            "print-preflight" => {
                let dir = args.get("dir").and_then(Value::as_str).unwrap_or(".");
                let profile = args
                    .get("profile")
                    .and_then(Value::as_str)
                    .unwrap_or("printer");
                let material = args
                    .get("material")
                    .and_then(Value::as_str)
                    .unwrap_or("petg");
                Ok(json!({
                    "description": "3D print preflight workflow grounded in MakerCraft tools",
                    "messages": [{
                        "role": "user",
                        "content": {
                            "type": "text",
                            "text": format!(
                                "Run a 3D print preflight on `{dir}` (profile: {profile}, material: {material}). \
                                 Call project_inspect, build_gates, slicer_probe, and slicer_pack (dry-run first), \
                                 verify every generated G-code file with gcode_check, and summarize any non-manifold STLs, \
                                 stale gates, or envelope violations before requesting confirm=true."
                            )
                        }
                    }]
                }))
            }
            "cnc-setup" => {
                let material = args
                    .get("material")
                    .and_then(Value::as_str)
                    .unwrap_or("plywood");
                let file = args
                    .get("file")
                    .and_then(Value::as_str)
                    .unwrap_or("<drawing.dxf>");
                let profile = args.get("profile").and_then(Value::as_str).unwrap_or("cnc");
                Ok(json!({
                    "description": "Safe GRBL CNC setup workflow",
                    "messages": [{
                        "role": "user",
                        "content": {
                            "type": "text",
                            "text": format!(
                                "Prepare a GRBL CNC job for `{file}` in {material} (profile: {profile}). \
                                 Start with dxf_inspect, calc_feeds_speeds, and cam_tools, then preview toolpaths \
                                 with cam_mill or cam_drill_dxf (dry-run) and verify passes_safety via gcode_lint \
                                 before writing files or streaming G-code."
                            )
                        }
                    }]
                }))
            }
            "bench-debug" => {
                let bus = args.get("bus").and_then(Value::as_str).unwrap_or("uart");
                Ok(json!({
                    "description": "Electronics bench bring-up and bus decode workflow",
                    "messages": [{
                        "role": "user",
                        "content": {
                            "type": "text",
                            "text": format!(
                                "Run a MakerCraft electronics bench check focused on `{bus}`. \
                                 Start with list_ports, bus_pins, mcu_probe, and instrument_sources; \
                                 decode captured traces with bench_decode_uart, bench_decode_spi, \
                                 bench_decode_i2c, or bench_measure_waveform, and note whether each \
                                 reading is live hardware or demo oracle."
                            )
                        }
                    }]
                }))
            }
            other => Err(format!("unknown prompt `{other}`")),
        }
    }

    fn complete(&mut self, reference: CompletionRef<'_>, arg: &str, value: &str) -> Vec<String> {
        let lower = value.to_ascii_lowercase();
        let filter_list = |items: &[&str]| -> Vec<String> {
            items
                .iter()
                .copied()
                .filter(|s| s.to_ascii_lowercase().starts_with(&lower))
                .map(str::to_string)
                .collect()
        };
        match (reference, arg) {
            (CompletionRef::Resource("makercraft://skill/{name}"), "name") => skills::skills_list()
                .iter()
                .map(|s| s.name)
                .filter(|n| n.to_ascii_lowercase().starts_with(&lower))
                .map(str::to_string)
                .collect(),
            (CompletionRef::Resource("makercraft://workflow/{id}"), "id") => filter_list(&[
                "geometry_to_checked_plates",
                "fit_test_first_article",
                "prepare_makerspace_day",
                "board_bring_up",
            ]),
            (CompletionRef::Prompt("print-preflight"), "profile") => {
                filter_list(&["printer", "ender3", "prusa_mk4", "bambu_p1s"])
            }
            (CompletionRef::Prompt("print-preflight"), "material") => {
                filter_list(&["pla", "petg", "abs", "asa", "tpu"])
            }
            (CompletionRef::Prompt("cnc-setup"), "material") => {
                filter_list(&["plywood", "hardwood", "mdf", "acrylic", "aluminum"])
            }
            (CompletionRef::Prompt("cnc-setup"), "profile") => {
                filter_list(&["cnc", "happylab_cnc", "cnc_3018"])
            }
            (CompletionRef::Prompt("bench-debug"), "bus") => {
                filter_list(&["uart", "spi", "i2c", "scope", "dmm", "mcu"])
            }
            _ => Vec::new(),
        }
    }
}

fn env_truthy(var: &str) -> bool {
    std::env::var(var).ok().is_some_and(|v| {
        matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        )
    })
}

/// Build the configured MCP [`Server`] and run either stdio or Streamable HTTP (`--http`).
pub fn run_mcp(cfg: McpRunConfig) -> Result<(), String> {
    let confinement = if cfg.require_allow_path {
        Confinement::roots_required(&cfg.allow_paths)?
    } else if !cfg.allow_paths.is_empty() {
        Confinement::roots(&cfg.allow_paths)?
    } else {
        Confinement::unrestricted()
    };

    let tool_mode = if cfg.all_tools {
        ToolMode::All
    } else if cfg.compact {
        ToolMode::Core
    } else if env_truthy("MAKERCRAFT_MCP_ALL_TOOLS") {
        ToolMode::All
    } else if env_truthy("MAKERCRAFT_MCP_COMPACT") {
        ToolMode::Core
    } else {
        ToolMode::All
    };

    let options = ServerOptions {
        param_check: cfg.param_check,
        tool_mode,
        structured_content: cfg.structured,
        compact_json: tool_mode == ToolMode::Core,
        expose_meta_tools: false,
        strict_request_ids: false,
    };

    let host = MakerCraftHost::new(confinement);
    let mut server = Server::new(host, options);

    if let Some(bind) = cfg.http_bind {
        let token = resolve_token(cfg.http_token_file.as_deref(), "MAKERCRAFT_MCP_TOKEN")?;
        let running = spawn_http(
            server,
            HttpConfig {
                bind,
                token,
                info_file: cfg.http_info_file,
            },
        )?;
        running.wait();
        Ok(())
    } else {
        server
            .serve_stdio()
            .map_err(|e| format!("MCP stdio error: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_tools_are_explicitly_annotated_and_compact_mode_reduces_listing() -> Result<(), String> {
        let all = annotated_tools();
        assert_eq!(all.len(), makercraft_core::MCP_TOOL_COUNT);

        assert_eq!(
            all.last().and_then(|t| t["name"].as_str()),
            Some(mcp_app::TOOL_NAME),
            "makercraft_dashboard must stay last"
        );
        for t in &all {
            let name = t["name"].as_str().ok_or("tool missing name")?;
            assert!(
                MakerCraftHost::known_tool_effect(name).is_some(),
                "tool `{name}` missing explicit ToolEffect classification"
            );
            assert!(
                t["annotations"]["readOnlyHint"].is_boolean(),
                "missing annotation on `{name}`"
            );
            assert!(
                t["annotations"]["openWorldHint"].is_boolean(),
                "missing openWorldHint on `{name}`"
            );
        }

        let status = all
            .iter()
            .find(|t| t["name"] == "status")
            .ok_or("status missing")?;
        assert_eq!(status["annotations"]["readOnlyHint"], true);
        assert_eq!(status["annotations"]["openWorldHint"], false);

        let gate_run = all
            .iter()
            .find(|t| t["name"] == "gate_run")
            .ok_or("gate_run missing")?;
        assert_eq!(gate_run["annotations"]["readOnlyHint"], false);
        assert_eq!(gate_run["annotations"]["destructiveHint"], false);
        assert_eq!(gate_run["annotations"]["openWorldHint"], false);

        let grbl_jog = all
            .iter()
            .find(|t| t["name"] == "grbl_jog")
            .ok_or("grbl_jog missing")?;
        assert_eq!(grbl_jog["annotations"]["readOnlyHint"], false);
        assert_eq!(grbl_jog["annotations"]["openWorldHint"], true);

        let mut srv = Server::new(
            MakerCraftHost::new(Confinement::unrestricted()),
            ServerOptions {
                tool_mode: ToolMode::Core,
                compact_json: true,
                ..ServerOptions::default()
            },
        );
        let list = srv
            .handle_line(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#)
            .ok_or("no tools/list response")?;
        let tools = list["result"]["tools"]
            .as_array()
            .ok_or("missing tools array")?;
        assert_eq!(tools.len(), 13, "4 meta-tools + 9 core tools");

        let found = srv
            .handle_line(r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"find_commands","arguments":{"query":"gcode lint"}}}"#)
            .ok_or("no find_commands response")?;
        let found_text = found["result"]["content"][0]["text"]
            .as_str()
            .ok_or("missing find_commands text")?;
        assert!(found_text.contains("gcode_lint"), "{found_text}");
        Ok(())
    }

    #[test]
    fn initialize_exposes_instructions_resources_templates_prompts_and_completions(
    ) -> Result<(), String> {
        let mut srv = Server::new(
            MakerCraftHost::new(Confinement::unrestricted()),
            ServerOptions::default(),
        );
        let init = srv
            .handle_line(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#)
            .ok_or("no initialize response")?;
        assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
        assert!(init["result"]["instructions"]
            .as_str()
            .ok_or("missing instructions")?
            .contains("find_commands"));
        assert_eq!(
            init["result"]["capabilities"]["resources"]["subscribe"],
            true
        );
        assert!(init["result"]["capabilities"]["prompts"].is_object());
        assert!(init["result"]["capabilities"]["completions"].is_object());

        let res_list = srv
            .handle_line(r#"{"jsonrpc":"2.0","id":2,"method":"resources/list"}"#)
            .ok_or("no resources/list response")?;
        let res = res_list["result"]["resources"]
            .as_array()
            .ok_or("missing resources array")?;
        assert_eq!(
            res.len(),
            skills::skills_list().len() + 2,
            "8 skills + dashboard UI + makercraft://status"
        );
        assert!(res.iter().any(|r| r["uri"] == mcp_app::APP_URI));
        assert!(res.iter().any(|r| r["uri"] == "makercraft://status"));

        let tpls = srv
            .handle_line(r#"{"jsonrpc":"2.0","id":3,"method":"resources/templates/list"}"#)
            .ok_or("no templates response")?;
        assert_eq!(
            tpls["result"]["resourceTemplates"]
                .as_array()
                .ok_or("missing resourceTemplates")?
                .len(),
            2
        );

        let skill_read = srv
            .handle_line(r#"{"jsonrpc":"2.0","id":4,"method":"resources/read","params":{"uri":"makercraft://skill/makercraft-workflow"}}"#)
            .ok_or("no skill read response")?;
        assert!(
            skill_read["result"]["contents"][0]["text"]
                .as_str()
                .ok_or("missing skill text")?
                .len()
                > 50
        );

        let legacy_skill = srv
            .handle_line(r#"{"jsonrpc":"2.0","id":5,"method":"resources/read","params":{"uri":"skill://makercraft-grbl-cnc/SKILL.md"}}"#)
            .ok_or("no legacy skill response")?;
        assert!(
            legacy_skill["result"]["contents"][0]["text"]
                .as_str()
                .ok_or("missing legacy skill text")?
                .len()
                > 50
        );

        let ui_read = srv
            .handle_line(r#"{"jsonrpc":"2.0","id":6,"method":"resources/read","params":{"uri":"ui://makercraft/dashboard.html"}}"#)
            .ok_or("no ui read response")?;
        assert!(ui_read["result"]["contents"][0]["text"]
            .as_str()
            .ok_or("missing ui html")?
            .contains("<!doctype html>"));

        let comp_skill = srv
            .handle_line(r#"{"jsonrpc":"2.0","id":7,"method":"completion/complete","params":{"ref":{"type":"ref/resource","uri":"makercraft://skill/{name}"},"argument":{"name":"name","value":"makercraft-g"}}}"#)
            .ok_or("no skill completion")?;
        assert_eq!(
            comp_skill["result"]["completion"]["values"],
            json!(["makercraft-grbl-cnc"])
        );

        let comp_prompt = srv
            .handle_line(r#"{"jsonrpc":"2.0","id":8,"method":"completion/complete","params":{"ref":{"type":"ref/prompt","name":"cnc-setup"},"argument":{"name":"material","value":"al"}}}"#)
            .ok_or("no prompt completion")?;
        assert_eq!(
            comp_prompt["result"]["completion"]["values"],
            json!(["aluminum"])
        );

        let pr = srv
            .handle_line(r#"{"jsonrpc":"2.0","id":9,"method":"prompts/get","params":{"name":"print-preflight","arguments":{"dir":"./box","profile":"prusa_mk4","material":"petg"}}}"#)
            .ok_or("no prompt get")?;
        let pr_text = pr["result"]["messages"][0]["content"]["text"]
            .as_str()
            .ok_or("missing prompt text")?;
        assert!(pr_text.contains("prusa_mk4"), "{pr_text}");
        assert!(pr_text.contains("gcode_check"), "{pr_text}");
        Ok(())
    }

    #[test]
    fn batch_dry_run_strict_param_check_and_dashboard_rich_output_work() -> Result<(), String> {
        let mut srv = Server::new(
            MakerCraftHost::new(Confinement::unrestricted()),
            ServerOptions {
                param_check: ParamCheck::Strict,
                ..ServerOptions::default()
            },
        );

        // Strict param check catches typos with helpful suggestions.
        let bad = srv
            .handle_line(r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"gcode_lint","arguments":{"gcod":"G21"}}}"#)
            .ok_or("no bad param response")?;
        assert_eq!(bad["result"]["isError"], true);
        let bad_text = bad["result"]["content"][0]["text"]
            .as_str()
            .ok_or("missing bad param text")?;
        assert!(bad_text.contains("gcode"), "{bad_text}");

        // Meta-tool `batch` with dry_run + progressToken works even in Full mode.
        let dry = srv
            .handle_line(r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"batch","arguments":{"commands":[{"command":"calc_feeds_speeds","params":{"material":"plywood","tool_dia_mm":6.0,"flutes":2,"rpm":18000.0}}],"dry_run":true,"timings":true},"_meta":{"progressToken":"mk1"}}}"#)
            .ok_or("no batch response")?;
        assert_eq!(dry["result"]["isError"], false);
        assert!(srv
            .drain_notifications()
            .iter()
            .any(|n| n["method"] == "notifications/progress"));

        // SEP-1865 dashboard rich output returns both content and structuredContent.
        let dash = srv
            .handle_line(r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"makercraft_dashboard","arguments":{}}}"#)
            .ok_or("no dashboard response")?;
        assert_eq!(dash["result"]["isError"], false);
        assert!(dash["result"]["content"][0]["text"]
            .as_str()
            .ok_or("missing dashboard text")?
            .contains("MakerCraft bench ready"));
        assert!(dash["result"]["structuredContent"]["status"].is_object());
        assert!(dash["result"]["structuredContent"]["printer"].is_object());
        assert!(dash["result"]["structuredContent"]["cnc"].is_object());

        // Local-only and dynamic resource boundaries.
        let host = MakerCraftHost::new(Confinement::unrestricted());
        assert!(host.is_local_only(mcp_app::TOOL_NAME));
        assert!(!host.is_local_only("status"));
        assert!(!host.is_dynamic_resource("skill://makercraft-workflow/SKILL.md"));
        assert!(!host.is_dynamic_resource("ui://makercraft/dashboard.html"));
        assert!(!host.is_dynamic_resource("makercraft://skill/makercraft-workflow"));
        assert!(host.is_dynamic_resource("makercraft://status"));
        Ok(())
    }

    #[test]
    fn confinement_blocks_paths_outside_allowed_roots() -> Result<(), String> {
        // Not the temp folder: on GitHub its path holds a short name (RUNNER~1), which is refused.
        let allowed = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let host = MakerCraftHost::new(Confinement::roots(&[allowed])?);
        assert!(host.pre_call_check("status", &json!({})).is_ok());
        let blocked = host.pre_call_check(
            "dxf_inspect",
            &json!({"path": "C:\\Windows\\System32\\drivers\\etc\\hosts"}),
        );
        assert!(
            blocked.is_err(),
            "a path outside the folder must be refused"
        );
        Ok(())
    }
}
