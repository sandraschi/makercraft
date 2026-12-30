//! STL to interlocking laser-cut plywood kit board generator (Path A).
//!
//! Slices any 3D triangle mesh (`StlMesh`) into either:
//! - **Waffle (egg-crate) interlocking ribs**: orthogonal X and Y slice planes with
//!   automatic half-lap slots at every intersection, sized to `material_thickness_mm - kerf_mm`.
//! - **Stacked contour slices**: Z-plane slices with two vertical alignment dowel holes.
//!
//! Parts are numbered (`X1..Xn`, `Y1..Ym` or `Z1..Zk`), packed onto one or more plywood
//! sheets, and exported as hairline SVG (red `#FF0000` cut, blue `#0000FF` engrave),
//! R12 DXF, and a step-by-step Markdown assembly guide.

use crate::stl::StlMesh;
use crate::MakerError;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaffleMode {
    Waffle,
    Stacked,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaffleParams {
    pub mode: WaffleMode,
    pub material_thickness_mm: f64,
    pub kerf_mm: f64,
    pub x_slices: usize,
    pub y_slices: usize,
    pub z_slices: usize,
    pub sheet_w_mm: f64,
    pub sheet_h_mm: f64,
    pub margin_mm: f64,
    pub fret_tabs: bool,
    pub dowel_diameter_mm: f64,
}

impl Default for WaffleParams {
    fn default() -> Self {
        Self {
            mode: WaffleMode::Waffle,
            material_thickness_mm: 3.0,
            kerf_mm: 0.15,
            x_slices: 5,
            y_slices: 5,
            z_slices: 8,
            sheet_w_mm: 600.0,
            sheet_h_mm: 400.0,
            margin_mm: 6.0,
            fret_tabs: true,
            dowel_diameter_mm: 4.0,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct WaffleSlot {
    pub mate_id: String,
    pub u_mm: f64,
    pub v_from_mm: f64,
    pub v_to_mm: f64,
    pub width_mm: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SlicePart {
    pub id: String,
    pub axis: String,
    pub plane_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    pub contour_count: usize,
    pub slot_count: usize,
    #[serde(skip_serializing)]
    pub contours: Vec<Vec<[f64; 2]>>,
    #[serde(skip_serializing)]
    pub slots: Vec<WaffleSlot>,
    #[serde(skip_serializing)]
    pub holes: Vec<[f64; 3]>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlacedPart {
    pub id: String,
    pub sheet_index: usize,
    pub x_mm: f64,
    pub y_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct WaffleReport {
    pub mesh_name: String,
    pub mode: WaffleMode,
    pub material_thickness_mm: f64,
    pub kerf_mm: f64,
    pub slot_width_mm: f64,
    pub part_count: usize,
    pub total_slots: usize,
    pub sheet_count: usize,
    pub sheet_w_mm: f64,
    pub sheet_h_mm: f64,
    pub fret_tabs: bool,
    pub parts: Vec<SlicePart>,
    pub placements: Vec<PlacedPart>,
    pub warnings: Vec<String>,
    pub assembly_md: String,
    #[serde(skip_serializing)]
    pub sheets_svg: Vec<String>,
    #[serde(skip_serializing)]
    pub sheets_dxf: Vec<String>,
}

/// Slice a 3D mesh into interlocking waffle ribs or stacked contour plates.
pub fn generate_waffle_kit(
    mesh: &StlMesh,
    params: &WaffleParams,
) -> Result<WaffleReport, MakerError> {
    if mesh.triangles.is_empty() {
        return Err(MakerError::Parse("STL mesh has no triangles".to_string()));
    }
    if params.material_thickness_mm <= 0.2 || params.material_thickness_mm > 30.0 {
        return Err(MakerError::Parse(
            "material_thickness_mm must be between 0.2 and 30.0".to_string(),
        ));
    }
    if params.kerf_mm < 0.0 || params.kerf_mm >= params.material_thickness_mm {
        return Err(MakerError::Parse(
            "kerf_mm must be >= 0 and smaller than material_thickness_mm".to_string(),
        ));
    }
    if params.sheet_w_mm < 40.0 || params.sheet_h_mm < 40.0 {
        return Err(MakerError::Parse(
            "sheet dimensions must be at least 40x40 mm".to_string(),
        ));
    }

    let slot_w = (params.material_thickness_mm - params.kerf_mm).max(0.4);
    let mut warnings = Vec::new();
    let mut parts = Vec::new();

    match params.mode {
        WaffleMode::Waffle => {
            let nx = params.x_slices.clamp(2, 40);
            let ny = params.y_slices.clamp(2, 40);
            let xs = even_planes(f64::from(mesh.min[0]), f64::from(mesh.max[0]), nx);
            let ys = even_planes(f64::from(mesh.min[1]), f64::from(mesh.max[1]), ny);

            type RawSlice = (usize, f64, Vec<Vec<[f64; 2]>>);
            let mut x_raw: Vec<RawSlice> = Vec::new();
            for (idx, x) in xs.iter().copied().enumerate() {
                let segs = slice_mesh_plane(mesh, 0, x);
                let contours = stitch_segments(&segs);
                if !contours.is_empty() {
                    x_raw.push((idx + 1, x, contours));
                }
            }

            let mut y_raw: Vec<RawSlice> = Vec::new();
            for (idx, y) in ys.iter().copied().enumerate() {
                let segs = slice_mesh_plane(mesh, 1, y);
                let contours = stitch_segments(&segs);
                if !contours.is_empty() {
                    y_raw.push((idx + 1, y, contours));
                }
            }

            if x_raw.is_empty() || y_raw.is_empty() {
                return Err(MakerError::Parse(
                    "mesh produced no valid X or Y cross-sections".to_string(),
                ));
            }

            let mut x_slots: Vec<Vec<WaffleSlot>> = vec![Vec::new(); x_raw.len()];
            let mut y_slots: Vec<Vec<WaffleSlot>> = vec![Vec::new(); y_raw.len()];

            for (xi, (x_num, x_pos, x_contours)) in x_raw.iter().enumerate() {
                let (x_umin, x_umax, x_vmin, x_vmax) = contours_bbox(x_contours);
                for (yi, (y_num, y_pos, y_contours)) in y_raw.iter().enumerate() {
                    let (y_umin, y_umax, y_vmin, y_vmax) = contours_bbox(y_contours);
                    if *y_pos <= x_umin + slot_w || *y_pos >= x_umax - slot_w {
                        continue;
                    }
                    if *x_pos <= y_umin + slot_w || *x_pos >= y_umax - slot_w {
                        continue;
                    }
                    let z_lo = x_vmin.max(y_vmin);
                    let z_hi = x_vmax.min(y_vmax);
                    if z_hi - z_lo <= slot_w * 1.5 {
                        continue;
                    }
                    let z_mid = 0.5 * (z_lo + z_hi);
                    // X rib gets lower half-lap slot; Y rib gets upper half-lap slot.
                    x_slots[xi].push(WaffleSlot {
                        mate_id: format!("Y{y_num}"),
                        u_mm: *y_pos,
                        v_from_mm: z_lo,
                        v_to_mm: z_mid,
                        width_mm: slot_w,
                    });
                    y_slots[yi].push(WaffleSlot {
                        mate_id: format!("X{x_num}"),
                        u_mm: *x_pos,
                        v_from_mm: z_mid,
                        v_to_mm: z_hi,
                        width_mm: slot_w,
                    });
                }
            }

            for ((x_num, x_pos, contours), slots) in x_raw.into_iter().zip(x_slots) {
                parts.push(normalize_slice_part(
                    format!("X{x_num}"),
                    "X",
                    x_pos,
                    contours,
                    slots,
                    Vec::new(),
                ));
            }
            for ((y_num, y_pos, contours), slots) in y_raw.into_iter().zip(y_slots) {
                parts.push(normalize_slice_part(
                    format!("Y{y_num}"),
                    "Y",
                    y_pos,
                    contours,
                    slots,
                    Vec::new(),
                ));
            }
        }
        WaffleMode::Stacked => {
            let nz = params.z_slices.clamp(2, 80);
            let zs = even_planes(f64::from(mesh.min[2]), f64::from(mesh.max[2]), nz);
            let cx = 0.5 * (f64::from(mesh.min[0]) + f64::from(mesh.max[0]));
            let cy = 0.5 * (f64::from(mesh.min[1]) + f64::from(mesh.max[1]));
            let span_x = (f64::from(mesh.max[0]) - f64::from(mesh.min[0])).max(1.0);
            let dowel_offset = (span_x * 0.22).max(params.dowel_diameter_mm * 1.5);
            let dowel_r = (params.dowel_diameter_mm - params.kerf_mm).max(1.0) * 0.5;

            for (idx, z) in zs.iter().copied().enumerate() {
                let segs = slice_mesh_plane(mesh, 2, z);
                let contours = stitch_segments(&segs);
                if contours.is_empty() {
                    continue;
                }
                let (umin, umax, vmin, vmax) = contours_bbox(&contours);
                let mut holes = Vec::new();
                for dx in [-dowel_offset, dowel_offset] {
                    let hx = cx + dx;
                    if hx > umin + dowel_r * 2.0
                        && hx < umax - dowel_r * 2.0
                        && cy > vmin + dowel_r * 2.0
                        && cy < vmax - dowel_r * 2.0
                    {
                        holes.push([hx, cy, dowel_r]);
                    }
                }
                parts.push(normalize_slice_part(
                    format!("Z{}", idx + 1),
                    "Z",
                    z,
                    contours,
                    Vec::new(),
                    holes,
                ));
            }
            if parts.is_empty() {
                return Err(MakerError::Parse(
                    "mesh produced no valid Z contour slices".to_string(),
                ));
            }
        }
    }

    let placements = shelf_pack_parts(
        &parts,
        params.sheet_w_mm,
        params.sheet_h_mm,
        params.margin_mm.max(2.0),
        &mut warnings,
    );
    let sheet_count = placements
        .iter()
        .map(|p| p.sheet_index + 1)
        .max()
        .unwrap_or(1);
    let total_slots: usize = parts.iter().map(|p| p.slot_count).sum();

    let (sheets_svg, sheets_dxf) = render_waffle_sheets(
        &parts,
        &placements,
        sheet_count,
        params.sheet_w_mm,
        params.sheet_h_mm,
        params.fret_tabs,
    );

    let assembly_md =
        build_waffle_assembly_md(&mesh.name, params, slot_w, &parts, sheet_count, &warnings);

    Ok(WaffleReport {
        mesh_name: mesh.name.clone(),
        mode: params.mode,
        material_thickness_mm: params.material_thickness_mm,
        kerf_mm: params.kerf_mm,
        slot_width_mm: slot_w,
        part_count: parts.len(),
        total_slots,
        sheet_count,
        sheet_w_mm: params.sheet_w_mm,
        sheet_h_mm: params.sheet_h_mm,
        fret_tabs: params.fret_tabs,
        parts,
        placements,
        warnings,
        assembly_md,
        sheets_svg,
        sheets_dxf,
    })
}

/// Write SVG sheets, DXF sheets, and `ASSEMBLY.md` into `out_dir`.
pub fn write_waffle_outputs(
    report: &WaffleReport,
    out_dir: &Path,
) -> Result<Vec<String>, MakerError> {
    std::fs::create_dir_all(out_dir)
        .map_err(|e| MakerError::Parse(format!("create output dir: {e}")))?;
    let mut written = Vec::new();
    for (idx, svg) in report.sheets_svg.iter().enumerate() {
        let p = out_dir.join(format!("sheet_{:02}.svg", idx + 1));
        std::fs::write(&p, svg).map_err(|e| MakerError::Parse(format!("write svg: {e}")))?;
        written.push(p.display().to_string());
    }
    for (idx, dxf) in report.sheets_dxf.iter().enumerate() {
        let p = out_dir.join(format!("sheet_{:02}.dxf", idx + 1));
        std::fs::write(&p, dxf).map_err(|e| MakerError::Parse(format!("write dxf: {e}")))?;
        written.push(p.display().to_string());
    }
    let md_path = out_dir.join("ASSEMBLY.md");
    std::fs::write(&md_path, &report.assembly_md)
        .map_err(|e| MakerError::Parse(format!("write assembly guide: {e}")))?;
    written.push(md_path.display().to_string());
    Ok(written)
}

fn even_planes(min_v: f64, max_v: f64, count: usize) -> Vec<f64> {
    let span = (max_v - min_v).max(1e-3);
    (0..count)
        .map(|i| min_v + span * ((i as f64) + 1.0) / ((count as f64) + 1.0))
        .collect()
}

/// Intersect all mesh triangles with an axis-aligned plane (`axis`: 0=X, 1=Y, 2=Z).
/// Returns 2D segments in the remaining two coordinates:
/// - axis 0 (X) -> (y, z)
/// - axis 1 (Y) -> (x, z)
/// - axis 2 (Z) -> (x, y)
fn slice_mesh_plane(mesh: &StlMesh, axis: usize, plane: f64) -> Vec<([f64; 2], [f64; 2])> {
    let (u_ax, v_ax) = match axis {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    };
    let mut segs = Vec::new();
    for tri in &mesh.triangles {
        let mut pts = [[0.0_f64; 2]; 3];
        let mut hit = 0usize;
        for edge in [(0, 1), (1, 2), (2, 0)] {
            let a = tri.verts[edge.0];
            let b = tri.verts[edge.1];
            let da = f64::from(a[axis]) - plane;
            let db = f64::from(b[axis]) - plane;
            if (da < 0.0 && db > 0.0) || (da > 0.0 && db < 0.0) {
                let t = da / (da - db);
                let u = f64::from(a[u_ax]) + t * (f64::from(b[u_ax]) - f64::from(a[u_ax]));
                let v = f64::from(a[v_ax]) + t * (f64::from(b[v_ax]) - f64::from(a[v_ax]));
                if hit < 3 {
                    pts[hit] = [u, v];
                    hit += 1;
                }
            } else if da.abs() < 1e-6 && hit < 3 {
                let p = [f64::from(a[u_ax]), f64::from(a[v_ax])];
                let dup = pts[..hit]
                    .iter()
                    .any(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < 1e-4);
                if !dup {
                    pts[hit] = p;
                    hit += 1;
                }
            }
        }
        if hit >= 2 {
            let len = (pts[0][0] - pts[1][0]).hypot(pts[0][1] - pts[1][1]);
            if len > 1e-4 {
                segs.push((pts[0], pts[1]));
            }
        }
    }
    segs
}

/// Stitch unordered 2D intersection segments into polylines/contours.
fn stitch_segments(segs: &[([f64; 2], [f64; 2])]) -> Vec<Vec<[f64; 2]>> {
    let mut used = vec![false; segs.len()];
    let mut chains = Vec::new();
    let eps = 0.05;

    for i in 0..segs.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        let mut chain = vec![segs[i].0, segs[i].1];
        while let Some(&tail) = chain.last() {
            let mut found = None;
            for (j, &(a, b)) in segs.iter().enumerate() {
                if used[j] {
                    continue;
                }
                if (a[0] - tail[0]).hypot(a[1] - tail[1]) <= eps {
                    found = Some((j, b));
                    break;
                }
                if (b[0] - tail[0]).hypot(b[1] - tail[1]) <= eps {
                    found = Some((j, a));
                    break;
                }
            }
            if let Some((j, next_pt)) = found {
                used[j] = true;
                chain.push(next_pt);
            } else {
                break;
            }
        }
        if chain.len() >= 3 {
            chains.push(chain);
        }
    }
    chains
}

fn contours_bbox(contours: &[Vec<[f64; 2]>]) -> (f64, f64, f64, f64) {
    let mut umin = f64::INFINITY;
    let mut umax = f64::NEG_INFINITY;
    let mut vmin = f64::INFINITY;
    let mut vmax = f64::NEG_INFINITY;
    for c in contours {
        for p in c {
            umin = umin.min(p[0]);
            umax = umax.max(p[0]);
            vmin = vmin.min(p[1]);
            vmax = vmax.max(p[1]);
        }
    }
    if !umin.is_finite() {
        (0.0, 0.0, 0.0, 0.0)
    } else {
        (umin, umax, vmin, vmax)
    }
}

fn normalize_slice_part(
    id: String,
    axis: &str,
    plane_mm: f64,
    mut contours: Vec<Vec<[f64; 2]>>,
    mut slots: Vec<WaffleSlot>,
    mut holes: Vec<[f64; 3]>,
) -> SlicePart {
    let (umin, umax, vmin, vmax) = contours_bbox(&contours);
    for c in &mut contours {
        for p in c {
            p[0] -= umin;
            p[1] -= vmin;
        }
    }
    for s in &mut slots {
        s.u_mm -= umin;
        s.v_from_mm -= vmin;
        s.v_to_mm -= vmin;
    }
    for h in &mut holes {
        h[0] -= umin;
        h[1] -= vmin;
    }
    SlicePart {
        id,
        axis: axis.to_string(),
        plane_mm,
        width_mm: (umax - umin).max(1.0),
        height_mm: (vmax - vmin).max(1.0),
        contour_count: contours.len(),
        slot_count: slots.len(),
        contours,
        slots,
        holes,
    }
}

fn shelf_pack_parts(
    parts: &[SlicePart],
    sheet_w: f64,
    sheet_h: f64,
    margin: f64,
    warnings: &mut Vec<String>,
) -> Vec<PlacedPart> {
    let mut placements = Vec::with_capacity(parts.len());
    let mut sheet_idx = 0usize;
    let mut cur_x = margin;
    let mut cur_y = margin;
    let mut row_h = 0.0_f64;

    for part in parts {
        if part.width_mm + 2.0 * margin > sheet_w || part.height_mm + 2.0 * margin > sheet_h {
            warnings.push(format!(
                "part {} ({:.1}x{:.1} mm) exceeds sheet {:.0}x{:.0} mm",
                part.id, part.width_mm, part.height_mm, sheet_w, sheet_h
            ));
        }
        if cur_x + part.width_mm + margin > sheet_w && cur_x > margin {
            cur_x = margin;
            cur_y += row_h + margin;
            row_h = 0.0;
        }
        if cur_y + part.height_mm + margin > sheet_h && cur_y > margin {
            sheet_idx += 1;
            cur_x = margin;
            cur_y = margin;
            row_h = 0.0;
        }
        placements.push(PlacedPart {
            id: part.id.clone(),
            sheet_index: sheet_idx,
            x_mm: cur_x,
            y_mm: cur_y,
            width_mm: part.width_mm,
            height_mm: part.height_mm,
        });
        cur_x += part.width_mm + margin;
        row_h = row_h.max(part.height_mm);
    }
    placements
}

fn render_waffle_sheets(
    parts: &[SlicePart],
    placements: &[PlacedPart],
    sheet_count: usize,
    sheet_w: f64,
    sheet_h: f64,
    fret_tabs: bool,
) -> (Vec<String>, Vec<String>) {
    let mut svgs = Vec::with_capacity(sheet_count);
    let mut dxfs = Vec::with_capacity(sheet_count);

    for sheet_idx in 0..sheet_count {
        let mut svg = String::new();
        let _ = writeln!(
            svg,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{sheet_w:.1}mm" height="{sheet_h:.1}mm" viewBox="0 0 {sheet_w:.1} {sheet_h:.1}">"#
        );
        let _ = writeln!(
            svg,
            r##"  <rect x="0" y="0" width="{sheet_w:.1}" height="{sheet_h:.1}" fill="none" stroke="#888888" stroke-width="0.2"/>"##
        );

        let mut dxf = String::from("0\nSECTION\n2\nENTITIES\n");

        for place in placements.iter().filter(|p| p.sheet_index == sheet_idx) {
            let Some(part) = parts.iter().find(|p| p.id == place.id) else {
                continue;
            };
            let ox = place.x_mm;
            let oy = place.y_mm;
            let _ = writeln!(svg, r#"  <g id="{}">"#, part.id);

            // Outer contours (red hairline cut)
            for contour in &part.contours {
                let mut pts_str = String::new();
                for (k, pt) in contour.iter().enumerate() {
                    let x = ox + pt[0];
                    let y = oy + (part.height_mm - pt[1]);
                    if k > 0 {
                        pts_str.push(' ');
                    }
                    let _ = write!(pts_str, "{x:.2},{y:.2}");
                    if k + 1 < contour.len() {
                        let nx = ox + contour[k + 1][0];
                        let ny = oy + (part.height_mm - contour[k + 1][1]);
                        dxf_line(&mut dxf, "CUT", x, y, nx, ny);
                    }
                }
                let dash = if fret_tabs {
                    r#" stroke-dasharray="18 1.5""#
                } else {
                    ""
                };
                let _ = writeln!(
                    svg,
                    r##"    <polyline points="{pts_str}" fill="none" stroke="#FF0000" stroke-width="0.1"{dash}/>"##
                );
            }

            // Interlocking half-lap slots (red hairline cut)
            for slot in &part.slots {
                let sx = ox + slot.u_mm - slot.width_mm * 0.5;
                let sy = oy + (part.height_mm - slot.v_to_mm);
                let sh = (slot.v_to_mm - slot.v_from_mm).max(0.5);
                let _ = writeln!(
                    svg,
                    r##"    <rect x="{sx:.2}" y="{sy:.2}" width="{:.2}" height="{sh:.2}" fill="none" stroke="#FF0000" stroke-width="0.1"/>"##,
                    slot.width_mm
                );
                dxf_rect(&mut dxf, "CUT", sx, sy, slot.width_mm, sh);
            }

            // Alignment dowel holes (stacked mode)
            for h in &part.holes {
                let hx = ox + h[0];
                let hy = oy + (part.height_mm - h[1]);
                let _ = writeln!(
                    svg,
                    r##"    <circle cx="{hx:.2}" cy="{hy:.2}" r="{:.2}" fill="none" stroke="#FF0000" stroke-width="0.1"/>"##,
                    h[2]
                );
                let _ = write!(
                    dxf,
                    "0\nCIRCLE\n8\nCUT\n10\n{hx:.3}\n20\n{hy:.3}\n40\n{:.3}\n",
                    h[2]
                );
            }

            // Engraved part label (blue)
            let lx = ox + part.width_mm * 0.5;
            let ly = oy + part.height_mm * 0.5;
            let _ = writeln!(
                svg,
                r##"    <text x="{lx:.2}" y="{ly:.2}" font-family="sans-serif" font-size="4" fill="#0000FF" text-anchor="middle">{}</text>"##,
                part.id
            );
            let _ = writeln!(svg, "  </g>");
        }

        svg.push_str("</svg>\n");
        dxf.push_str("0\nENDSEC\n0\nEOF\n");
        svgs.push(svg);
        dxfs.push(dxf);
    }

    (svgs, dxfs)
}

pub(crate) fn dxf_line(out: &mut String, layer: &str, x1: f64, y1: f64, x2: f64, y2: f64) {
    let _ = write!(
        out,
        "0\nLINE\n8\n{layer}\n10\n{x1:.3}\n20\n{y1:.3}\n11\n{x2:.3}\n21\n{y2:.3}\n"
    );
}

pub(crate) fn dxf_rect(out: &mut String, layer: &str, x: f64, y: f64, w: f64, h: f64) {
    dxf_line(out, layer, x, y, x + w, y);
    dxf_line(out, layer, x + w, y, x + w, y + h);
    dxf_line(out, layer, x + w, y + h, x, y + h);
    dxf_line(out, layer, x, y + h, x, y);
}

fn build_waffle_assembly_md(
    mesh_name: &str,
    params: &WaffleParams,
    slot_w: f64,
    parts: &[SlicePart],
    sheet_count: usize,
    warnings: &[String],
) -> String {
    let mut md = String::new();
    let _ = writeln!(md, "# Plywood 3D Kit Assembly Guide - {mesh_name}\n");
    let _ = writeln!(md, "- **Mode:** {:?}", params.mode);
    let _ = writeln!(
        md,
        "- **Material thickness:** {:.2} mm (kerf {:.2} mm -> slot width **{:.2} mm**)",
        params.material_thickness_mm, params.kerf_mm, slot_w
    );
    let _ = writeln!(
        md,
        "- **Sheets:** {} x ({:.0}x{:.0} mm) | **Parts:** {} | **Breakaway fret tabs:** {}",
        sheet_count,
        params.sheet_w_mm,
        params.sheet_h_mm,
        parts.len(),
        params.fret_tabs
    );
    if !warnings.is_empty() {
        md.push_str("\n## Warnings\n\n");
        for w in warnings {
            let _ = writeln!(md, "- {w}");
        }
    }
    md.push_str(
        "\n## Parts\n\n| ID | Axis | Plane (mm) | Size (mm) | Slots |\n|---|---|---:|---|---:|\n",
    );
    for p in parts {
        let _ = writeln!(
            md,
            "| `{}` | {} | {:.1} | {:.1}x{:.1} | {} |",
            p.id, p.axis, p.plane_mm, p.width_mm, p.height_mm, p.slot_count
        );
    }
    md.push_str("\n## Assembly Steps\n\n");
    match params.mode {
        WaffleMode::Waffle => {
            md.push_str(
                "1. Cut a kerf test coupon on the same sheet first and verify the slot width.\n",
            );
            md.push_str("2. Punch out all `X*` ribs and lay them in order (`X1` to `Xn`) with their lower half-lap slots facing down.\n");
            md.push_str("3. Slide `Y1` through `Ym` (upper half-lap slots) down onto the `X*` ribs from above.\n");
            md.push_str("4. Lock any loose joints with a drop of PVA wood glue.\n");
        }
        WaffleMode::Stacked => {
            md.push_str("1. Punch out `Z1` through `Zn` in order.\n");
            md.push_str("2. Thread two alignment dowels through the holes in `Z1`.\n");
            md.push_str("3. Stack each consecutive slice onto the dowels with a thin coat of PVA wood glue and clamp flat.\n");
        }
    }
    md
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stl::sample_calibration_part_stl;

    #[test]
    fn waffle_slices_calibration_mesh_with_kerf_compensated_slots() {
        let mesh = sample_calibration_part_stl();
        let params = WaffleParams {
            mode: WaffleMode::Waffle,
            material_thickness_mm: 3.0,
            kerf_mm: 0.16,
            x_slices: 3,
            y_slices: 3,
            ..WaffleParams::default()
        };
        let rep = generate_waffle_kit(&mesh, &params);
        assert!(rep.is_ok(), "waffle failed: {rep:?}");
        if let Ok(r) = rep {
            assert_eq!(r.part_count, 6);
            assert!(r.total_slots > 0, "expected interlocking half-lap slots");
            assert!((r.slot_width_mm - 2.84).abs() < 1e-6);
            assert!(!r.sheets_svg.is_empty());
            assert!(r.sheets_svg[0].contains("X1") && r.sheets_svg[0].contains("Y1"));
            assert!(r.sheets_dxf[0].contains("LINE"));
            assert!(r.assembly_md.contains("Assembly Steps"));
        }
    }

    #[test]
    fn stacked_mode_slices_mesh_and_emits_dowel_holes() {
        let mesh = sample_calibration_part_stl();
        let params = WaffleParams {
            mode: WaffleMode::Stacked,
            z_slices: 5,
            dowel_diameter_mm: 4.0,
            ..WaffleParams::default()
        };
        let rep = generate_waffle_kit(&mesh, &params);
        assert!(rep.is_ok(), "stacked failed: {rep:?}");
        if let Ok(r) = rep {
            assert_eq!(r.part_count, 5);
            assert!(r.sheets_svg[0].contains("<circle"));
            assert!(r.sheets_dxf[0].contains("CIRCLE"));
        }
    }
}
