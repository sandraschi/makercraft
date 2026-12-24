//! The laser job card: one page to take to the machine.

use crate::laser::MaterialSafety;
use crate::laser_job::LaserJobReport;
use std::fmt::Write as _;

fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// Render the job card as Markdown.
#[must_use]
pub fn render(r: &LaserJobReport) -> String {
    let mut s = String::new();
    let name = std::path::Path::new(&r.file)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&r.file);
    let _ = writeln!(s, "# Laser job card: {name}\n");
    let _ = writeln!(
        s,
        "Status: **{}**\n",
        if r.ok {
            "ready to cut after the checks below"
        } else {
            "NOT ready, see Problems"
        }
    );

    let _ = writeln!(s, "## Material\n");
    let safety = match r.material.safety {
        MaterialSafety::Allowed => "allowed",
        MaterialSafety::Forbidden => "FORBIDDEN",
        MaterialSafety::Unknown => "unknown, ask the space",
    };
    let _ = writeln!(s, "- Material: {} ({safety})", r.material.canonical_name);
    let _ = writeln!(s, "- Thickness: {} mm", r.thickness_mm);
    if !r.machine.is_empty() {
        let _ = writeln!(s, "- Machine: {}", r.machine);
    }
    match r.kerf.kerf_mm {
        Some(k) => {
            let _ = writeln!(
                s,
                "- Kerf: {k:.2} mm ({}; {}), compensated on {} part(s)",
                r.kerf.source, r.kerf.detail, r.kerf.compensated_parts
            );
        }
        None => {
            let _ = writeln!(s, "- Kerf: not known, parts are cut as drawn");
        }
    }

    let _ = writeln!(s, "\n## Drawing\n");
    let _ = writeln!(
        s,
        "- Size as read: {:.1} x {:.1} mm, {} path(s) in the file",
        r.width_mm, r.height_mm, r.paths_in_file
    );
    let _ = writeln!(s, "- Parts: {} x {} copies", r.parts, r.copies);
    let _ = writeln!(s, "- Operations decided by: {}", r.operation_rule);

    let problems: Vec<_> = r.findings.iter().filter(|f| f.level == "error").collect();
    if !problems.is_empty() {
        let _ = writeln!(s, "\n## Problems\n");
        for f in problems {
            let _ = writeln!(s, "- {}", f.text);
        }
    }
    let checks: Vec<_> = r.findings.iter().filter(|f| f.level == "warning").collect();
    if !checks.is_empty() {
        let _ = writeln!(s, "\n## Check before cutting\n");
        for f in checks {
            let _ = writeln!(s, "- [ ] {}", f.text);
        }
    }
    let repaired: Vec<_> = r
        .findings
        .iter()
        .filter(|f| f.level == "repaired")
        .collect();
    if !repaired.is_empty() {
        let _ = writeln!(s, "\n## Repaired in the output\n");
        for f in repaired {
            let _ = writeln!(s, "- {}", f.text);
        }
    }

    if !r.sheets.is_empty() {
        let _ = writeln!(s, "\n## Sheets ({})\n", r.nest_method);
        let _ = writeln!(
            s,
            "| Sheet | Size mm | Parts | Cut | Score | Engrave | Minutes | File |"
        );
        let _ = writeln!(s, "|---|---|---|---|---|---|---|---|");
        for sheet in &r.sheets {
            let file = sheet
                .written_path
                .as_deref()
                .map_or("not written", |p| p.rsplit('/').next().unwrap_or(p));
            let _ = writeln!(
                s,
                "| {} | {:.0} x {:.0} | {} | {} | {} | {} | {:.1} | {file} |",
                sheet.number,
                sheet.width_mm,
                sheet.height_mm,
                sheet.parts,
                sheet.cut_paths,
                sheet.score_paths,
                sheet.engrave_shapes,
                sheet.minutes
            );
        }
        if let Some(u) = r.utilisation {
            let _ = writeln!(s, "\nSheet area used by parts: {:.0} %", u * 100.0);
        }
    }

    if let Some(e) = &r.estimate {
        let _ = writeln!(s, "\n## Estimate\n");
        let _ = writeln!(
            s,
            "- Cut {:.0} mm, score {:.0} mm, engrave {:.0} mm2, travel {:.0} mm",
            e.cut_length_mm, e.score_length_mm, e.engrave_area_mm2, e.travel_mm
        );
        let _ = writeln!(s, "- Machine time: about {:.1} minutes", e.minutes);
        match e.cost {
            Some(c) => {
                let _ = writeln!(s, "- Cost at the price per minute given: {c:.2}");
            }
            None => {
                let _ = writeln!(s, "- Cost: no price per minute given");
            }
        }
        for a in &e.assumptions {
            let _ = writeln!(s, "- {a}");
        }
    }

    let c = &r.convention;
    let _ = writeln!(s, "\n## File convention\n");
    let _ = writeln!(
        s,
        "- {}: cut {}, score {}, engrave {} filled, lines {} mm wide",
        c.title,
        hex(c.cut),
        hex(c.score),
        hex(c.engrave),
        c.hairline_mm
    );
    let _ = writeln!(
        s,
        "- {}: {}",
        if c.confirmed {
            "Confirmed"
        } else {
            "UNCONFIRMED"
        },
        c.source
    );
    let _ = writeln!(
        s,
        "- Order in the file: engrave, score, inner cuts, outer cuts"
    );

    let _ = writeln!(s, "\n## At the machine\n");
    for step in [
        "Material is what the card says, and the space allows it",
        "Sheet lies flat; focus set for the thickness",
        "Extraction running, lid closed",
        "Colours mapped to cut, score and engrave in the laser software",
        "Stay at the machine for the whole job",
    ] {
        let _ = writeln!(s, "- [ ] {step}");
    }
    s
}
