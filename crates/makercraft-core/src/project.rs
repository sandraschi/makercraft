//! Multi-discipline maker project inspector: BOM / cut-list CSV parser,
//! batch STL auditor (watertightness, volume, mass, bed-fit), and artifact
//! discovery (DXF/SVG drawings, docs, embedded firmware).

use crate::{parse_stl, pick_profile, FilamentMaterial, MachineProfile, MakerError, StlMesh};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// One line item parsed from a cut-list or BOM CSV.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BomItem {
    pub kind: String,
    pub part: String,
    pub qty: u32,
    /// The quantity in the file is not a whole number above zero; `qty` is then 1 or 0.
    #[serde(default)]
    pub qty_unclear: bool,
    pub size_mm: String,
    pub notes: String,
    pub suggested_location: String,
}

/// Audit result for one STL file in a project.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StlPartAudit {
    pub file_name: String,
    pub path: String,
    pub qty: u32,
    pub triangles: usize,
    pub size_mm: [f64; 3],
    pub volume_cm3_each: f64,
    pub est_mass_g_each: f64,
    pub est_mass_g_total: f64,
    pub watertight: bool,
    /// Why a part is not watertight (and degenerate slivers even when it is).
    #[serde(default)]
    pub topology: MeshTopology,
    pub fits_bed: bool,
    pub fit_note: String,
}

/// Complete report for a multi-discipline hardware project folder.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectReport {
    pub name: String,
    pub root: String,
    pub printer_profile: String,
    pub material: String,
    pub bom_csv_path: Option<String>,
    pub bom_items: Vec<BomItem>,
    pub stl_audits: Vec<StlPartAudit>,
    pub total_stl_files: usize,
    pub total_printed_parts: u32,
    pub total_volume_cm3: f64,
    pub total_est_mass_g: f64,
    pub total_est_cost_eur: f64,
    pub all_watertight: bool,
    pub all_fit_bed: bool,
    pub drawings: Vec<String>,
    pub docs: Vec<String>,
    pub firmware_detected: Option<String>,
}

/// Parse a single CSV line handling double-quoted fields with embedded commas.
#[must_use]
pub fn parse_csv_row(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                if in_quotes && chars.peek() == Some(&'"') {
                    cur.push('"');
                    let _ = chars.next();
                } else {
                    in_quotes = !in_quotes;
                }
            }
            ',' if !in_quotes => {
                fields.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    fields.push(cur.trim().to_string());
    fields
}

/// Parse a maker cut-list / BOM CSV (`kind,part,qty,size (mm),notes`).
#[must_use]
pub fn parse_bom_csv(csv_text: &str) -> Vec<BomItem> {
    let mut items = Vec::new();
    for (idx, raw_line) in csv_text.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let cols = parse_csv_row(line);
        if idx == 0
            && cols
                .first()
                .map(|h| h.eq_ignore_ascii_case("kind") || h.eq_ignore_ascii_case("category"))
                .unwrap_or(false)
        {
            continue;
        }
        if cols.len() < 3 {
            continue;
        }
        let kind = cols.first().cloned().unwrap_or_default();
        let part = cols.get(1).cloned().unwrap_or_default();
        let read = cols.get(2).and_then(|s| s.trim().parse::<u32>().ok());
        let qty = read.unwrap_or(1);
        let qty_unclear = read.is_none_or(|n| n == 0);
        let size_mm = cols.get(3).cloned().unwrap_or_default();
        let notes = cols.get(4).cloned().unwrap_or_default();
        let suggested_location = suggest_location(&kind, &size_mm);
        items.push(BomItem {
            kind,
            part,
            qty,
            qty_unclear,
            size_mm,
            notes,
            suggested_location,
        });
    }
    items
}

fn suggest_location(kind: &str, size_mm: &str) -> String {
    match kind.to_ascii_lowercase().as_str() {
        "wood" | "plywood" | "timber" => "Makerspace woodshop".to_string(),
        "steel" | "metal" | "aluminum" => {
            if size_mm.contains("1134") || size_mm.contains("1000") {
                "Makerspace metal saw / supplier cut".to_string()
            } else {
                "Home / Makerspace".to_string()
            }
        }
        "printed" | "3d" | "stl" => "Home printer or makerspace 3D printer".to_string(),
        "electronics" | "pcb" => "Home bench or makerspace electronics lab".to_string(),
        "buy" | "hardware" | "fastener" => "Order / Hardware store".to_string(),
        _ => "Home / Makerspace".to_string(),
    }
}

/// Edge topology of a triangle soup after welding vertices on a 1e-3 mm grid.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeshTopology {
    /// Triangles that collapse to a line or a point once welded (skipped for the edge counts).
    pub degenerate_triangles: usize,
    /// Edges used by one triangle only: holes or cracks in the surface.
    pub open_edges: usize,
    /// Edges used by more than two triangles: bodies touching along an edge, or duplicate faces.
    pub non_manifold_edges: usize,
}

impl MeshTopology {
    /// Closed, manifold surface. Degenerate triangles alone do not make a mesh open:
    /// slicers drop them the same way.
    #[must_use]
    pub fn closed(&self) -> bool {
        self.open_edges == 0 && self.non_manifold_edges == 0
    }

    /// Short text for a table cell: "Closed", "Closed (4 slivers)" or
    /// "Open: 3 open edges, 2 non-manifold".
    #[must_use]
    pub fn summary(&self) -> String {
        let slivers = match self.degenerate_triangles {
            0 => String::new(),
            1 => " (1 sliver)".to_string(),
            n => format!(" ({n} slivers)"),
        };
        if self.closed() {
            return format!("Closed{slivers}");
        }
        let mut parts = Vec::new();
        if self.open_edges > 0 {
            parts.push(format!("{} open edges", self.open_edges));
        }
        if self.non_manifold_edges > 0 {
            parts.push(format!("{} non-manifold", self.non_manifold_edges));
        }
        format!("Open: {}{slivers}", parts.join(", "))
    }
}

/// Count degenerate triangles, open edges and non-manifold edges, welding vertices
/// on a 1e-3 mm grid first (float noise along boolean seams is not a hole).
#[must_use]
pub fn mesh_topology(mesh: &StlMesh) -> MeshTopology {
    let quant = |v: [f32; 3]| -> [i64; 3] {
        [
            (f64::from(v[0]) * 1000.0).round() as i64,
            (f64::from(v[1]) * 1000.0).round() as i64,
            (f64::from(v[2]) * 1000.0).round() as i64,
        ]
    };
    let mut edge_counts: HashMap<([i64; 3], [i64; 3]), u32> =
        HashMap::with_capacity(mesh.triangles.len().saturating_mul(2));
    let mut topo = MeshTopology::default();
    for tri in &mesh.triangles {
        let q = [
            quant(tri.verts[0]),
            quant(tri.verts[1]),
            quant(tri.verts[2]),
        ];
        if q[0] == q[1] || q[1] == q[2] || q[0] == q[2] {
            topo.degenerate_triangles += 1;
            continue;
        }
        for (i, j) in [(0, 1), (1, 2), (2, 0)] {
            let key = if q[i] <= q[j] {
                (q[i], q[j])
            } else {
                (q[j], q[i])
            };
            *edge_counts.entry(key).or_insert(0) += 1;
        }
    }
    if edge_counts.is_empty() {
        // Nothing left to close: report it as open rather than as a closed solid.
        topo.open_edges = mesh.triangles.len().max(1);
        return topo;
    }
    for &c in edge_counts.values() {
        match c {
            1 => topo.open_edges += 1,
            2 => {}
            _ => topo.non_manifold_edges += 1,
        }
    }
    topo
}

/// Compute signed mesh volume in cubic centimetres and check manifold watertightness
/// (see [`mesh_topology`]: no open and no non-manifold edges after welding to 1e-3 mm).
#[must_use]
pub fn analyze_stl_geometry(mesh: &StlMesh) -> (f64, bool) {
    let mut signed_vol_mm3 = 0.0_f64;
    for tri in &mesh.triangles {
        let a = [
            f64::from(tri.verts[0][0]),
            f64::from(tri.verts[0][1]),
            f64::from(tri.verts[0][2]),
        ];
        let b = [
            f64::from(tri.verts[1][0]),
            f64::from(tri.verts[1][1]),
            f64::from(tri.verts[1][2]),
        ];
        let c = [
            f64::from(tri.verts[2][0]),
            f64::from(tri.verts[2][1]),
            f64::from(tri.verts[2][2]),
        ];
        let cross = [
            b[1] * c[2] - b[2] * c[1],
            b[2] * c[0] - b[0] * c[2],
            b[0] * c[1] - b[1] * c[0],
        ];
        signed_vol_mm3 += (a[0] * cross[0] + a[1] * cross[1] + a[2] * cross[2]) / 6.0;
    }

    let watertight = mesh_topology(mesh).closed();
    let volume_cm3 = (signed_vol_mm3.abs() / 1000.0 * 100.0).round() / 100.0;
    (volume_cm3, watertight)
}

/// Audit a single STL file against a machine profile and filament material.
/// Uses a realistic 0.55 effective fill factor (3 walls + 30% infill) for mass estimation.
pub fn audit_stl_file(
    path: &Path,
    qty: u32,
    profile: &MachineProfile,
    material: FilamentMaterial,
) -> Result<StlPartAudit, MakerError> {
    let bytes = std::fs::read(path)
        .map_err(|e| MakerError::Parse(format!("read {}: {e}", path.display())))?;
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("part.stl")
        .to_string();
    let mesh = parse_stl(&file_name, &bytes)?;
    let dx = (f64::from(mesh.max[0] - mesh.min[0]).abs() * 10.0).round() / 10.0;
    let dy = (f64::from(mesh.max[1] - mesh.min[1]).abs() * 10.0).round() / 10.0;
    let dz = (f64::from(mesh.max[2] - mesh.min[2]).abs() * 10.0).round() / 10.0;

    let (vol_cm3, _) = analyze_stl_geometry(&mesh);
    let topology = mesh_topology(&mesh);
    let watertight = topology.closed();
    // 3 walls + 30% infill averages ~55% of solid volume on small functional brackets/spacers.
    let fill_factor = 0.55;
    let mass_each = ((vol_cm3 * fill_factor * material.density_g_cm3()) * 10.0).round() / 10.0;
    let mass_total = ((mass_each * f64::from(qty)) * 10.0).round() / 10.0;

    let fits_normal = dx <= profile.bed_x_mm && dy <= profile.bed_y_mm && dz <= profile.max_z_mm;
    let fits_rotated = dy <= profile.bed_x_mm && dx <= profile.bed_y_mm && dz <= profile.max_z_mm;
    let fits_bed = fits_normal || fits_rotated;
    let fit_note = if fits_normal {
        "fits bed".to_string()
    } else if fits_rotated {
        "fits bed (rotate 90 deg XY)".to_string()
    } else {
        format!(
            "exceeds {} ({}x{}x{} mm)",
            profile.name, profile.bed_x_mm, profile.bed_y_mm, profile.max_z_mm
        )
    };

    Ok(StlPartAudit {
        file_name,
        path: path.display().to_string(),
        qty,
        triangles: mesh.triangles.len(),
        size_mm: [dx, dy, dz],
        volume_cm3_each: vol_cm3,
        est_mass_g_each: mass_each,
        est_mass_g_total: mass_total,
        watertight,
        topology,
        fits_bed,
        fit_note,
    })
}

/// The row of the parts list for a file: the row named after it, else the only row that mentions
/// it as a whole word. `arm.stl` is not `arm_left.stl`.
pub(crate) fn match_bom<'a>(file_name: &str, bom: &'a [BomItem]) -> Option<&'a BomItem> {
    let lower = file_name.to_ascii_lowercase();
    let stem = lower.strip_suffix(".stl").unwrap_or(&lower);
    let exact = bom.iter().find(|item| {
        let p = item.part.trim().to_ascii_lowercase();
        p == lower || p == stem
    });
    if exact.is_some() {
        return exact;
    }
    let mentions = |item: &&BomItem| {
        let p = item.part.to_ascii_lowercase();
        let part_of_word = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
        p.match_indices(stem).any(|(at, _)| {
            let before = p[..at].chars().next_back();
            let after = p[at + stem.len()..].chars().next();
            !before.is_some_and(part_of_word) && !after.is_some_and(part_of_word)
        })
    };
    let mut found = bom.iter().filter(mentions);
    let first = found.next();
    first.filter(|_| found.next().is_none())
}

fn collect_files_with_ext(dir: &Path, exts: &[&str]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        if path.is_file() {
            if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                if exts.iter().any(|want| ext.eq_ignore_ascii_case(want)) {
                    out.push(path);
                }
            }
        }
    }
    out.sort();
    out
}

/// Inspect a multi-discipline hardware project folder (e.g. `organcraft/hardware/pedalboard`).
pub fn inspect_project(
    root: &Path,
    profile_name: &str,
    material: FilamentMaterial,
) -> Result<ProjectReport, MakerError> {
    if !root.is_dir() {
        return Err(MakerError::Parse(format!(
            "project path is not a directory: {}",
            root.display()
        )));
    }
    let profile = pick_profile(if profile_name.trim().is_empty() {
        "printer"
    } else {
        profile_name
    });
    let name = root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("maker-project")
        .to_string();

    // 1. Discover BOM / cut-list CSV (root or drawings/)
    let mut csv_candidates = collect_files_with_ext(root, &["csv"]);
    csv_candidates.extend(collect_files_with_ext(&root.join("drawings"), &["csv"]));
    let bom_csv = csv_candidates
        .iter()
        .find(|p| {
            let n = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            n.contains("cut_list") || n.contains("bom")
        })
        .or_else(|| csv_candidates.first())
        .cloned();

    let (bom_csv_path, bom_items) = match bom_csv {
        Some(p) => {
            let text = std::fs::read_to_string(&p).unwrap_or_default();
            (Some(p.display().to_string()), parse_bom_csv(&text))
        }
        None => (None, Vec::new()),
    };

    // 2. Discover & audit STLs (stl/, fabrication/stl/ or root)
    let fabrication = root.join("fabrication");
    let mut stl_paths = collect_files_with_ext(&root.join("stl"), &["stl"]);
    stl_paths.extend(collect_files_with_ext(&fabrication.join("stl"), &["stl"]));
    stl_paths.extend(collect_files_with_ext(root, &["stl"]));
    let mut stl_audits = Vec::with_capacity(stl_paths.len());
    for stl_path in &stl_paths {
        let fname = stl_path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let qty = match_bom(fname, &bom_items).map_or(1, |item| item.qty.max(1));
        if let Ok(audit) = audit_stl_file(stl_path, qty, &profile, material) {
            stl_audits.push(audit);
        }
    }

    let total_printed_parts: u32 = stl_audits.iter().map(|a| a.qty).sum();
    let total_volume_cm3: f64 = (stl_audits
        .iter()
        .map(|a| a.volume_cm3_each * f64::from(a.qty))
        .sum::<f64>()
        * 100.0)
        .round()
        / 100.0;
    let total_est_mass_g: f64 =
        (stl_audits.iter().map(|a| a.est_mass_g_total).sum::<f64>() * 10.0).round() / 10.0;
    // Typical PETG/PLA spool cost ~24 EUR / kg.
    let total_est_cost_eur = ((total_est_mass_g / 1000.0) * 24.0 * 100.0).round() / 100.0;
    let all_watertight = stl_audits.iter().all(|a| a.watertight);
    let all_fit_bed = stl_audits.iter().all(|a| a.fits_bed);

    // 3. Discover 2D drawings, docs, and firmware
    let mut drawings = collect_files_with_ext(&root.join("drawings"), &["dxf", "svg", "pdf"]);
    drawings.extend(collect_files_with_ext(
        &fabrication.join("dxf_svg"),
        &["dxf", "svg"],
    ));
    drawings.extend(collect_files_with_ext(root, &["dxf", "svg"]));
    let drawings = drawings
        .into_iter()
        .map(|p| p.display().to_string())
        .collect();

    let docs = collect_files_with_ext(root, &["md"])
        .into_iter()
        .map(|p| p.display().to_string())
        .collect();

    let firmware_detected = if root.join("firmware").join("Cargo.toml").is_file() {
        Some("Rust embedded (firmware/Cargo.toml)".to_string())
    } else if root.join("firmware").is_dir() {
        Some(root.join("firmware").display().to_string())
    } else if root.join("platformio.ini").is_file() {
        Some("PlatformIO (platformio.ini)".to_string())
    } else {
        None
    };

    Ok(ProjectReport {
        name,
        root: root.display().to_string(),
        printer_profile: profile.name.to_string(),
        material: material.label().to_string(),
        bom_csv_path,
        bom_items,
        total_stl_files: stl_audits.len(),
        stl_audits,
        total_printed_parts,
        total_volume_cm3,
        total_est_mass_g,
        total_est_cost_eur,
        all_watertight,
        all_fit_bed,
        drawings,
        docs,
        firmware_detected,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample_calibration_part_stl;

    #[test]
    fn csv_parser_handles_quoted_commas() {
        let sample = "kind,part,qty,size (mm),notes\nwood,base board,1,1134 x 780 x 18,\"birch plywood, grade B\"\nprinted,spring_seat.stl,60,,\"one on base, one under key\"\n";
        let items = parse_bom_csv(sample);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].kind, "wood");
        assert_eq!(items[0].notes, "birch plywood, grade B");
        assert_eq!(items[1].qty, 60);
    }

    #[test]
    fn sample_calibration_cube_is_watertight_and_has_volume() {
        let mesh = sample_calibration_part_stl();
        let (vol, watertight) = analyze_stl_geometry(&mesh);
        assert!(watertight, "calibration cube must be watertight");
        assert!(
            vol > 0.1,
            "calibration cube volume should be > 0.1 cm3, got {vol}"
        );
    }

    #[test]
    fn topology_tells_holes_slivers_and_non_manifold_edges_apart() {
        let cube = sample_calibration_part_stl();
        assert_eq!(mesh_topology(&cube), MeshTopology::default());

        let mut open = cube.clone();
        open.triangles.pop();
        let t = mesh_topology(&open);
        assert_eq!(t.open_edges, 3);
        assert!(!t.closed());

        // A sliver (two corners within float noise) is reported but does not open the mesh.
        let mut sliver = cube.clone();
        let v = sliver.triangles[0].verts[0];
        sliver.triangles.push(crate::StlTriangle {
            normal: [0.0, 0.0, 1.0],
            verts: [
                v,
                [v[0] + 0.000_01, v[1], v[2]],
                sliver.triangles[0].verts[1],
            ],
        });
        let t = mesh_topology(&sliver);
        assert_eq!(t.degenerate_triangles, 1);
        assert!(t.closed());

        let mut doubled = cube.clone();
        doubled.triangles.push(cube.triangles[0]);
        let t = mesh_topology(&doubled);
        assert_eq!(t.non_manifold_edges, 3);
        assert!(!t.closed());
    }

    #[test]
    fn topology_summary_reads_well_in_a_table() {
        assert_eq!(MeshTopology::default().summary(), "Closed");
        let slivers = MeshTopology {
            degenerate_triangles: 4,
            ..MeshTopology::default()
        };
        assert_eq!(slivers.summary(), "Closed (4 slivers)");
        let broken = MeshTopology {
            degenerate_triangles: 1,
            open_edges: 3,
            non_manifold_edges: 2,
        };
        assert_eq!(
            broken.summary(),
            "Open: 3 open edges, 2 non-manifold (1 sliver)"
        );
    }
}
