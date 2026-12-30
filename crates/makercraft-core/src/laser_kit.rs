//! Declarative parametric laser-cut plywood kit generator (Path B — KITS.md Phases 1-3).
//!
//! Accepts a declarative `KitSpec` (authored by a human or AI agent in JSON/TOML) or a
//! built-in preset (`gear_clock`, `hinge_box`), and deterministically compiles exact,
//! kerf-compensated plywood fretboards with:
//! - Parametric **tab-and-slot** plate edges
//! - **Living hinge** kerf-bending lattice slit zones
//! - True **involute spur gears** with center-distance meshing math
//! - Engraved part IDs, optional breakaway fret-board tabs, SVG + R12 DXF + assembly guide.

use crate::laser_waffle::{dxf_line, dxf_rect};
use crate::MakerError;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;
use std::fmt::Write as _;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeSide {
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabEdge {
    pub side: EdgeSide,
    pub count: usize,
    /// `true` = protruding fingers (male); `false` = mating notches (female).
    pub male: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KitHole {
    pub x_mm: f64,
    pub y_mm: f64,
    pub diameter_mm: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LivingHingeZone {
    pub x_mm: f64,
    pub y_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    /// Spacing between parallel slit columns (mm). Typical: 1.5 - 2.5 mm for 3 mm plywood.
    pub pitch_mm: f64,
    /// Uncut bridge length between collinear slits (mm). Typical: 3.0 - 5.0 mm.
    pub bridge_mm: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum KitPart {
    Plate {
        id: String,
        width_mm: f64,
        height_mm: f64,
        #[serde(default = "one_u32")]
        qty: u32,
        #[serde(default)]
        tabs: Vec<TabEdge>,
        #[serde(default)]
        holes: Vec<KitHole>,
        #[serde(default)]
        living_hinge: Option<LivingHingeZone>,
    },
    Gear {
        id: String,
        teeth: u32,
        module_mm: f64,
        #[serde(default = "default_pressure_angle")]
        pressure_angle_deg: f64,
        #[serde(default = "default_bore")]
        bore_mm: f64,
        #[serde(default = "one_u32")]
        qty: u32,
    },
}

fn one_u32() -> u32 {
    1
}
fn default_pressure_angle() -> f64 {
    20.0
}
fn default_bore() -> f64 {
    5.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KitSpec {
    pub name: String,
    #[serde(default = "default_thickness")]
    pub material_thickness_mm: f64,
    #[serde(default = "default_kerf")]
    pub kerf_mm: f64,
    #[serde(default = "default_sheet_w")]
    pub sheet_w_mm: f64,
    #[serde(default = "default_sheet_h")]
    pub sheet_h_mm: f64,
    #[serde(default = "default_true")]
    pub fret_tabs: bool,
    pub parts: Vec<KitPart>,
}

fn default_thickness() -> f64 {
    3.0
}
fn default_kerf() -> f64 {
    0.15
}
fn default_sheet_w() -> f64 {
    600.0
}
fn default_sheet_h() -> f64 {
    400.0
}
fn default_true() -> bool {
    true
}

impl KitSpec {
    /// Built-in benchmark kits (`gear_clock`, `hinge_box`).
    pub fn preset(name: &str) -> Result<Self, MakerError> {
        match name.trim().to_ascii_lowercase().as_str() {
            "gear_clock" | "clock" => {
                let m = 2.5;
                let d12 = gear_center_distance(m, 24, 12);
                let d23 = gear_center_distance(m, 12, 36);
                Ok(Self {
                    name: "Plywood Gear Clock Benchmark".to_string(),
                    material_thickness_mm: 3.0,
                    kerf_mm: 0.15,
                    sheet_w_mm: 600.0,
                    sheet_h_mm: 400.0,
                    fret_tabs: true,
                    parts: vec![
                        KitPart::Plate {
                            id: "FRAME_FRONT".to_string(),
                            width_mm: 190.0,
                            height_mm: 150.0,
                            qty: 2,
                            tabs: vec![TabEdge {
                                side: EdgeSide::Bottom,
                                count: 3,
                                male: true,
                            }],
                            holes: vec![
                                KitHole {
                                    x_mm: 45.0,
                                    y_mm: 75.0,
                                    diameter_mm: 5.0,
                                },
                                KitHole {
                                    x_mm: 45.0 + d12,
                                    y_mm: 75.0,
                                    diameter_mm: 5.0,
                                },
                                KitHole {
                                    x_mm: 45.0 + d12 + d23,
                                    y_mm: 75.0,
                                    diameter_mm: 5.0,
                                },
                            ],
                            living_hinge: None,
                        },
                        KitPart::Plate {
                            id: "BASE_PLATE".to_string(),
                            width_mm: 190.0,
                            height_mm: 60.0,
                            qty: 1,
                            tabs: vec![
                                TabEdge {
                                    side: EdgeSide::Top,
                                    count: 3,
                                    male: false,
                                },
                                TabEdge {
                                    side: EdgeSide::Bottom,
                                    count: 3,
                                    male: false,
                                },
                            ],
                            holes: Vec::new(),
                            living_hinge: None,
                        },
                        KitPart::Gear {
                            id: "G1_24T".to_string(),
                            teeth: 24,
                            module_mm: m,
                            pressure_angle_deg: 20.0,
                            bore_mm: 5.0,
                            qty: 1,
                        },
                        KitPart::Gear {
                            id: "G2_12T".to_string(),
                            teeth: 12,
                            module_mm: m,
                            pressure_angle_deg: 20.0,
                            bore_mm: 5.0,
                            qty: 1,
                        },
                        KitPart::Gear {
                            id: "G3_36T".to_string(),
                            teeth: 36,
                            module_mm: m,
                            pressure_angle_deg: 20.0,
                            bore_mm: 5.0,
                            qty: 1,
                        },
                    ],
                })
            }
            "hinge_box" | "living_hinge" => Ok(Self {
                name: "Living-Hinge Curved Lid Box".to_string(),
                material_thickness_mm: 3.0,
                kerf_mm: 0.15,
                sheet_w_mm: 600.0,
                sheet_h_mm: 400.0,
                fret_tabs: true,
                parts: vec![
                    KitPart::Plate {
                        id: "WRAP_SHELL".to_string(),
                        width_mm: 240.0,
                        height_mm: 110.0,
                        qty: 1,
                        tabs: vec![
                            TabEdge {
                                side: EdgeSide::Top,
                                count: 4,
                                male: true,
                            },
                            TabEdge {
                                side: EdgeSide::Bottom,
                                count: 4,
                                male: true,
                            },
                        ],
                        holes: Vec::new(),
                        living_hinge: Some(LivingHingeZone {
                            x_mm: 75.0,
                            y_mm: 6.0,
                            width_mm: 90.0,
                            height_mm: 98.0,
                            pitch_mm: 2.0,
                            bridge_mm: 4.0,
                        }),
                    },
                    KitPart::Plate {
                        id: "END_WALL".to_string(),
                        width_mm: 85.0,
                        height_mm: 85.0,
                        qty: 2,
                        tabs: vec![
                            TabEdge {
                                side: EdgeSide::Left,
                                count: 3,
                                male: false,
                            },
                            TabEdge {
                                side: EdgeSide::Right,
                                count: 3,
                                male: false,
                            },
                        ],
                        holes: Vec::new(),
                        living_hinge: None,
                    },
                ],
            }),
            other => Err(MakerError::Parse(format!(
                "unknown kit preset '{other}': use gear_clock or hinge_box"
            ))),
        }
    }
}

/// Exact center distance between two meshing spur gears of module `m` and tooth counts `z1`, `z2`.
#[must_use]
pub fn gear_center_distance(module_mm: f64, z1: u32, z2: u32) -> f64 {
    module_mm * f64::from(z1 + z2) * 0.5
}

#[derive(Debug, Clone, Serialize)]
pub struct KitPartSummary {
    pub id: String,
    pub kind: String,
    pub qty: u32,
    pub width_mm: f64,
    pub height_mm: f64,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct KitReport {
    pub name: String,
    pub material_thickness_mm: f64,
    pub kerf_mm: f64,
    pub total_pieces: usize,
    pub sheet_count: usize,
    pub sheet_w_mm: f64,
    pub sheet_h_mm: f64,
    pub fret_tabs: bool,
    pub parts: Vec<KitPartSummary>,
    pub warnings: Vec<String>,
    pub assembly_md: String,
    #[serde(skip_serializing)]
    pub sheets_svg: Vec<String>,
    #[serde(skip_serializing)]
    pub sheets_dxf: Vec<String>,
}

struct CompiledPiece {
    label: String,
    width_mm: f64,
    height_mm: f64,
    outline: Vec<[f64; 2]>,
    holes: Vec<[f64; 3]>,
    slits: Vec<([f64; 2], [f64; 2])>,
}

/// Compile a declarative `KitSpec` into nested plywood fretboards (SVG + DXF + assembly guide).
pub fn generate_kit(spec: &KitSpec) -> Result<KitReport, MakerError> {
    if spec.parts.is_empty() {
        return Err(MakerError::Parse("kit spec has no parts".to_string()));
    }
    if spec.material_thickness_mm <= 0.2 || spec.material_thickness_mm > 30.0 {
        return Err(MakerError::Parse(
            "material_thickness_mm must be between 0.2 and 30.0".to_string(),
        ));
    }
    if spec.kerf_mm < 0.0 || spec.kerf_mm >= spec.material_thickness_mm {
        return Err(MakerError::Parse(
            "kerf_mm must be >= 0 and smaller than material_thickness_mm".to_string(),
        ));
    }

    let mut warnings = Vec::new();
    let mut summaries = Vec::new();
    let mut pieces = Vec::new();

    for part in &spec.parts {
        match part {
            KitPart::Plate {
                id,
                width_mm,
                height_mm,
                qty,
                tabs,
                holes,
                living_hinge,
            } => {
                if *width_mm < 10.0 || *height_mm < 10.0 {
                    return Err(MakerError::Parse(format!(
                        "plate '{id}' must be at least 10x10 mm"
                    )));
                }
                let outline = build_tabbed_plate_outline(
                    *width_mm,
                    *height_mm,
                    spec.material_thickness_mm,
                    spec.kerf_mm,
                    tabs,
                );
                let mut slits = Vec::new();
                if let Some(hz) = living_hinge {
                    if hz.pitch_mm < 1.0 {
                        warnings.push(format!(
                            "plate '{id}': living hinge pitch {:.2} mm is very tight (< 1.0 mm) and may char",
                            hz.pitch_mm
                        ));
                    }
                    slits = build_living_hinge_slits(hz);
                }
                let hole_circles: Vec<[f64; 3]> = holes
                    .iter()
                    .map(|h| {
                        [
                            h.x_mm,
                            h.y_mm,
                            (h.diameter_mm - spec.kerf_mm).max(0.5) * 0.5,
                        ]
                    })
                    .collect();

                summaries.push(KitPartSummary {
                    id: id.clone(),
                    kind: "plate".to_string(),
                    qty: (*qty).max(1),
                    width_mm: *width_mm,
                    height_mm: *height_mm,
                    detail: format!(
                        "{} tab edge(s), {} hole(s), {} hinge slit(s)",
                        tabs.len(),
                        holes.len(),
                        slits.len()
                    ),
                });
                for q in 0..(*qty).max(1) {
                    let lbl = if *qty > 1 {
                        format!("{id}_{}", q + 1)
                    } else {
                        id.clone()
                    };
                    pieces.push(CompiledPiece {
                        label: lbl,
                        width_mm: *width_mm + spec.material_thickness_mm * 2.0,
                        height_mm: *height_mm + spec.material_thickness_mm * 2.0,
                        outline: shift_points(
                            &outline,
                            spec.material_thickness_mm,
                            spec.material_thickness_mm,
                        ),
                        holes: hole_circles
                            .iter()
                            .map(|h| {
                                [
                                    h[0] + spec.material_thickness_mm,
                                    h[1] + spec.material_thickness_mm,
                                    h[2],
                                ]
                            })
                            .collect(),
                        slits: slits
                            .iter()
                            .map(|&(a, b)| {
                                (
                                    [
                                        a[0] + spec.material_thickness_mm,
                                        a[1] + spec.material_thickness_mm,
                                    ],
                                    [
                                        b[0] + spec.material_thickness_mm,
                                        b[1] + spec.material_thickness_mm,
                                    ],
                                )
                            })
                            .collect(),
                    });
                }
            }
            KitPart::Gear {
                id,
                teeth,
                module_mm,
                pressure_angle_deg,
                bore_mm,
                qty,
            } => {
                if *teeth < 6 || *teeth > 200 {
                    return Err(MakerError::Parse(format!(
                        "gear '{id}': teeth must be between 6 and 200"
                    )));
                }
                if *module_mm < 0.5 || *module_mm > 20.0 {
                    return Err(MakerError::Parse(format!(
                        "gear '{id}': module_mm must be between 0.5 and 20.0"
                    )));
                }
                let (outline, outer_d) = build_involute_gear_outline(
                    *teeth,
                    *module_mm,
                    *pressure_angle_deg,
                    spec.kerf_mm,
                );
                let pitch_d = *module_mm * f64::from(*teeth);
                let bore_r = (*bore_mm - spec.kerf_mm).max(0.5) * 0.5;
                let center = outer_d * 0.5;

                summaries.push(KitPartSummary {
                    id: id.clone(),
                    kind: "gear".to_string(),
                    qty: (*qty).max(1),
                    width_mm: outer_d,
                    height_mm: outer_d,
                    detail: format!(
                        "{teeth}T, module {module_mm:.2} mm, pitch dia {pitch_d:.1} mm, outer dia {outer_d:.1} mm, bore {bore_mm:.1} mm"
                    ),
                });
                for q in 0..(*qty).max(1) {
                    let lbl = if *qty > 1 {
                        format!("{id}_{}", q + 1)
                    } else {
                        id.clone()
                    };
                    pieces.push(CompiledPiece {
                        label: lbl,
                        width_mm: outer_d,
                        height_mm: outer_d,
                        outline: outline.clone(),
                        holes: vec![[center, center, bore_r]],
                        slits: Vec::new(),
                    });
                }
            }
        }
    }

    let (sheets_svg, sheets_dxf, sheet_count) = pack_and_render_kit(
        &pieces,
        spec.sheet_w_mm,
        spec.sheet_h_mm,
        6.0,
        spec.fret_tabs,
        &mut warnings,
    );

    let assembly_md = build_kit_assembly_md(spec, &summaries, sheet_count, &warnings);

    Ok(KitReport {
        name: spec.name.clone(),
        material_thickness_mm: spec.material_thickness_mm,
        kerf_mm: spec.kerf_mm,
        total_pieces: pieces.len(),
        sheet_count,
        sheet_w_mm: spec.sheet_w_mm,
        sheet_h_mm: spec.sheet_h_mm,
        fret_tabs: spec.fret_tabs,
        parts: summaries,
        warnings,
        assembly_md,
        sheets_svg,
        sheets_dxf,
    })
}

/// Write kit SVG sheets, DXF sheets, and `ASSEMBLY.md` into `out_dir`.
pub fn write_kit_outputs(report: &KitReport, out_dir: &Path) -> Result<Vec<String>, MakerError> {
    std::fs::create_dir_all(out_dir)
        .map_err(|e| MakerError::Parse(format!("create output dir: {e}")))?;
    let mut written = Vec::new();
    for (idx, svg) in report.sheets_svg.iter().enumerate() {
        let p = out_dir.join(format!("kit_sheet_{:02}.svg", idx + 1));
        std::fs::write(&p, svg).map_err(|e| MakerError::Parse(format!("write svg: {e}")))?;
        written.push(p.display().to_string());
    }
    for (idx, dxf) in report.sheets_dxf.iter().enumerate() {
        let p = out_dir.join(format!("kit_sheet_{:02}.dxf", idx + 1));
        std::fs::write(&p, dxf).map_err(|e| MakerError::Parse(format!("write dxf: {e}")))?;
        written.push(p.display().to_string());
    }
    let md_path = out_dir.join("ASSEMBLY.md");
    std::fs::write(&md_path, &report.assembly_md)
        .map_err(|e| MakerError::Parse(format!("write assembly guide: {e}")))?;
    written.push(md_path.display().to_string());
    Ok(written)
}

fn shift_points(pts: &[[f64; 2]], dx: f64, dy: f64) -> Vec<[f64; 2]> {
    pts.iter().map(|p| [p[0] + dx, p[1] + dy]).collect()
}

fn build_tabbed_plate_outline(
    w: f64,
    h: f64,
    thickness: f64,
    kerf: f64,
    tabs: &[TabEdge],
) -> Vec<[f64; 2]> {
    let mut pts = Vec::new();
    let find_edge = |side: EdgeSide| tabs.iter().find(|t| t.side == side);

    // Top edge: (0,0) -> (w,0), outward normal (0, -1)
    pts.push([0.0, 0.0]);
    append_edge(
        &mut pts,
        [0.0, 0.0],
        [w, 0.0],
        [0.0, -1.0],
        thickness,
        kerf,
        find_edge(EdgeSide::Top),
    );
    // Right edge: (w,0) -> (w,h), outward normal (1, 0)
    append_edge(
        &mut pts,
        [w, 0.0],
        [w, h],
        [1.0, 0.0],
        thickness,
        kerf,
        find_edge(EdgeSide::Right),
    );
    // Bottom edge: (w,h) -> (0,h), outward normal (0, 1)
    append_edge(
        &mut pts,
        [w, h],
        [0.0, h],
        [0.0, 1.0],
        thickness,
        kerf,
        find_edge(EdgeSide::Bottom),
    );
    // Left edge: (0,h) -> (0,0), outward normal (-1, 0)
    append_edge(
        &mut pts,
        [0.0, h],
        [0.0, 0.0],
        [-1.0, 0.0],
        thickness,
        kerf,
        find_edge(EdgeSide::Left),
    );
    pts
}

fn append_edge(
    pts: &mut Vec<[f64; 2]>,
    a: [f64; 2],
    b: [f64; 2],
    out_n: [f64; 2],
    thickness: f64,
    kerf: f64,
    edge: Option<&TabEdge>,
) {
    let Some(t) = edge.filter(|e| e.count > 0) else {
        pts.push(b);
        return;
    };
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let len = dx.hypot(dy).max(1e-6);
    let ux = dx / len;
    let uy = dy / len;
    let segs = (t.count * 2 + 1) as f64;
    let step = len / segs;
    let dir = if t.male { 1.0 } else { -1.0 };
    // Male tabs grow slightly by kerf/2; female slots shrink slightly by kerf/2 for snug fit.
    let half_kerf = kerf * 0.5 * dir;

    for i in 0..t.count {
        let s0 = (step * ((i * 2 + 1) as f64) - half_kerf).clamp(0.0, len);
        let s1 = (step * ((i * 2 + 2) as f64) + half_kerf).clamp(0.0, len);
        let p0 = [a[0] + ux * s0, a[1] + uy * s0];
        let p1 = [
            p0[0] + out_n[0] * thickness * dir,
            p0[1] + out_n[1] * thickness * dir,
        ];
        let p2 = [
            a[0] + ux * s1 + out_n[0] * thickness * dir,
            a[1] + uy * s1 + out_n[1] * thickness * dir,
        ];
        let p3 = [a[0] + ux * s1, a[1] + uy * s1];
        pts.extend_from_slice(&[p0, p1, p2, p3]);
    }
    pts.push(b);
}

fn build_living_hinge_slits(hz: &LivingHingeZone) -> Vec<([f64; 2], [f64; 2])> {
    let mut slits = Vec::new();
    let pitch = hz.pitch_mm.max(0.8);
    let bridge = hz.bridge_mm.max(2.0);
    let cols = ((hz.width_mm / pitch).floor() as usize).max(2);
    let half_h = (hz.height_mm - bridge) * 0.5;

    for c in 0..=cols {
        let x = hz.x_mm + (c as f64) * pitch;
        if x > hz.x_mm + hz.width_mm + 1e-3 {
            break;
        }
        if c % 2 == 0 {
            // Single centered long slit leaving top and bottom bridges
            slits.push(([x, hz.y_mm + bridge], [x, hz.y_mm + hz.height_mm - bridge]));
        } else {
            // Two staggered outer slits leaving a middle bridge
            slits.push(([x, hz.y_mm], [x, hz.y_mm + half_h]));
            slits.push((
                [x, hz.y_mm + hz.height_mm - half_h],
                [x, hz.y_mm + hz.height_mm],
            ));
        }
    }
    slits
}

/// True involute spur gear outline centered at `(outer_d/2, outer_d/2)`.
fn build_involute_gear_outline(
    teeth: u32,
    module_mm: f64,
    pressure_angle_deg: f64,
    kerf_mm: f64,
) -> (Vec<[f64; 2]>, f64) {
    let z = f64::from(teeth);
    let alpha = pressure_angle_deg.clamp(14.5, 25.0).to_radians();
    let r_p = module_mm * z * 0.5;
    let r_b = r_p * alpha.cos();
    let r_a = r_p + module_mm + kerf_mm * 0.5;
    let r_d = (r_p - 1.25 * module_mm).max(module_mm * 0.5);
    let outer_d = r_a * 2.0;
    let cx = r_a;
    let cy = r_a;

    let inv_alpha = alpha.tan() - alpha;
    let half_tooth_angle = PI / (2.0 * z) + inv_alpha + (kerf_mm * 0.5 / r_p);
    let t_max = ((r_a / r_b).powi(2) - 1.0).max(0.0).sqrt();
    let steps = 5usize;

    let mut pts = Vec::with_capacity((teeth as usize) * (steps * 2 + 4) + 1);
    for k in 0..teeth {
        let base_theta = 2.0 * PI * f64::from(k) / z;
        // Root start
        let root_a = base_theta - PI / z;
        pts.push([cx + r_d * root_a.cos(), cy + r_d * root_a.sin()]);

        // Right involute flank (bottom to tip)
        for s in 0..=steps {
            let t = t_max * (s as f64) / (steps as f64);
            let r = (r_b * (1.0 + t * t).sqrt()).max(r_d);
            let phi = t - t.atan();
            let ang = base_theta - half_tooth_angle + phi;
            pts.push([cx + r * ang.cos(), cy + r * ang.sin()]);
        }

        // Left involute flank (tip to bottom)
        for s in (0..=steps).rev() {
            let t = t_max * (s as f64) / (steps as f64);
            let r = (r_b * (1.0 + t * t).sqrt()).max(r_d);
            let phi = t - t.atan();
            let ang = base_theta + half_tooth_angle - phi;
            pts.push([cx + r * ang.cos(), cy + r * ang.sin()]);
        }
    }
    if let Some(&first) = pts.first() {
        pts.push(first);
    }
    (pts, outer_d)
}

fn pack_and_render_kit(
    pieces: &[CompiledPiece],
    sheet_w: f64,
    sheet_h: f64,
    margin: f64,
    fret_tabs: bool,
    warnings: &mut Vec<String>,
) -> (Vec<String>, Vec<String>, usize) {
    let mut placements = Vec::with_capacity(pieces.len());
    let mut sheet_idx = 0usize;
    let mut cur_x = margin;
    let mut cur_y = margin;
    let mut row_h = 0.0_f64;

    for (i, p) in pieces.iter().enumerate() {
        if p.width_mm + 2.0 * margin > sheet_w || p.height_mm + 2.0 * margin > sheet_h {
            warnings.push(format!(
                "part {} ({:.1}x{:.1} mm) exceeds sheet {:.0}x{:.0} mm",
                p.label, p.width_mm, p.height_mm, sheet_w, sheet_h
            ));
        }
        if cur_x + p.width_mm + margin > sheet_w && cur_x > margin {
            cur_x = margin;
            cur_y += row_h + margin;
            row_h = 0.0;
        }
        if cur_y + p.height_mm + margin > sheet_h && cur_y > margin {
            sheet_idx += 1;
            cur_x = margin;
            cur_y = margin;
            row_h = 0.0;
        }
        placements.push((i, sheet_idx, cur_x, cur_y));
        cur_x += p.width_mm + margin;
        row_h = row_h.max(p.height_mm);
    }

    let sheet_count = sheet_idx + 1;
    let mut svgs = Vec::with_capacity(sheet_count);
    let mut dxfs = Vec::with_capacity(sheet_count);

    for s in 0..sheet_count {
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

        for &(idx, _si, ox, oy) in placements.iter().filter(|x| x.1 == s) {
            let piece = &pieces[idx];
            let _ = writeln!(svg, r#"  <g id="{}">"#, piece.label);

            // Inner cuts first (holes + living-hinge slits)
            for h in &piece.holes {
                let hx = ox + h[0];
                let hy = oy + h[1];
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
            for &(a, b) in &piece.slits {
                let (x1, y1, x2, y2) = (ox + a[0], oy + a[1], ox + b[0], oy + b[1]);
                let _ = writeln!(
                    svg,
                    r##"    <line x1="{x1:.2}" y1="{y1:.2}" x2="{x2:.2}" y2="{y2:.2}" stroke="#FF0000" stroke-width="0.1"/>"##
                );
                dxf_line(&mut dxf, "CUT", x1, y1, x2, y2);
            }

            // Outer perimeter (with optional breakaway fret-board tabs)
            let mut pts_str = String::new();
            for (k, pt) in piece.outline.iter().enumerate() {
                let x = ox + pt[0];
                let y = oy + pt[1];
                if k > 0 {
                    pts_str.push(' ');
                }
                let _ = write!(pts_str, "{x:.2},{y:.2}");
                if k + 1 < piece.outline.len() {
                    let nx = ox + piece.outline[k + 1][0];
                    let ny = oy + piece.outline[k + 1][1];
                    dxf_line(&mut dxf, "CUT", x, y, nx, ny);
                }
            }
            let dash = if fret_tabs {
                r#" stroke-dasharray="20 1.5""#
            } else {
                ""
            };
            let _ = writeln!(
                svg,
                r##"    <polyline points="{pts_str}" fill="none" stroke="#FF0000" stroke-width="0.1"{dash}/>"##
            );

            let lx = ox + piece.width_mm * 0.5;
            let ly = oy + piece.height_mm * 0.5;
            let _ = writeln!(
                svg,
                r##"    <text x="{lx:.2}" y="{ly:.2}" font-family="sans-serif" font-size="4" fill="#0000FF" text-anchor="middle">{}</text>"##,
                piece.label
            );
            let _ = writeln!(svg, "  </g>");
        }
        let _ = dxf_rect; // keep import clean when needed
        svg.push_str("</svg>\n");
        dxf.push_str("0\nENDSEC\n0\nEOF\n");
        svgs.push(svg);
        dxfs.push(dxf);
    }

    (svgs, dxfs, sheet_count)
}

fn build_kit_assembly_md(
    spec: &KitSpec,
    parts: &[KitPartSummary],
    sheet_count: usize,
    warnings: &[String],
) -> String {
    let mut md = String::new();
    let _ = writeln!(md, "# Laser Plywood Kit Assembly Guide - {}\n", spec.name);
    let _ = writeln!(
        md,
        "- **Material:** {:.2} mm plywood (kerf {:.2} mm) | **Sheets:** {} x ({:.0}x{:.0} mm) | **Fret tabs:** {}",
        spec.material_thickness_mm, spec.kerf_mm, sheet_count, spec.sheet_w_mm, spec.sheet_h_mm, spec.fret_tabs
    );
    if !warnings.is_empty() {
        md.push_str("\n## Warnings\n\n");
        for w in warnings {
            let _ = writeln!(md, "- {w}");
        }
    }
    md.push_str(
        "\n## Parts\n\n| ID | Kind | Qty | Bounding Box (mm) | Notes |\n|---|---|---:|---|---|\n",
    );
    for p in parts {
        let _ = writeln!(
            md,
            "| `{}` | {} | {} | {:.1}x{:.1} | {} |",
            p.id, p.kind, p.qty, p.width_mm, p.height_mm, p.detail
        );
    }
    md.push_str("\n## Assembly Steps\n\n");
    md.push_str("1. Verify kerf on the same plywood sheet before cutting full plates.\n");
    md.push_str("2. Cut inner holes and living-hinge slits before outer perimeters (already ordered in SVG/DXF).\n");
    md.push_str(
        "3. Punch parts from the fret board and dry-fit tab-and-slot joints before gluing.\n",
    );
    md.push_str(
        "4. For gears, sand char lightly off tooth flanks and test free rotation on shafts.\n",
    );
    md
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gear_clock_preset_generates_meshing_involute_gears_and_plates() {
        let spec = KitSpec::preset("gear_clock");
        assert!(spec.is_ok());
        if let Ok(s) = spec {
            let rep = generate_kit(&s);
            assert!(rep.is_ok(), "gear_clock failed: {rep:?}");
            if let Ok(r) = rep {
                assert_eq!(r.total_pieces, 6);
                assert!(r.sheets_svg[0].contains("G1_24T"));
                assert!(r.sheets_svg[0].contains("G2_12T"));
                assert!(r.sheets_svg[0].contains("G3_36T"));
                assert!(r.sheets_dxf[0].contains("CIRCLE"));
                assert!((gear_center_distance(2.5, 24, 12) - 45.0).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn hinge_box_preset_generates_living_hinge_slits_and_tabs() {
        let spec = KitSpec::preset("hinge_box");
        assert!(spec.is_ok());
        if let Ok(s) = spec {
            let rep = generate_kit(&s);
            assert!(rep.is_ok(), "hinge_box failed: {rep:?}");
            if let Ok(r) = rep {
                assert_eq!(r.total_pieces, 3);
                assert!(r.sheets_svg[0].contains("<line"));
                assert!(r.sheets_svg[0].contains("WRAP_SHELL"));
                assert!(r.warnings.is_empty());
            }
        }
    }
}
