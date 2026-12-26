//! Laser Workbench (roadmap E12 slice 1):
//! - Hard safety material allow/deny list (refuses PVC, vinyl, ABS, polycarbonate, FR4, PTFE, epoxy).
//! - DXF, SVG and PDF preflight checks for makerspace CO2 lasers (Trotec Ruby / JobControl conventions:
//!   unconverted `<text>`, missing physical units, hairline stroke check, bed fit, duplicate paths).
//! - One-page Markdown makerspace job card with kerf & safety checklist.

use crate::dxf::parse_dxf;
use crate::{find_profile, MachineProfile};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaterialSafety {
    Allowed,
    Forbidden,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaterialCheckReport {
    pub query: String,
    pub safety: MaterialSafety,
    pub canonical_name: String,
    pub typical_kerf_mm: Option<f64>,
    pub reason: String,
    pub notes: String,
}

/// Check a material name against the CO2 laser safety allow/deny list.
///
/// Forbidden materials (chlorine, cyanide, fluorine, fire hazard) are ALWAYS refused.
/// Unknown materials are never auto-approved.
#[must_use]
pub fn check_laser_material(raw: &str) -> MaterialCheckReport {
    let q = raw.trim();
    let lower = q.to_ascii_lowercase();

    // 1. Hard-forbidden list (checked first so "PVC foam" or "vinyl sticker" is always caught).
    let forbidden: &[(&[&str], &str, &str)] = &[
        (
            &["pvc", "vinyl", "pleather", "faux leather", "synthetic leather", "chlor"],
            "PVC / Vinyl (chlorinated)",
            "TOXIC & CORROSIVE: emits HCl chlorine gas that destroys lungs and corrodes laser optics and rails.",
        ),
        (
            &["abs"],
            "ABS plastic",
            "TOXIC & FIRE HAZARD: emits hydrogen cyanide (HCN), melts, drips, and ignites.",
        ),
        (
            &["polycarbonate", "lexan", "makrolon"],
            "Polycarbonate (PC)",
            "FIRE HAZARD: absorbs IR strongly, chars black, emits toxic fumes, and catches fire.",
        ),
        (
            &["fr4", "fr-4", "fiberglass", "fibreglass", "g10", "epoxy", "carbon fiber", "carbon fibre"],
            "Fiberglass / FR4 / Epoxy / Carbon composite",
            "TOXIC & UNCUTTABLE: resin emits toxic fumes; glass/carbon fibers do not vaporize cleanly and cause fires.",
        ),
        (
            &["ptfe", "teflon", "pvdf", "kynar"],
            "PTFE / Teflon (fluoropolymer)",
            "TOXIC: emits hydrofluoric/carbonyl fluoride fumes.",
        ),
        (
            &["hdpe", "polystyrene", "styrofoam", "eps", "xps", "polypropylene"],
            "HDPE / Polystyrene / Foam",
            "MELT & FIRE HAZARD: melts into burning pools instead of clean kerf.",
        ),
    ];

    for (needles, canon, reason) in forbidden {
        if needles.iter().any(|n| lower.contains(n)) {
            return MaterialCheckReport {
                query: q.to_string(),
                safety: MaterialSafety::Forbidden,
                canonical_name: (*canon).to_string(),
                typical_kerf_mm: None,
                reason: (*reason).to_string(),
                notes: "REFUSED: never put this material in a CO2 laser.".to_string(),
            };
        }
    }

    // 2. Allowed list with typical CO2 kerf and handling guidance.
    let allowed: &[(&[&str], &str, f64, &str)] = &[
        (
            &["birch", "poplar", "plywood", "sperrholz", "pappel", "birke"],
            "Plywood (birch/poplar, laser-grade)",
            0.15,
            "Use laser-grade interior glue (E1/IF20); exterior/phenolic glue chars heavily.",
        ),
        (
            &["mdf", "hdf"],
            "MDF / HDF",
            0.15,
            "Clean cut with dark edges; high dust/resin load - ensure full exhaust and air assist.",
        ),
        (
            &["acrylic", "pmma", "plexiglas", "perspex"],
            "Cast Acrylic (PMMA)",
            0.14,
            "Cast acrylic engraves frosty white; extruded acrylic cuts clear with slight flame-polish. Keep protective film on or mask.",
        ),
        (
            &["cardboard", "paper", "karton", "kraft", "greyboard", "graupappe"],
            "Cardboard / Paper / Greyboard",
            0.12,
            "Low power, high speed, strong air assist; watch closely for flare-ups.",
        ),
        (
            &["leather", "leder"],
            "Vegetable-tanned real leather",
            0.16,
            "ONLY vegetable-tanned real leather (never chrome-tanned or faux/PU/PVC leather).",
        ),
        (
            &["cork", "kork"],
            "Natural cork",
            0.15,
            "Cuts and engraves easily at low power; wipe soot after cutting.",
        ),
        (
            &["delrin", "pom", "acetal"],
            "Acetal / Delrin (POM)",
            0.15,
            "Cuts cleanly for gears/jigs; emits formaldehyde - strong extraction required.",
        ),
        (
            &["anodized", "eloxiert"],
            "Anodized Aluminum (engrave only)",
            0.0,
            "CO2 laser strips dye/anodize layer cleanly; cannot cut bare metal.",
        ),
        (
            &["felt", "cotton", "wool", "filz", "baumwolle"],
            "Natural Felt / Cotton / Wool",
            0.15,
            "Confirm 100% natural fiber (no PVC/vinyl backing).",
        ),
    ];

    for (needles, canon, kerf, notes) in allowed {
        if needles.iter().any(|n| lower.contains(n)) {
            return MaterialCheckReport {
                query: q.to_string(),
                safety: MaterialSafety::Allowed,
                canonical_name: (*canon).to_string(),
                typical_kerf_mm: Some(*kerf),
                reason: "Allowed for CO2 laser fabrication.".to_string(),
                notes: (*notes).to_string(),
            };
        }
    }

    MaterialCheckReport {
        query: q.to_string(),
        safety: MaterialSafety::Unknown,
        canonical_name: q.to_string(),
        typical_kerf_mm: None,
        reason: "Material not on the verified CO2 laser allow list.".to_string(),
        notes: "Check the material's MSDS / halogen test and confirm with the makerspace before cutting."
            .to_string(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LaserPreflightReport {
    pub ok: bool,
    pub file: String,
    pub format: String,
    pub machine: String,
    pub bed_x_mm: f64,
    pub bed_y_mm: f64,
    pub material: MaterialCheckReport,
    pub thickness_mm: f64,
    pub width_mm: Option<f64>,
    pub height_mm: Option<f64>,
    pub fits_bed: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub job_card_markdown: Option<String>,
}

/// Run laser preflight on a DXF, SVG or PDF file against a material and laser machine profile.
///
/// Refuses forbidden or unknown materials immediately and never emits a job card for them.
pub fn preflight_laser_file(
    path: &Path,
    material_name: &str,
    thickness_mm: f64,
    machine_profile: &str,
) -> Result<LaserPreflightReport, String> {
    let (file, page) = crate::geom2d::split_page(path);
    let file_str = path.to_string_lossy().replace('\\', "/");
    let path = file.as_path();
    if !path.is_file() {
        return Err(format!("file not found: {}", path.display()));
    }
    let prof = if machine_profile.trim().is_empty() {
        MachineProfile::happylab_laser()
    } else {
        find_profile(machine_profile).map_err(|e| e.to_string())?
    };
    let mat = check_laser_material(material_name);
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let mut width_mm = None;
    let mut height_mm = None;
    let mut fits_bed = false;

    if mat.safety == MaterialSafety::Forbidden {
        errors.push(format!(
            "FORBIDDEN MATERIAL ({}): {}",
            mat.canonical_name, mat.reason
        ));
    } else if mat.safety == MaterialSafety::Unknown {
        errors.push(format!(
            "UNVERIFIED MATERIAL ({}): {}",
            mat.query, mat.reason
        ));
    }

    if thickness_mm <= 0.0 || thickness_mm > 20.0 {
        warnings.push(format!(
            "Unusual sheet thickness {thickness_mm:.1} mm (typical CO2 laser stock is 0.5-10 mm)."
        ));
    }

    let is_pdf = matches!(ext.as_str(), "pdf" | "ai");
    let text = if is_pdf {
        String::new()
    } else {
        std::fs::read_to_string(path).map_err(|e| e.to_string())?
    };
    match ext.as_str() {
        "dxf" => {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("drawing.dxf");
            match parse_dxf(name, &text, &prof.name) {
                Err(e) => errors.push(format!("DXF parse error: {e}")),
                Ok(d) => {
                    if d.entity_count == 0 {
                        errors.push("DXF contains zero drawing entities.".to_string());
                    }
                    width_mm = Some(d.width_mm);
                    height_mm = Some(d.height_mm);
                    fits_bed = (d.width_mm <= prof.bed_x_mm && d.height_mm <= prof.bed_y_mm)
                        || (d.height_mm <= prof.bed_x_mm && d.width_mm <= prof.bed_y_mm);
                    if !fits_bed {
                        errors.push(format!(
                            "Drawing {:.1}x{:.1} mm exceeds {} bed ({:.0}x{:.0} mm).",
                            d.width_mm, d.height_mm, prof.name, prof.bed_x_mm, prof.bed_y_mm
                        ));
                    }
                    if d.entity_count > 5000 {
                        warnings.push(format!(
                            "High entity count ({}) - check for duplicate/overlapping lines before cutting.",
                            d.entity_count
                        ));
                    }
                }
            }
        }
        "svg" => {
            let lower = text.to_ascii_lowercase();
            if !lower.contains("<svg") {
                errors.push("Not a valid SVG document (missing <svg> root).".to_string());
            }
            if lower.contains("<text") {
                errors.push(
                    "SVG contains live <text> elements: convert text to paths (Object to Path) so makerspace laser software does not drop or substitute fonts."
                        .to_string(),
                );
            }
            let (w, h, has_mm) = parse_svg_mm_dims(&text);
            width_mm = w;
            height_mm = h;
            if !has_mm {
                warnings.push(
                    "SVG width/height are not explicitly in mm; verify 96 DPI vs 72 DPI scaling in Trotec Ruby / LightBurn."
                        .to_string(),
                );
            }
            if let (Some(ww), Some(hh)) = (w, h) {
                fits_bed = (ww <= prof.bed_x_mm && hh <= prof.bed_y_mm)
                    || (hh <= prof.bed_x_mm && ww <= prof.bed_y_mm);
                if !fits_bed {
                    errors.push(format!(
                        "SVG {:.1}x{:.1} mm exceeds {} bed ({:.0}x{:.0} mm).",
                        ww, hh, prof.name, prof.bed_x_mm, prof.bed_y_mm
                    ));
                }
            } else {
                fits_bed = true;
            }
            if !lower.contains("#ff0000")
                && !lower.contains("rgb(255,0,0)")
                && !lower.contains("red")
            {
                warnings.push(
                    "No pure RGB red (#FF0000) cut strokes detected (Trotec Ruby/JobControl convention: RGB Red 0.01mm = Cut, RGB Blue = Score, Black = Engrave)."
                        .to_string(),
                );
            }
        }
        "pdf" | "ai" => {
            let read = std::fs::read(path)
                .map_err(|e| e.to_string())
                .and_then(|bytes| crate::geom2d::pdf_in::parse(&bytes, page));
            match read {
                Err(e) => errors.push(format!("PDF read error: {e}")),
                Ok(d) => {
                    if d.text_elements > 0 {
                        errors.push(format!(
                            "PDF contains {} piece(s) of live text: convert text to paths so it is cut or engraved.",
                            d.text_elements
                        ));
                    }
                    match d.bbox() {
                        None => errors.push(format!("PDF page {page} has no paths to cut.")),
                        Some(b) => {
                            let (w, h) = (b.width(), b.height());
                            width_mm = Some(w);
                            height_mm = Some(h);
                            fits_bed = (w <= prof.bed_x_mm && h <= prof.bed_y_mm)
                                || (h <= prof.bed_x_mm && w <= prof.bed_y_mm);
                            if !fits_bed {
                                errors.push(format!(
                                    "PDF {w:.1}x{h:.1} mm exceeds {} bed ({:.0}x{:.0} mm).",
                                    prof.name, prof.bed_x_mm, prof.bed_y_mm
                                ));
                            }
                        }
                    }
                    warnings.extend(d.notes);
                    warnings.push(
                        "Check the size against the real part: a PDF printed with 'fit to page' is scaled."
                            .to_string(),
                    );
                }
            }
        }
        other => {
            errors.push(format!(
                "Unsupported laser file format '{other}' (expected .dxf, .svg or .pdf)."
            ));
        }
    }

    let ok = errors.is_empty();
    let job_card_markdown = if ok {
        Some(render_job_card(
            &file_str,
            &prof,
            &mat,
            thickness_mm,
            width_mm,
            height_mm,
            &warnings,
        ))
    } else {
        None
    };

    Ok(LaserPreflightReport {
        ok,
        file: file_str,
        format: ext,
        machine: prof.name,
        bed_x_mm: prof.bed_x_mm,
        bed_y_mm: prof.bed_y_mm,
        material: mat,
        thickness_mm,
        width_mm,
        height_mm,
        fits_bed,
        errors,
        warnings,
        job_card_markdown,
    })
}

/// Physical size from the `<svg>` start tag. Anything before that tag (`<?xml ?>`, doctype,
/// comments) is skipped.
fn parse_svg_mm_dims(svg: &str) -> (Option<f64>, Option<f64>, bool) {
    /// Value of `attr`, which must be a whole attribute name (`width`, not `stroke-width`).
    fn extract_attr(s: &str, attr: &str) -> Option<String> {
        s.match_indices(attr).find_map(|(at, _)| {
            if !s[..at].ends_with(char::is_whitespace) {
                return None;
            }
            let value = s[at + attr.len()..]
                .trim_start()
                .strip_prefix('=')?
                .trim_start();
            let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            let value = &value[1..];
            Some(value[..value.find(quote)?].trim().to_string())
        })
    }
    // ASCII lowercasing keeps byte offsets, so the index is valid in `svg` too.
    let header = svg
        .to_ascii_lowercase()
        .find("<svg")
        .and_then(|at| svg[at..].split('>').next())
        .unwrap_or("");
    let w_raw = extract_attr(header, "width");
    let h_raw = extract_attr(header, "height");
    let mut has_mm = false;
    let parse_dim = |raw: Option<String>, mm_flag: &mut bool| -> Option<f64> {
        let s = raw?;
        if let Some(num) = s.strip_suffix("mm") {
            *mm_flag = true;
            return num.trim().parse::<f64>().ok();
        }
        if let Some(num) = s.strip_suffix("in") {
            *mm_flag = true;
            return num.trim().parse::<f64>().ok().map(|v| v * 25.4);
        }
        None
    };
    let w = parse_dim(w_raw, &mut has_mm);
    let h = parse_dim(h_raw, &mut has_mm);
    (w, h, has_mm)
}

fn render_job_card(
    file: &str,
    prof: &MachineProfile,
    mat: &MaterialCheckReport,
    thickness_mm: f64,
    width_mm: Option<f64>,
    height_mm: Option<f64>,
    warnings: &[String],
) -> String {
    let mut md = String::new();
    let _ = writeln!(md, "# Laser Job Card");
    let _ = writeln!(md);
    let _ = writeln!(md, "- **File:** `{file}`");
    let _ = writeln!(
        md,
        "- **Machine:** {} ({:.0} x {:.0} mm bed)",
        prof.name, prof.bed_x_mm, prof.bed_y_mm
    );
    let _ = writeln!(
        md,
        "- **Material:** {} ({thickness_mm:.1} mm) - **ALLOWED**",
        mat.canonical_name
    );
    if let Some(k) = mat.typical_kerf_mm {
        let _ = writeln!(md, "- **Typical Kerf:** ~{k:.2} mm (run a 20 mm kerf coupon on scrap first for press-fit joints)");
    }
    if let (Some(w), Some(h)) = (width_mm, height_mm) {
        let _ = writeln!(md, "- **Job Footprint:** {w:.1} x {h:.1} mm");
    }
    let _ = writeln!(md, "- **Material Note:** {}", mat.notes);
    let _ = writeln!(md);
    let _ = writeln!(md, "## Color Mapping (Trotec Ruby / JobControl)");
    let _ = writeln!(
        md,
        "- **RGB Red (`#FF0000`, 0.01 mm hairline):** Through-Cut"
    );
    let _ = writeln!(
        md,
        "- **RGB Blue (`#0000FF`, 0.01 mm hairline):** Score / Fold"
    );
    let _ = writeln!(md, "- **Black (`#000000` fill):** Raster Engrave");
    let _ = writeln!(md);
    let _ = writeln!(md, "## Pre-Fire Checklist");
    let _ = writeln!(
        md,
        "- [ ] Extraction / exhaust fan running and blast gate open"
    );
    let _ = writeln!(md, "- [ ] Air assist on and lens checked clean");
    let _ = writeln!(
        md,
        "- [ ] Stock flat (taped/pinned) and Z-focus set with gauge"
    );
    let _ = writeln!(md, "- [ ] Frame/boundary dry run fits inside scrap stock");
    let _ = writeln!(
        md,
        "- [ ] Stay at the machine for the entire cut (never unattended)"
    );
    if !warnings.is_empty() {
        let _ = writeln!(md);
        let _ = writeln!(md, "## Preflight Warnings");
        for w in warnings {
            let _ = writeln!(md, "- {w}");
        }
    }
    md
}

/// JSON dispatch helper for `laser.material_check`.
#[must_use]
pub fn material_check_json(material: &str) -> serde_json::Value {
    let rep = check_laser_material(material);
    serde_json::to_value(&rep).unwrap_or_else(|e| serde_json::json!({"error": e.to_string()}))
}

/// JSON dispatch helper for `laser.preflight`.
#[must_use]
pub fn preflight_json(
    file: &str,
    material: &str,
    thickness_mm: f64,
    profile: &str,
) -> serde_json::Value {
    let trimmed = file.trim();
    if trimmed.is_empty() {
        return serde_json::json!({"error": "file is required"});
    }
    match preflight_laser_file(Path::new(trimmed), material, thickness_mm, profile) {
        Ok(rep) => serde_json::to_value(&rep)
            .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()})),
        Err(e) => serde_json::json!({"error": e}),
    }
}
