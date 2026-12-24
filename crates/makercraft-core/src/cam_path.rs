//! G-code for single milling moves (E5): a profile loop with lead-in and holding tabs, a
//! pocket as rings, a pecked hole. Z0 is the stock top; every depth is negative.

use crate::cam_ramp::ramp_pass;
use crate::geom2d::{Path2, Pt};
use std::fmt::Write as _;

/// Which side of a loop is waste.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Around a part: the waste is outside the loop.
    Outside,
    /// Inside an opening: the waste is inside the loop.
    Inside,
    /// A ring of a pocket.
    Pocket,
}

/// A closed tool-centre path.
#[derive(Debug, Clone, PartialEq)]
pub struct Loop {
    pub path: Path2,
    pub kind: Kind,
}

/// Cutting values for one program.
#[derive(Debug, Clone, PartialEq)]
pub struct Cut {
    pub depth: f64,
    pub stepdown: f64,
    pub feed: f64,
    pub plunge: f64,
    pub safe_z: f64,
    pub tool_d: f64,
    pub tabs: usize,
    pub tab_width: f64,
    pub tab_height: f64,
    pub lead: f64,
    pub climb: bool,
    /// Go down along the path at `ramp_angle_deg` instead of plunging straight.
    pub ramp: bool,
    pub ramp_angle_deg: f64,
}

impl Cut {
    /// Z of each pass: equal steps no deeper than the stepdown, ending at the full depth.
    #[must_use]
    pub fn levels(&self) -> Vec<f64> {
        let n = (self.depth / self.stepdown - 1e-9).ceil().max(1.0) as usize;
        (1..=n).map(|i| -self.depth * i as f64 / n as f64).collect()
    }
}

/// A loop ready to cut: turned the right way, starting mid-way along its longest side, with
/// the point the tool plunges at.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub path: Path2,
    pub kind: Kind,
    /// Plunge point; equal to the start of the path when no lead-in fits.
    pub lead: Pt,
    /// Where the tabs go, as distances along the path. `None` spreads them evenly.
    pub tab_centres: Option<Vec<f64>>,
}

/// With a clockwise spindle, conventional milling runs counter-clockwise around a part and
/// clockwise inside an opening; climb milling is the reverse.
pub(crate) fn wants_ccw(kind: Kind, climb: bool) -> bool {
    match kind {
        Kind::Outside => !climb,
        Kind::Inside | Kind::Pocket => climb,
    }
}

pub(crate) fn oriented(path: &Path2, ccw: bool) -> Path2 {
    let mut out = path.clone();
    if (out.signed_area() > 0.0) != ccw {
        out.reverse();
    }
    out
}

/// Choose direction, start point and lead-in for a profile loop. `outlines` are all outside
/// loops of the job: a lead-in must not start inside another part.
#[must_use]
pub fn prepare_loop(l: &Loop, cut: &Cut, outlines: &[Path2]) -> Plan {
    let path = oriented(&l.path, wants_ccw(l.kind, cut.climb));
    let n = path.points.len();
    let mut longest = (0, 0.0);
    for i in 0..n {
        let len = path.points[i].dist(path.points[(i + 1) % n]);
        if len > longest.1 {
            longest = (i, len);
        }
    }
    let (i, len) = longest;
    let (a, b) = (path.points[i], path.points[(i + 1) % n]);
    let start = Pt::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    let mut points = vec![start];
    points.extend((1..=n).map(|k| path.points[(i + k) % n]));
    let mut turned = Path2::new(points, true);
    turned.layer.clone_from(&path.layer);

    let mut lead = start;
    if len > 1e-9 {
        let normal = (-(b.y - a.y) / len, (b.x - a.x) / len);
        'search: for scale in [1.0, 0.5, 0.25] {
            for side in [1.0, -1.0] {
                let reach = cut.lead * scale * side;
                let candidate = Pt::new(start.x + normal.0 * reach, start.y + normal.1 * reach);
                let fits = match l.kind {
                    Kind::Outside => !outlines.iter().any(|o| o.contains(candidate)),
                    Kind::Inside | Kind::Pocket => l.path.contains(candidate),
                };
                if fits {
                    lead = candidate;
                    break 'search;
                }
            }
        }
    }
    Plan {
        path: turned,
        kind: l.kind,
        lead,
        tab_centres: None,
    }
}

/// What one loop added to the program.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Done {
    pub length_mm: f64,
    /// Holding tabs left on this loop.
    pub tabs: usize,
    pub warning: Option<String>,
}

pub(crate) fn xy(g: &mut String, code: &str, p: Pt, feed: Option<f64>) {
    match feed {
        Some(f) => {
            let _ = writeln!(g, "{code} X{:.3} Y{:.3} F{f:.0}", p.x, p.y);
        }
        None => {
            let _ = writeln!(g, "{code} X{:.3} Y{:.3}", p.x, p.y);
        }
    }
}

/// Feed to `z`: at plunge feed going down, at cutting feed coming up.
pub(crate) fn to_z(g: &mut String, from: f64, z: f64, cut: &Cut) {
    let feed = if z < from { cut.plunge } else { cut.feed };
    let _ = writeln!(g, "G1 Z{z:.3} F{feed:.0}");
}

/// Stretches of the loop, by distance from its start, where a tab is left.
pub(crate) fn tab_spans(length: f64, cut: &Cut) -> Vec<(f64, f64)> {
    // The tool is as wide as its diameter, so the lifted stretch is that much longer.
    let span = cut.tab_width + cut.tool_d;
    let n = cut.tabs.min((length / (2.0 * span)).floor() as usize);
    (0..n)
        .map(|i| {
            let centre = length * (i as f64 + 0.5) / n as f64;
            (centre - span / 2.0, centre + span / 2.0)
        })
        .collect()
}

/// Cut once around a closed path at `z`, lifting to `tab_top` over the tab spans.
fn around(g: &mut String, path: &Path2, z: f64, spans: &[(f64, f64)], tab_top: f64, cut: &Cut) {
    let n = path.points.len();
    let mut at = 0.0;
    let mut current_z = z;
    for i in 0..n {
        let (a, b) = (path.points[i], path.points[(i + 1) % n]);
        let len = a.dist(b);
        if len <= 1e-9 {
            continue;
        }
        // Where this side crosses the edge of a tab.
        let mut stops: Vec<f64> = spans
            .iter()
            .flat_map(|(s0, s1)| [*s0, *s1])
            .filter(|s| *s > at + 1e-9 && *s < at + len - 1e-9)
            .collect();
        stops.push(at + len);
        stops.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
        let mut from = at;
        for stop in stops {
            let mid = (from + stop) / 2.0;
            let wanted = if spans.iter().any(|(s0, s1)| mid > *s0 && mid < *s1) {
                tab_top
            } else {
                z
            };
            if (wanted - current_z).abs() > 1e-9 {
                to_z(g, current_z, wanted, cut);
                current_z = wanted;
            }
            let t = (stop - at) / len;
            xy(
                g,
                "G1",
                Pt::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t),
                Some(cut.feed),
            );
            from = stop;
        }
        at += len;
    }
    if (current_z - z).abs() > 1e-9 {
        to_z(g, current_z, z, cut);
    }
}

/// A profile loop: plunge at the lead-in point, cut around once per pass, leave tabs on the
/// last passes of an outline.
pub fn emit_loop(g: &mut String, plan: &Plan, number: usize, cut: &Cut) -> Done {
    let mut done = Done::default();
    let Some(start) = plan.path.points.first().copied() else {
        return done;
    };
    let length = plan.path.length();
    let tab_top = -(cut.depth - cut.tab_height);
    let spans = if plan.kind == Kind::Outside && cut.tabs > 0 {
        let half = (cut.tab_width + cut.tool_d) / 2.0;
        plan.tab_centres.as_ref().map_or_else(
            || tab_spans(length, cut),
            |centres| centres.iter().map(|c| (c - half, c + half)).collect(),
        )
    } else {
        Vec::new()
    };
    done.tabs = spans.len();
    if plan.kind == Kind::Outside && cut.tabs > 0 && spans.is_empty() {
        done.warning = Some(format!(
            "Outline {number} is too short for tabs ({length:.0} mm around); it comes loose on the last pass."
        ));
    }
    let label = match plan.kind {
        Kind::Outside => "outside profile",
        Kind::Inside => "inside profile",
        Kind::Pocket => "pocket ring",
    };
    let _ = writeln!(
        g,
        "; Loop {number}: {label}, {length:.1} mm around, {} tab(s)",
        spans.len()
    );
    let levels = cut.levels();
    if cut.ramp {
        // Ramp in along the loop itself: no plunge, so no lead-in is needed.
        let _ = writeln!(g, "G0 Z{:.2}", cut.safe_z);
        xy(g, "G0", start, None);
        to_z(g, cut.safe_z, 0.0, cut);
        let (mut offset, mut z_prev) = (0.0, 0.0);
        for z in &levels {
            let tabbed: &[(f64, f64)] = if *z < tab_top - 1e-9 { &spans } else { &[] };
            let (travelled, _) = ramp_pass(g, &plan.path, offset, z_prev, *z, tabbed, tab_top, cut);
            done.length_mm += travelled;
            offset = (offset + travelled).rem_euclid(length.max(1e-9));
            z_prev = *z;
        }
        let _ = writeln!(g, "G0 Z{:.2}", cut.safe_z);
        return done;
    }
    let has_lead = plan.lead.dist(start) > 1e-9;
    let _ = writeln!(g, "G0 Z{:.2}", cut.safe_z);
    xy(g, "G0", plan.lead, None);
    let mut z_now = cut.safe_z;
    for (k, z) in levels.iter().enumerate() {
        to_z(g, z_now, *z, cut);
        z_now = *z;
        if has_lead {
            xy(g, "G1", start, Some(cut.feed));
            done.length_mm += cut.lead;
        }
        let tabbed: &[(f64, f64)] = if *z < tab_top - 1e-9 { &spans } else { &[] };
        around(g, &plan.path, *z, tabbed, tab_top, cut);
        done.length_mm += length;
        if has_lead && k + 1 < levels.len() {
            // Back out along the slot already cut, to plunge off the part again.
            xy(g, "G1", plan.lead, Some(cut.feed));
        }
    }
    let _ = writeln!(g, "G0 Z{:.2}", cut.safe_z);
    done
}

/// The same closed path starting at its vertex nearest to `to`.
fn starting_near(path: &Path2, to: Pt) -> Path2 {
    let n = path.points.len();
    let mut best = (0, f64::MAX);
    for (i, p) in path.points.iter().enumerate() {
        let d = p.dist(to);
        if d < best.1 {
            best = (i, d);
        }
    }
    Path2::new(
        (0..n).map(|k| path.points[(best.0 + k) % n]).collect(),
        true,
    )
}

/// A pocket: at each depth, the rings from the middle outward. Returns the length cut.
pub fn emit_pocket(g: &mut String, rings: &[Loop], number: usize, cut: &Cut, head: &mut Pt) -> f64 {
    let mut length = 0.0;
    let entry = if cut.ramp {
        format!("Ramps in at {:.0} degrees.", cut.ramp_angle_deg)
    } else {
        "Plunges straight down: use a centre-cutting end mill.".to_string()
    };
    let _ = writeln!(g, "; Pocket {number}: {} ring(s). {entry}", rings.len());
    let mut z_prev = 0.0;
    for z in cut.levels() {
        let mut down = false;
        for ring in rings {
            let path = starting_near(
                &oriented(&ring.path, wants_ccw(Kind::Pocket, cut.climb)),
                *head,
            );
            let Some(start) = path.points.first().copied() else {
                continue;
            };
            // A short hop to the next ring stays in cleared stock; anything longer goes up.
            if down && head.dist(start) <= cut.tool_d {
                xy(g, "G1", start, Some(cut.feed));
                around(g, &path, z, &[], 0.0, cut);
                length += path.length();
                *head = start;
            } else if cut.ramp {
                let _ = writeln!(g, "G0 Z{:.2}", cut.safe_z);
                xy(g, "G0", start, None);
                to_z(g, cut.safe_z, z_prev, cut);
                let (travelled, end) = ramp_pass(g, &path, 0.0, z_prev, z, &[], 0.0, cut);
                length += travelled;
                *head = end;
                down = true;
            } else {
                let _ = writeln!(g, "G0 Z{:.2}", cut.safe_z);
                xy(g, "G0", start, None);
                to_z(g, cut.safe_z, z, cut);
                down = true;
                around(g, &path, z, &[], 0.0, cut);
                length += path.length();
                *head = start;
            }
        }
        let _ = writeln!(g, "G0 Z{:.2}", cut.safe_z);
        z_prev = z;
    }
    length
}

/// The wall of a pocket at final size, once around at full depth after the rings have
/// cleared the rest. Returns the length cut.
pub fn emit_wall(g: &mut String, loops: &[Loop], number: usize, cut: &Cut, head: &mut Pt) -> f64 {
    let mut length = 0.0;
    let _ = writeln!(g, "; Pocket {number}: wall finishing pass at full depth");
    for wall in loops {
        let path = starting_near(
            &oriented(&wall.path, wants_ccw(Kind::Pocket, cut.climb)),
            *head,
        );
        let Some(start) = path.points.first().copied() else {
            continue;
        };
        let _ = writeln!(g, "G0 Z{:.2}", cut.safe_z);
        xy(g, "G0", start, None);
        to_z(g, cut.safe_z, -cut.depth, cut);
        around(g, &path, -cut.depth, &[], 0.0, cut);
        length += path.length();
        *head = start;
    }
    let _ = writeln!(g, "G0 Z{:.2}", cut.safe_z);
    length
}

/// A hole of tool size, pecked in steps of the stepdown.
pub fn emit_drill(g: &mut String, at: Pt, number: usize, cut: &Cut) {
    let _ = writeln!(g, "; Hole {number} at X{:.3} Y{:.3}", at.x, at.y);
    xy(g, "G0", at, None);
    for z in cut.levels() {
        let _ = writeln!(g, "G1 Z{z:.3} F{:.0}", cut.plunge);
        let _ = writeln!(g, "G0 Z{:.2}", cut.safe_z);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom2d::rect_path;

    fn cut() -> Cut {
        Cut {
            depth: 6.0,
            stepdown: 2.5,
            feed: 1200.0,
            plunge: 400.0,
            safe_z: 10.0,
            tool_d: 6.0,
            tabs: 4,
            tab_width: 6.0,
            tab_height: 1.5,
            lead: 6.0,
            climb: false,
            ramp: false,
            ramp_angle_deg: 3.0,
        }
    }

    #[test]
    fn passes_are_equal_steps_no_deeper_than_the_stepdown() {
        assert_eq!(cut().levels(), vec![-2.0, -4.0, -6.0]);
        let one = Cut {
            stepdown: 6.0,
            ..cut()
        };
        assert_eq!(one.levels(), vec![-6.0]);
    }

    #[test]
    fn an_outline_runs_counter_clockwise_and_is_entered_from_outside() {
        let l = Loop {
            path: rect_path(0.0, 0.0, 100.0, 60.0),
            kind: Kind::Outside,
        };
        let plan = prepare_loop(&l, &cut(), std::slice::from_ref(&l.path));
        assert!(plan.path.signed_area() > 0.0);
        // Starts in the middle of a long side, not in a corner.
        assert_eq!(plan.path.points[0], Pt::new(50.0, 0.0));
        assert_eq!(plan.lead, Pt::new(50.0, -6.0));
        let climb = prepare_loop(
            &l,
            &Cut {
                climb: true,
                ..cut()
            },
            std::slice::from_ref(&l.path),
        );
        assert!(climb.path.signed_area() < 0.0);
    }

    #[test]
    fn an_opening_runs_clockwise_and_is_entered_from_inside() {
        let l = Loop {
            path: rect_path(0.0, 0.0, 40.0, 30.0),
            kind: Kind::Inside,
        };
        let plan = prepare_loop(&l, &cut(), &[]);
        assert!(plan.path.signed_area() < 0.0);
        assert!(l.path.contains(plan.lead));
        // An opening too tight for any lead-in is plunged on the path.
        let slit = Loop {
            path: rect_path(0.0, 0.0, 40.0, 0.4),
            kind: Kind::Inside,
        };
        let tight = prepare_loop(&slit, &cut(), &[]);
        assert_eq!(tight.lead, tight.path.points[0]);
    }

    #[test]
    fn a_lead_in_does_not_start_inside_a_neighbouring_part() {
        let part = rect_path(0.0, 0.0, 100.0, 60.0);
        // A neighbour right below the long bottom side, where the lead-in would start.
        let neighbour = rect_path(0.0, -20.0, 100.0, 18.0);
        let l = Loop {
            path: part.clone(),
            kind: Kind::Outside,
        };
        let plan = prepare_loop(&l, &cut(), &[part.clone(), neighbour.clone()]);
        assert!(!neighbour.contains(plan.lead) && !part.contains(plan.lead));
    }

    #[test]
    fn tabs_are_left_only_on_the_passes_below_their_top() {
        let l = Loop {
            path: rect_path(0.0, 0.0, 100.0, 60.0),
            kind: Kind::Outside,
        };
        let c = cut();
        let plan = prepare_loop(&l, &c, std::slice::from_ref(&l.path));
        let mut g = String::new();
        let done = emit_loop(&mut g, &plan, 1, &c);
        assert_eq!(done.tabs, 4);
        // Tab top is 1.5 mm above the bottom: only the last pass (-6) is below it.
        assert_eq!(g.matches("G1 Z-4.500").count(), 4);
        assert_eq!(g.matches("G1 Z-6.000").count(), 5);
        // Three passes around 320 mm plus three lead-ins.
        assert!((done.length_mm - (3.0 * 320.0 + 3.0 * 6.0)).abs() < 1e-6);
        assert!(g.trim_end().ends_with("G0 Z10.00"));
        // The tool never moves sideways below the stock top at rapid.
        assert!(!g
            .lines()
            .any(|line| line.starts_with("G0 X") && line.contains('Z')));
    }

    #[test]
    fn a_small_outline_gets_fewer_tabs_or_a_warning() {
        let c = cut();
        // 24 mm per tab is needed; a 30 x 20 outline is 100 mm around.
        assert_eq!(tab_spans(100.0, &c).len(), 4);
        assert_eq!(tab_spans(60.0, &c).len(), 2);
        let tiny = Loop {
            path: rect_path(0.0, 0.0, 5.0, 5.0),
            kind: Kind::Outside,
        };
        let plan = prepare_loop(&tiny, &c, std::slice::from_ref(&tiny.path));
        let mut g = String::new();
        let done = emit_loop(&mut g, &plan, 3, &c);
        assert_eq!(done.tabs, 0);
        assert!(done
            .warning
            .is_some_and(|w| w.contains("Outline 3") && w.contains("loose")));
    }

    #[test]
    fn pocket_rings_are_cut_at_every_depth_and_a_hole_is_pecked() {
        let rings = vec![
            Loop {
                path: rect_path(10.0, 10.0, 4.0, 4.0),
                kind: Kind::Pocket,
            },
            Loop {
                path: rect_path(8.0, 8.0, 8.0, 8.0),
                kind: Kind::Pocket,
            },
        ];
        let c = cut();
        let mut g = String::new();
        let mut head = Pt::new(0.0, 0.0);
        let length = emit_pocket(&mut g, &rings, 1, &c, &mut head);
        assert!((length - 3.0 * (16.0 + 32.0)).abs() < 1e-6);
        // One plunge per depth: the hop to the second ring stays down.
        assert_eq!(g.matches("F400").count(), 3);
        let mut d = String::new();
        emit_drill(&mut d, Pt::new(5.0, 5.0), 1, &c);
        assert_eq!(d.matches("G1 Z-").count(), 3);
    }
}
