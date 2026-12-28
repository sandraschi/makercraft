//! What the pages draw and say about the loaded program, worked out once per program.
//!
//! The pages are drawn many times a second, and a sliced plate has more than a million lines.

use super::page_gcode::TextKey;
use makercraft_core::{
    estimate_filament, FilamentEstimate, FilamentMaterial, MakerEngine, ParsedToolpath,
    ToolpathSegment,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// More lines than this make turning the picture slow.
const MAX_DRAWN: usize = 100_000;

/// The path as it is drawn.
#[derive(Default)]
pub(crate) struct Drawn {
    pub path: Option<ParsedToolpath>,
    /// Every how many layers one is drawn; 1 draws all of them.
    pub nth: usize,
}

#[derive(Default)]
pub(crate) struct PathCache {
    path: Option<(TextKey, Arc<Drawn>)>,
    filament: Option<(TextKey, FilamentMaterial, FilamentEstimate)>,
}

impl PathCache {
    pub(crate) fn path(&mut self, gcode: &str) -> Arc<Drawn> {
        let key = TextKey::of(gcode);
        if let Some((known, drawn)) = &self.path {
            if *known == key {
                return drawn.clone();
            }
        }
        let drawn = Arc::new(match MakerEngine::preview_segments(gcode) {
            Ok(path) => thin(path, MAX_DRAWN),
            Err(_) => Drawn::default(),
        });
        self.path = Some((key, drawn.clone()));
        drawn
    }

    pub(crate) fn filament(&mut self, gcode: &str, material: FilamentMaterial) -> FilamentEstimate {
        let key = TextKey::of(gcode);
        if let Some((known, of, estimate)) = &self.filament {
            if *known == key && *of == material {
                return estimate.clone();
            }
        }
        let estimate = estimate_filament(gcode, material);
        self.filament = Some((key, material, estimate.clone()));
        estimate
    }
}

/// Leaves out whole layers, evenly, until the rest can be drawn quickly. Part of a layer would look
/// like a fault in the file.
fn thin(mut path: ParsedToolpath, most: usize) -> Drawn {
    if path.segments.len() <= most {
        return Drawn {
            path: Some(path),
            nth: 1,
        };
    }
    path.segments = join_arcs(path.segments);
    let height = |s: &ToolpathSegment| (s.to_z_mm * 1000.0).round() as i64;
    let mut heights: BTreeMap<i64, usize> = BTreeMap::new();
    for s in &path.segments {
        *heights.entry(height(s)).or_default() += 1;
    }
    // Between two parts the nozzle lifts a little. Those heights hold a few moves and no layer.
    let few = path.segments.len() / heights.len().max(1) / 10;
    let layers: Vec<i64> = heights
        .iter()
        .filter(|(_, n)| **n > few)
        .map(|(h, _)| *h)
        .collect();
    let nth = path.segments.len().div_ceil(most).max(1);
    let kept: BTreeSet<i64> = layers.into_iter().step_by(nth).collect();
    path.segments.retain(|s| kept.contains(&height(s)));
    path.segments.shrink_to_fit();
    Drawn {
        path: Some(path),
        nth,
    }
}

/// An arc is stored as many short pieces of one line. Pieces under a millimetre become one.
fn join_arcs(pieces: Vec<ToolpathSegment>) -> Vec<ToolpathSegment> {
    let mut out: Vec<ToolpathSegment> = Vec::new();
    for s in pieces {
        match out.last_mut() {
            Some(last)
                if last.line_no == s.line_no
                    && (last.to_x_mm - last.from_x_mm).hypot(last.to_y_mm - last.from_y_mm)
                        < 1.0 =>
            {
                last.to_x_mm = s.to_x_mm;
                last.to_y_mm = s.to_y_mm;
                last.to_z_mm = s.to_z_mm;
            }
            _ => out.push(s),
        }
    }
    out
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn a_large_file_is_thinned_by_whole_layers() {
        let mut gcode = String::from("G21\nG90\n");
        for layer in 1..=100 {
            gcode.push_str(&format!("G0 Z{layer}\n"));
            for x in 0..10 {
                gcode.push_str(&format!("G1 X{x} Y{layer}\n"));
            }
        }
        let all = MakerEngine::preview_segments(&gcode).expect("readable");
        assert_eq!(thin(all.clone(), 5000).nth, 1);
        let drawn = thin(all.clone(), 300);
        let path = drawn.path.expect("a path");
        assert_eq!(drawn.nth, 4);
        assert_eq!(path.segments.len(), all.segments.len() / 4);
        let first: Vec<_> = path.segments.iter().filter(|s| s.to_z_mm == 1.0).collect();
        assert_eq!(first.len(), 11, "a drawn layer is complete");
        assert_eq!(path.max_z_mm, all.max_z_mm);
    }

    #[test]
    fn hops_are_no_layers_and_small_arcs_become_few_pieces() {
        let mut gcode = String::from("G21\nG90\n");
        for layer in 1..=20 {
            gcode.push_str(&format!("G0 Z{layer}\n"));
            for x in 0..40 {
                gcode.push_str(&format!("G1 X{x} Y{layer}\n"));
            }
            gcode.push_str(&format!("G0 Z{layer}.4\nG2 X40 Y{layer} I0.5 J0\n"));
        }
        let all = MakerEngine::preview_segments(&gcode).expect("readable");
        let path = thin(all, 500).path.expect("a path");
        assert!(!path.segments.is_empty());
        assert!(path.segments.iter().all(|s| s.to_z_mm.fract() == 0.0));
        let arc = MakerEngine::preview_segments("G1 X10 F500\nG2 X12 I1 J0").expect("readable");
        let joined = join_arcs(arc.segments);
        assert!((2..=5).contains(&joined.len()), "{}", joined.len());
        assert!(joined
            .last()
            .is_some_and(|s| (s.to_x_mm - 12.0).abs() < 1e-9));
    }

    #[test]
    fn a_new_program_replaces_the_kept_one() {
        let mut cache = PathCache::default();
        let program = String::from("G1 X5");
        let one = cache.path(&program);
        assert!(Arc::ptr_eq(&one, &cache.path(&program)), "read only once");
        let two = cache.path("G1 X5\nG1 X9");
        assert_eq!(two.path.as_ref().map(|p| p.segments.len()), Some(2));
        assert!(cache.path("not a program").path.is_none());
    }
}
