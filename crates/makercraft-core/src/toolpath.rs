//! G-code parser behind the safety check and the preview.
//!
//! A controller reads every word on a line, so this does too: `N10 G90 G0 X900` moves the machine
//! exactly like `G0 X900`. A command that moves the tool in a way this parser does not follow goes
//! into [`Parsed::refusals`]; the safety check treats those as errors, never as harmless.

use crate::{MakerError, ParsedToolpath, ToolpathSegment};

/// Straight pieces an arc is divided into.
const ARC_STEPS: usize = 24;

pub(crate) struct Parsed {
    pub path: ParsedToolpath,
    /// Remarks that do not make the program unsafe.
    pub notes: Vec<String>,
    /// Lines whose movement cannot be checked.
    pub refusals: Vec<String>,
    /// Lines that are only right for printers: a move from the home position, which printers have at
    /// zero, and the texts and bare letters their firmware reads.
    pub printer_only: Vec<String>,
    /// Lines that go wrong on printers only.
    pub printer_faults: Vec<String>,
    pub seen_units: bool,
    pub inches: bool,
}

/// Removes `(...)` and `;` comments. A `;` inside brackets belongs to the bracket comment.
fn strip_comments(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_brackets = false;
    for c in raw.chars() {
        match c {
            ')' if in_brackets => {
                in_brackets = false;
                out.push(' ');
            }
            _ if in_brackets => {}
            '(' => in_brackets = true,
            ';' => break,
            _ => out.push(c.to_ascii_uppercase()),
        }
    }
    out
}

/// The program as the check reads it, without comments: what is sent must be what was checked.
pub(crate) fn without_comments(gcode: &str) -> String {
    gcode
        .lines()
        .map(|raw| strip_comments(raw).trim().to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

/// What printer firmware reads beside letter and number words. None of it says where to move.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Extra {
    None,
    /// A letter without a number is a switch, as in `M84 E`, or names an axis, as in `G28 X`.
    Bare,
    /// The same, and a value can be a text in quotes, as in `M862.3 P "MK4S"`.
    Quoted,
    /// The rest of the line after this letter is a text: `M486 A` names an object, `M115 U` a
    /// firmware version.
    Text(char),
}

fn extra_of(words: &[(char, f64)]) -> Extra {
    match words.first() {
        Some(('G', v)) if [28.0, 29.0].contains(v) => Extra::Bare,
        Some(('M', v)) if [17.0, 18.0, 84.0, 569.0, 591.0, 593.0].contains(v) => Extra::Bare,
        Some(('M', v)) if v.trunc() == 862.0 => Extra::Quoted,
        Some(('M', 486.0)) => Extra::Text('A'),
        Some(('M', 115.0)) => Extra::Text('U'),
        _ => Extra::None,
    }
}

/// Splits a line into letter and number words. Spaces between and inside words are optional.
/// A bare letter counts as zero, which is how `G28 X` and `G28 X0` mean the same.
pub(crate) fn line_words(raw: &str, line_no: usize) -> Result<Vec<(char, f64)>, MakerError> {
    read_words(raw, line_no).map(|(words, _)| words)
}

/// `M486 A` names an object, and that name may hold brackets, as in `cube.stl (Instance 1)`.
pub(crate) fn names_object(raw: &str) -> bool {
    let start = raw.split('(').next().unwrap_or(raw);
    read_words(start, 0).is_ok_and(|(words, extra)| extra && words.first() == Some(&('M', 486.0)))
}

/// The words of a line, and whether it holds something that only printers read.
fn read_words(raw: &str, line_no: usize) -> Result<(Vec<(char, f64)>, bool), MakerError> {
    let line = strip_comments(raw);
    let mut extra_seen = false;
    let mut rest = line.trim_start();
    let mut words = Vec::new();
    while let Some(letter) = rest.chars().next() {
        let shown = rest.split_whitespace().next().unwrap_or(rest);
        if !letter.is_ascii_alphabetic() {
            return Err(MakerError::Parse(format!(
                "line {line_no}: bad token '{shown}'"
            )));
        }
        let tail = rest[1..].trim_start();
        let extra = extra_of(&words);
        if extra == Extra::Text(letter) {
            extra_seen = true;
            break;
        }
        if let Some((_, after)) = tail
            .strip_prefix('"')
            .filter(|_| extra == Extra::Quoted)
            .and_then(|text| text.split_once('"'))
        {
            extra_seen = true;
            rest = after.trim_start();
            continue;
        }
        let bare = tail.is_empty() || tail.starts_with(|c: char| c.is_ascii_alphabetic());
        if bare && matches!(extra, Extra::Bare | Extra::Quoted) {
            extra_seen = true;
            // `G29 G` is an option of G29 and not the command G0.
            if !matches!(letter, 'G' | 'M') {
                words.push((letter, 0.0));
            }
            rest = tail;
            continue;
        }
        let end = tail
            .char_indices()
            .find(|(i, c)| !(c.is_ascii_digit() || *c == '.' || (*i == 0 && "+-".contains(*c))))
            .map_or(tail.len(), |(i, _)| i);
        let value: f64 = tail[..end]
            .parse()
            .map_err(|_| MakerError::Parse(format!("line {line_no}: bad number '{shown}'")))?;
        words.push((letter, value));
        rest = tail[end..].trim_start();
    }
    Ok((words, extra_seen))
}

/// The numbers of all `letter` words, in tenths, so that G38.2 is 382 and G1 is 10.
fn codes(words: &[(char, f64)], letter: char) -> Vec<i64> {
    words
        .iter()
        .filter(|(k, _)| *k == letter)
        .map(|(_, v)| (v * 10.0).round() as i64)
        .collect()
}

struct Modes {
    absolute: bool,
    unit: f64,
    /// 0 to 3 for G0 to G3. Controllers start in G0.
    motion: i64,
    xy_plane: bool,
    feed: f64,
}

type Point = (f64, f64, f64);

/// Centre of an arc given by its radius, as an offset from the start. A negative radius means the
/// longer way round. `None` when no such arc exists.
fn radius_to_centre(dx: f64, dy: f64, r: f64, clockwise: bool) -> Option<(f64, f64)> {
    let d2 = dx * dx + dy * dy;
    let h2 = 4.0 * r * r - d2;
    if d2 < 1e-12 || h2 < -1e-2 {
        return None;
    }
    let mut h = -h2.max(0.0).sqrt() / d2.sqrt();
    if !clockwise {
        h = -h;
    }
    if r < 0.0 {
        h = -h;
    }
    Some((0.5 * (dx - dy * h), 0.5 * (dy + dx * h)))
}

/// Points along an arc in the XY plane, with its outermost points, ending exactly at `to`.
fn arc_points(from: Point, to: Point, centre: (f64, f64), clockwise: bool) -> Vec<Point> {
    use std::f64::consts::TAU;
    let (cx, cy) = centre;
    let r = ((from.0 - cx).powi(2) + (from.1 - cy).powi(2)).sqrt();
    let a0 = (from.1 - cy).atan2(from.0 - cx);
    let mut sweep = (to.1 - cy).atan2(to.0 - cx) - a0;
    if (to.0 - from.0).abs() < 1e-5 && (to.1 - from.1).abs() < 1e-5 {
        sweep = if clockwise { -TAU } else { TAU };
    } else if clockwise && sweep >= 0.0 {
        sweep -= TAU;
    } else if !clockwise && sweep <= 0.0 {
        sweep += TAU;
    }
    let mut parts: Vec<f64> = (1..ARC_STEPS)
        .map(|s| s as f64 / ARC_STEPS as f64)
        .collect();
    // An arc reaches furthest where it crosses an axis direction.
    parts.extend(
        (-8..=8)
            .map(|quarter| (f64::from(quarter) * TAU / 4.0 - a0) / sweep)
            .filter(|t| *t > 1e-9 && *t < 1.0 - 1e-9),
    );
    parts.sort_by(f64::total_cmp);
    parts.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    parts
        .into_iter()
        .map(|t| {
            let a = a0 + sweep * t;
            (
                cx + r * a.cos(),
                cy + r * a.sin(),
                from.2 + (to.2 - from.2) * t,
            )
        })
        .chain(std::iter::once(to))
        .collect()
}

fn segment(line_no: usize, rapid: bool, from: Point, to: Point, feed: f64) -> ToolpathSegment {
    ToolpathSegment {
        line_no,
        rapid,
        from_x_mm: from.0,
        from_y_mm: from.1,
        from_z_mm: from.2,
        to_x_mm: to.0,
        to_y_mm: to.1,
        to_z_mm: to.2,
        feed_mm_min: feed,
    }
}

fn bounds(segments: &[ToolpathSegment], axis: fn(&ToolpathSegment) -> f64) -> (f64, f64) {
    if segments.is_empty() {
        return (0.0, 0.0);
    }
    segments
        .iter()
        .map(axis)
        .fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)))
}

/// Parse G-code into motion segments: G0 to G3 with modal repeats, G90/G91, G20/G21, and arcs by
/// centre (I/J) or radius (R).
pub(crate) fn parse(gcode: &str) -> Result<Parsed, MakerError> {
    let mut segments: Vec<ToolpathSegment> = Vec::new();
    let mut notes = Vec::new();
    let mut refusals = Vec::new();
    let mut printer_only = Vec::new();
    let mut printer_faults = Vec::new();
    // Axes whose place is not known here: where the last job ended, or after homing, probing,
    // parking and changing tools. Printers often home over the bed centre. Start code lifts the
    // nozzle before anything else, so the height counts as known at first.
    let mut lost = [true, true, false];
    // Probing ends just above the bed, so only going down from there is a risk.
    let mut near_bed = false;
    // Axes that went home and have had no absolute position since.
    let mut at_home = [false; 3];
    let mut seen_units = false;
    let mut pos: Point = (0.0, 0.0, 0.0);
    let mut modes = Modes {
        absolute: true,
        unit: 1.0,
        motion: 0,
        xy_plane: true,
        feed: 1200.0,
    };

    for (idx, raw) in gcode.lines().enumerate() {
        let line_no = idx + 1;
        if raw.contains('\r') {
            refusals.push(format!(
                "line {line_no}: a line break that only some controllers read as one"
            ));
        }
        let (words, extra) = read_words(raw, line_no)?;
        if extra {
            printer_only.push(format!(
                "line {line_no}: a text or a letter without a number, which only printers read"
            ));
        }
        let param = |p: char| words.iter().find(|(k, _)| *k == p).map(|(_, v)| *v);
        let g_codes = codes(&words, 'G');
        let m_codes = codes(&words, 'M');
        let has_axes = words.iter().any(|(k, _)| matches!(k, 'X'..='Z'));
        let numbered = matches!(words.first(), Some(('N', _)));
        if words
            .iter()
            .skip(1 + usize::from(numbered))
            .any(|(k, _)| matches!(k, 'G' | 'M'))
        {
            printer_faults.push(format!(
                "line {line_no}: printers read only the first command on a line"
            ));
        }

        // Modes take effect before the move on the same line, wherever they stand.
        let mut moves: Vec<i64> = Vec::new();
        // The axis words belong to another command, such as homing, and are not a move.
        let mut axes_taken = false;
        let mut homing = false;
        for &g in &g_codes {
            match g {
                0 | 10 | 20 | 30 => moves.push(g / 10),
                170 => modes.xy_plane = true,
                180 | 190 => modes.xy_plane = false,
                200 | 210 => {
                    modes.unit = if g == 200 { 25.4 } else { 1.0 };
                    seen_units = true;
                }
                900 => modes.absolute = true,
                910 => modes.absolute = false,
                280 | 300 => {
                    axes_taken = true;
                    homing = true;
                }
                40 if has_axes => {
                    axes_taken = true;
                    refusals.push(format!("line {line_no}: a pause (G4) with axis words"));
                }
                // Storing the home position and bed levelling.
                281..=299 | 301..=309 => axes_taken = true,
                901 => refusals.push(format!(
                    "line {line_no}: G90.1 absolute arc centres cannot be checked"
                )),
                923 => refusals.push(format!(
                    "line {line_no}: G92.3 brings back an origin that is not known here"
                )),
                530 => refusals.push(format!(
                    "line {line_no}: G53 machine coordinates cannot be checked"
                )),
                100 if has_axes => {
                    axes_taken = true;
                    refusals.push(format!(
                        "line {line_no}: G10 moves the origin, later positions cannot be checked"
                    ));
                }
                920 => {
                    axes_taken = true;
                    let moved =
                        [('X', pos.0), ('Y', pos.1), ('Z', pos.2)]
                            .iter()
                            .any(|(k, now)| {
                                param(*k).is_some_and(|v| (v * modes.unit - now).abs() > 1e-6)
                            });
                    // Without any word it sets every axis to zero.
                    if moved || !words.iter().any(|(k, _)| "XYZEABC".contains(*k)) {
                        refusals.push(format!(
                            "line {line_no}: G92 moves the origin, later positions cannot be checked"
                        ));
                    }
                }
                // Among them diameter mode, circular pockets, polar words, scaling, macros, rotation.
                50..=79
                | 120
                | 130
                | 160
                | 330..=339
                | 380..=389
                | 510
                | 650..=689
                | 730..=769
                | 810..=899 => {
                    axes_taken = true;
                    refusals.push(format!(
                        "line {line_no}: G{} moves the tool in a way that cannot be checked",
                        g as f64 / 10.0
                    ));
                }
                // Known codes that leave a repeated move on the same line in force.
                400..=499 | 540..=649 | 690 | 800 | 911 | 930..=999 => {}
                _ if has_axes => {
                    axes_taken = true;
                    refusals.push(format!(
                        "line {line_no}: unknown command G{} with axis words cannot be checked",
                        g as f64 / 10.0
                    ));
                }
                _ => {}
            }
        }
        for &m in &m_codes {
            // Steps per mm, home and tool offsets, live height change, delta geometry, probe offset.
            let shifts = matches!(m, 920 | 2060 | 2180 | 2900 | 6650 | 6660 | 8510) && has_axes;
            // Other programs and the current point as the new home.
            if shifts || matches!(m, 970 | 980 | 4280) {
                refusals.push(format!(
                    "line {line_no}: M{} changes later moves in a way that cannot be checked",
                    m as f64 / 10.0
                ));
            }
        }
        // M3 to M9 can share a line with a repeated move. Others, such as M203, own their words.
        if m_codes.iter().any(|m| !(0..=90).contains(m)) {
            axes_taken = true;
        }
        if moves.len() > 1 {
            refusals.push(format!("line {line_no}: more than one move on a line"));
        }
        for axis in ['X', 'Y', 'Z', 'I', 'J', 'R'] {
            if (!axes_taken || !moves.is_empty())
                && words.iter().filter(|(k, _)| *k == axis).count() > 1
            {
                refusals.push(format!("line {line_no}: {axis} is given twice"));
            }
        }
        let follows = !homing && !axes_taken || !moves.is_empty();
        let from_nowhere = lost[0] || lost[1];
        if follows && has_axes {
            for (i, p) in ['X', 'Y', 'Z'].into_iter().enumerate() {
                let Some(v) = param(p) else { continue };
                if modes.absolute {
                    lost[i] = false;
                    near_bed &= p != 'Z';
                } else if lost[i] && v != 0.0 || near_bed && p == 'Z' && v < 0.0 {
                    printer_faults.push(format!(
                        "line {line_no}: a relative {p} move after homing or probing, from a place that is not known here"
                    ));
                }
            }
        }
        if follows && has_axes && moves.is_empty() {
            printer_faults.push(format!(
                "line {line_no}: a move without G0 or G1, which many printers skip"
            ));
        }
        if g_codes.contains(&920)
            && ['X', 'Y', 'Z']
                .into_iter()
                .enumerate()
                .any(|(i, p)| param(p).is_some() && (lost[i] || near_bed && p == 'Z'))
        {
            printer_faults.push(format!(
                "line {line_no}: G92 names a place that is not known here, so it may move the origin"
            ));
        }
        // Homing, parking, probing, levelling, going back to a saved place, changing the filament.
        let wanders = g_codes
            .iter()
            .any(|g| matches!(g, 270 | 280..=309 | 340 | 420 | 610 | 800))
            || m_codes.contains(&6000);
        let tool = words.get(usize::from(numbered));
        near_bed |= g_codes.iter().any(|g| (290..=309).contains(g));
        if wanders || matches!(tool, Some(('T', _))) {
            lost[0] = true;
            lost[1] = true;
            // With O the printer homes only when it has to, so even the height is open.
            lost[2] |= param('O').is_some();
        }
        let mut unknown = false;
        for (i, p) in ['X', 'Y', 'Z'].into_iter().enumerate() {
            if let Some(v) = param(p).filter(|_| homing || follows) {
                unknown |= at_home[i] && !modes.absolute && v != 0.0;
            }
        }
        if unknown {
            printer_only.push(format!(
                "line {line_no}: a relative move from the home position, which is not known here"
            ));
        }
        if homing {
            // The axis words are a point on the way home. The machine passes it in a rapid.
            let via = |p: char, now: f64| match param(p) {
                Some(v) if modes.absolute => v * modes.unit,
                Some(v) => now + v * modes.unit,
                None => now,
            };
            let to = (via('X', pos.0), via('Y', pos.1), via('Z', pos.2));
            if has_axes {
                segments.push(segment(line_no, true, pos, to, modes.feed));
            }
            let homes = |p: char| !has_axes || param(p).is_some();
            if to.2 < -1e-6 && (homes('X') || homes('Y')) {
                refusals.push(format!(
                    "line {line_no}: homing X or Y while the tool is below Z0"
                ));
            }
            // Where home lies is not known here. Zero is right for printers, and for a mill it
            // makes every later rapid below the stock top count as a plunge.
            pos = (
                if homes('X') { 0.0 } else { to.0 },
                if homes('Y') { 0.0 } else { to.1 },
                if homes('Z') { 0.0 } else { to.2 },
            );
            for (i, p) in ['X', 'Y', 'Z'].into_iter().enumerate() {
                at_home[i] |= homes(p);
            }
        }
        if let Some(&motion) = moves.first() {
            modes.motion = motion;
        } else if axes_taken {
            continue;
        }
        if let Some(f) = param('F') {
            modes.feed = f * modes.unit;
        }

        let arc = modes.motion >= 2;
        if !has_axes && !(arc && (param('I').is_some() || param('J').is_some())) {
            continue;
        }
        let axis = |p: char, now: f64| match param(p) {
            Some(v) if modes.absolute => v * modes.unit,
            Some(v) => now + v * modes.unit,
            None => now,
        };
        let to = (axis('X', pos.0), axis('Y', pos.1), axis('Z', pos.2));
        let mut points = vec![to];
        if arc && from_nowhere {
            printer_faults.push(format!(
                "line {line_no}: an arc after homing or probing, from a place that is not known here"
            ));
        }
        if arc && (at_home[0] || at_home[1]) {
            printer_only.push(format!(
                "line {line_no}: an arc from the home position, which is not known here"
            ));
        }
        for (i, p) in ['X', 'Y', 'Z'].into_iter().enumerate() {
            if modes.absolute && param(p).is_some() {
                at_home[i] = false;
            }
        }
        if arc {
            let clockwise = modes.motion == 2;
            if !modes.xy_plane {
                refusals.push(format!(
                    "line {line_no}: arcs outside the XY plane (G18, G19) cannot be checked"
                ));
            }
            let offset = |p: char| param(p).unwrap_or(0.0) * modes.unit;
            let centre = if param('I').is_some() || param('J').is_some() {
                Some((offset('I'), offset('J')))
            } else if param('R').is_some() {
                let found = radius_to_centre(to.0 - pos.0, to.1 - pos.1, offset('R'), clockwise);
                if found.is_none() {
                    refusals.push(format!("line {line_no}: no arc fits radius R"));
                }
                found
            } else {
                notes.push(format!(
                    "line {line_no}: G{} arc without I/J approximated as straight move",
                    modes.motion
                ));
                None
            };
            if let Some((i, j)) = centre.filter(|(i, j)| i.hypot(*j) > 1e-6) {
                points = arc_points(pos, to, (pos.0 + i, pos.1 + j), clockwise);
            }
        }
        for point in points {
            segments.push(segment(line_no, modes.motion == 0, pos, point, modes.feed));
            pos = point;
        }
    }

    let (min_x_mm, max_x_mm) = bounds(&segments, |s| s.to_x_mm);
    let (min_y_mm, max_y_mm) = bounds(&segments, |s| s.to_y_mm);
    let (min_z_mm, max_z_mm) = bounds(&segments, |s| s.to_z_mm);
    Ok(Parsed {
        path: ParsedToolpath {
            segments,
            min_x_mm,
            max_x_mm,
            min_y_mm,
            max_y_mm,
            min_z_mm,
            max_z_mm,
        },
        notes,
        refusals,
        printer_only,
        printer_faults,
        seen_units,
        inches: modes.unit > 1.0,
    })
}
