//! First-run onboarding & environment tool probe (roadmap E14 slice 1):
//! Probes CAD/generator CLIs, slicers, embedded firmware tools, sigrok-cli, serial ports,
//! loaded city packs, and `~/.craft/ai_config.json` (redacted - never echoes keys).

use crate::device_bench::probe_device_bench_tools;
use crate::geometry_source::{find_on_path, GeometrySource, StencilCraftAdapter};
use crate::llm_config::CraftAiConfig;
use crate::packs::{load_layers, PackKind};
use crate::slicer::probe_slicers;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolProbeEntry {
    pub name: String,
    pub category: String,
    pub available: bool,
    pub path: Option<String>,
    pub install_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnboardingProbeReport {
    pub tools: Vec<ToolProbeEntry>,
    pub ready_count: usize,
    pub missing_count: usize,
    pub serial_ports_count: usize,
    pub city_packs: Vec<String>,
    pub llm_provider: String,
    pub llm_model_set: bool,
    pub llm_keys_present: BTreeMap<String, bool>,
    pub app_usable_without_llm: bool,
}

/// Run a comprehensive, read-only, offline-safe onboarding probe of the host machine.
#[must_use]
pub fn run_onboarding_probe() -> OnboardingProbeReport {
    let mut tools = Vec::new();

    // 1. CAD / generator CLIs
    for (bin, hint) in [
        (
            "uv",
            "Install uv (https://docs.astral.sh/uv/) for Python CAD generator scripts.",
        ),
        (
            "solidcraft-cli",
            "Optional: build or install SolidCraft CLI for parametric 3D scripts.",
        ),
        (
            "cadcraft-cli",
            "Optional: build or install CADCraft CLI for 2D DXF generation.",
        ),
    ] {
        let hit = find_on_path(bin);
        tools.push(ToolProbeEntry {
            name: bin.to_string(),
            category: "cad".to_string(),
            available: hit.is_some(),
            path: hit.map(|p| p.to_string_lossy().replace('\\', "/")),
            install_hint: hint.to_string(),
        });
    }

    let stencil = StencilCraftAdapter.locate();
    tools.push(ToolProbeEntry {
        name: StencilCraftAdapter.tool_binary().to_string(),
        category: "cad".to_string(),
        available: stencil.is_some(),
        path: stencil.map(|p| p.to_string_lossy().replace('\\', "/")),
        install_hint: "Optional: install StencilCraft for knife plotter job files and 2D DXF."
            .to_string(),
    });

    // 2. Slicers
    for s in probe_slicers() {
        let hint = match s.kind {
            crate::slicer::SlicerKind::PrusaSlicer => {
                "Install PrusaSlicer for CLI slicing and plate G-code generation."
            }
            crate::slicer::SlicerKind::OrcaSlicer => {
                "Install OrcaSlicer as an alternative CLI slicer."
            }
        };
        tools.push(ToolProbeEntry {
            name: s.kind.as_str().to_string(),
            category: "slicer".to_string(),
            available: s.available,
            path: s.executable,
            install_hint: hint.to_string(),
        });
    }

    // 3. Embedded / firmware toolchain
    for t in probe_device_bench_tools() {
        let hint = match t.binary.as_str() {
            "cargo" | "rustup" => "Install Rust via https://rustup.rs/ for firmware builds.",
            "elf2uf2-rs" => "cargo install elf2uf2-rs (converts RP2040 ELF binaries to UF2).",
            "picotool" => "Optional: install Raspberry Pi picotool for RP2040/RP2350 flashing.",
            _ => "Optional: cargo install probe-rs-tools for SWD/JTAG debugging.",
        };
        tools.push(ToolProbeEntry {
            name: t.binary,
            category: "embedded".to_string(),
            available: t.available,
            path: t.path,
            install_hint: hint.to_string(),
        });
    }

    // 4. Logic analyzer CLI
    let sigrok = find_on_path("sigrok-cli");
    tools.push(ToolProbeEntry {
        name: "sigrok-cli".to_string(),
        category: "instruments".to_string(),
        available: sigrok.is_some(),
        path: sigrok.map(|p| p.to_string_lossy().replace('\\', "/")),
        install_hint: "Optional: install sigrok-cli for USB logic analyzer captures.".to_string(),
    });

    let ready_count = tools.iter().filter(|t| t.available).count();
    let missing_count = tools.len().saturating_sub(ready_count);

    let serial_ports_count = makercraft_hal::live::list_serial_ports()
        .get("ports")
        .and_then(|v| v.as_array())
        .map_or(0, Vec::len);

    let (registry, _) = load_layers(None);
    let city_packs: Vec<String> = registry
        .by_kind(PackKind::City)
        .into_iter()
        .map(|p| p.manifest.id.clone())
        .collect();

    let cfg = CraftAiConfig::load();
    let pid = cfg.effective_provider();
    let llm_keys_present: BTreeMap<String, bool> = cfg
        .keys_present()
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();

    OnboardingProbeReport {
        tools,
        ready_count,
        missing_count,
        serial_ports_count,
        city_packs,
        llm_provider: pid.id().to_string(),
        llm_model_set: !cfg.effective_model().is_empty(),
        llm_keys_present,
        app_usable_without_llm: true,
    }
}

/// JSON dispatch helper for `onboarding.probe`.
#[must_use]
pub fn probe_json() -> serde_json::Value {
    let rep = run_onboarding_probe();
    serde_json::to_value(&rep).unwrap_or_else(|e| serde_json::json!({"error": e.to_string()}))
}
