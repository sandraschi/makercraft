//! Tool library for 2.5D CAM (E5): cutters, stock classes, and starting feeds and speeds.
//!
//! The numbers suggested here are rule-of-thumb starting values worked out from chip load,
//! not data from a tool maker or a machine. They are always returned with that said, and a
//! project can replace them with its own in `cam_tools.toml`.

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tool {
    pub id: String,
    pub name: String,
    pub diameter_mm: f64,
    pub flutes: u32,
    /// Length of the cutting edge; a cut deeper than this rubs the shank.
    pub flute_length_mm: f64,
}

/// A class of stock with the rule-of-thumb factors for it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stock {
    pub id: String,
    pub name: String,
    /// Chip load per tooth as a share of the tool diameter.
    pub chipload_per_dia: f64,
    /// Depth per pass as a share of the tool diameter.
    pub stepdown_per_dia: f64,
    pub rpm: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolLibrary {
    pub tools: Vec<Tool>,
    pub stock: Vec<Stock>,
    /// Where the entries came from: "built in" or the project file.
    pub sources: Vec<String>,
}

fn tool(id: &str, name: &str, d: f64, flutes: u32, flute: f64) -> Tool {
    Tool {
        id: id.to_string(),
        name: name.to_string(),
        diameter_mm: d,
        flutes,
        flute_length_mm: flute,
    }
}

fn stock(id: &str, name: &str, chip: f64, step: f64, rpm: u32) -> Stock {
    Stock {
        id: id.to_string(),
        name: name.to_string(),
        chipload_per_dia: chip,
        stepdown_per_dia: step,
        rpm,
    }
}

/// Common hobby cutters and stock classes.
#[must_use]
pub fn builtin() -> ToolLibrary {
    ToolLibrary {
        tools: vec![
            tool("em1", "1 mm end mill, 2 flutes", 1.0, 2, 4.0),
            tool("em2", "2 mm end mill, 2 flutes", 2.0, 2, 8.0),
            tool(
                "em3",
                "3.175 mm (1/8 in) end mill, 2 flutes",
                3.175,
                2,
                12.0,
            ),
            tool("em4", "4 mm end mill, 2 flutes", 4.0, 2, 15.0),
            tool("em6", "6 mm end mill, 2 flutes", 6.0, 2, 22.0),
            tool("em8", "8 mm end mill, 2 flutes", 8.0, 2, 25.0),
        ],
        stock: vec![
            stock("plywood", "Plywood and softwood", 0.015, 0.5, 16000),
            stock("hardwood", "Hardwood", 0.012, 0.4, 16000),
            stock("mdf", "MDF", 0.018, 0.5, 16000),
            stock("acrylic", "Cast acrylic", 0.012, 0.4, 14000),
            stock("aluminium", "Aluminium", 0.004, 0.1, 12000),
        ],
        sources: vec!["built in".to_string()],
    }
}

/// The built-in library with the project's `cam_tools.toml` on top: an entry with the same
/// id replaces the built-in one.
pub fn load(project_dir: &Path) -> Result<ToolLibrary, String> {
    let mut lib = builtin();
    let path = project_dir.join("cam_tools.toml");
    if !path.is_file() {
        return Ok(lib);
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let own: ToolLibrary = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    for t in own.tools {
        if !(t.diameter_mm > 0.0 && t.flutes > 0) {
            return Err(format!(
                "{}: tool '{}' needs a diameter and flutes above zero",
                path.display(),
                t.id
            ));
        }
        lib.tools.retain(|x| x.id != t.id);
        lib.tools.push(t);
    }
    for s in own.stock {
        lib.stock.retain(|x| x.id != s.id);
        lib.stock.push(s);
    }
    lib.sources.push(path.to_string_lossy().replace('\\', "/"));
    Ok(lib)
}

impl ToolLibrary {
    #[must_use]
    pub fn tool(&self, id: &str) -> Option<&Tool> {
        self.tools
            .iter()
            .find(|t| t.id.eq_ignore_ascii_case(id.trim()))
    }

    /// Stock class by id, or by a word of its name ("birch plywood" finds plywood).
    #[must_use]
    pub fn stock(&self, query: &str) -> Option<&Stock> {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return None;
        }
        self.stock
            .iter()
            .find(|s| s.id == q)
            .or_else(|| self.stock.iter().find(|s| q.contains(&s.id)))
            .or_else(|| {
                // Aluminum is aluminium.
                q.contains("aluminum")
                    .then(|| self.stock.iter().find(|s| s.id == "aluminium"))
                    .flatten()
            })
    }
}

/// Starting values for one tool in one stock class.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CutSuggestion {
    pub tool: String,
    pub stock: String,
    pub spindle_rpm: u32,
    pub feed_mm_min: f64,
    pub plunge_mm_min: f64,
    pub stepdown_mm: f64,
    pub assumptions: Vec<String>,
}

/// Feed = rpm x flutes x chip load, capped at the machine's feed limit.
#[must_use]
pub fn suggest(tool: &Tool, stock: &Stock, max_feed_mm_min: f64) -> CutSuggestion {
    let chip = stock.chipload_per_dia * tool.diameter_mm;
    let raw = f64::from(stock.rpm) * f64::from(tool.flutes) * chip;
    let feed = raw.min(max_feed_mm_min).max(30.0);
    let mut assumptions = vec![
        format!(
            "Rule of thumb: chip load {:.3} mm per tooth ({:.1} % of the tool diameter), {} rpm, {} flutes.",
            chip,
            stock.chipload_per_dia * 100.0,
            stock.rpm,
            tool.flutes
        ),
        "Starting values, not from the tool maker and not tested on this machine. Start slower, listen, and look at the chips.".to_string(),
    ];
    if raw > max_feed_mm_min {
        assumptions.push(format!(
            "Feed capped at the machine limit of {max_feed_mm_min:.0} mm/min; lower the spindle speed to keep the chip load."
        ));
    }
    CutSuggestion {
        tool: tool.id.clone(),
        stock: stock.id.clone(),
        spindle_rpm: stock.rpm,
        feed_mm_min: (feed / 10.0).round() * 10.0,
        plunge_mm_min: (feed / 3.0 / 10.0).round().max(3.0) * 10.0,
        stepdown_mm: ((stock.stepdown_per_dia * tool.diameter_mm) * 10.0).round() / 10.0,
        assumptions,
    }
}

/// The library, and a suggestion when a tool and stock are named.
#[must_use]
pub fn tools_json(
    project_dir: &str,
    tool_id: &str,
    stock_query: &str,
    max_feed: f64,
) -> serde_json::Value {
    let lib = if project_dir.trim().is_empty() {
        Ok(builtin())
    } else {
        load(Path::new(project_dir.trim()))
    };
    let lib = match lib {
        Ok(l) => l,
        Err(e) => return serde_json::json!({"ok": false, "errors": [e]}),
    };
    let mut out = serde_json::json!({
        "ok": true,
        "tools": lib.tools,
        "stock": lib.stock,
        "sources": lib.sources,
        "note": "A project can add or replace entries in cam_tools.toml ([[tools]] and [[stock]] tables).",
    });
    if !tool_id.trim().is_empty() || !stock_query.trim().is_empty() {
        match (lib.tool(tool_id), lib.stock(stock_query)) {
            (Some(t), Some(s)) => {
                let limit = if max_feed > 0.0 { max_feed } else { 6000.0 };
                out["suggestion"] = serde_json::to_value(suggest(t, s, limit)).unwrap_or_default();
            }
            (None, _) => {
                out["ok"] = false.into();
                out["errors"] = serde_json::json!([format!("no tool with id '{tool_id}'")]);
            }
            (_, None) => {
                out["ok"] = false.into();
                out["errors"] = serde_json::json!([format!("no stock class for '{stock_query}'")]);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestion_follows_the_chip_load_formula_and_says_it_is_a_rule_of_thumb() {
        let lib = builtin();
        let (t, s) = (lib.tool("em6"), lib.stock("birch plywood"));
        assert!(t.is_some() && s.is_some());
        if let (Some(t), Some(s)) = (t, s) {
            let c = suggest(t, s, 6000.0);
            // 16000 rpm x 2 flutes x (0.015 x 6 mm) = 2880 mm/min.
            assert!((c.feed_mm_min - 2880.0).abs() < 1e-9);
            assert!((c.plunge_mm_min - 960.0).abs() < 1e-9);
            assert!((c.stepdown_mm - 3.0).abs() < 1e-9);
            assert!(c
                .assumptions
                .iter()
                .any(|a| a.contains("not tested on this machine")));
            // A slow machine caps the feed and says so.
            let slow = suggest(t, s, 1500.0);
            assert!((slow.feed_mm_min - 1500.0).abs() < 1e-9);
            assert!(slow.assumptions.iter().any(|a| a.contains("capped")));
        }
    }

    #[test]
    fn a_project_file_adds_and_replaces_entries() {
        let dir = std::env::temp_dir().join(format!("mc_camtools_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let text = "[[tools]]\nid = \"em6\"\nname = \"6 mm single flute\"\ndiameter_mm = 6.0\nflutes = 1\nflute_length_mm = 20.0\n\n[[tools]]\nid = \"vb\"\nname = \"own cutter\"\ndiameter_mm = 5.0\nflutes = 3\nflute_length_mm = 10.0\n";
        assert!(std::fs::write(dir.join("cam_tools.toml"), text).is_ok());
        let lib = load(&dir);
        assert!(lib.is_ok(), "{lib:?}");
        let lib = lib.unwrap_or_default();
        assert_eq!(lib.tools.len(), builtin().tools.len() + 1);
        assert!(lib.tool("em6").is_some_and(|t| t.flutes == 1));
        assert!(lib.tool("VB").is_some());
        assert_eq!(lib.sources.len(), 2);

        assert!(std::fs::write(dir.join("cam_tools.toml"), "[[tools]]\nid = \"x\"\nname = \"x\"\ndiameter_mm = 0.0\nflutes = 2\nflute_length_mm = 1.0\n").is_ok());
        assert!(load(&dir).is_err_and(|e| e.contains("diameter")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tools_json_lists_the_library_and_reports_unknown_ids() {
        let all = tools_json("", "", "", 0.0);
        assert_eq!(all["ok"], true);
        assert!(all["tools"].as_array().is_some_and(|t| t.len() >= 6));
        assert!(all.get("suggestion").is_none());
        let hit = tools_json("", "em3", "mdf", 3000.0);
        assert!(hit["suggestion"]["feed_mm_min"]
            .as_f64()
            .is_some_and(|f| f > 0.0));
        assert_eq!(tools_json("", "nope", "mdf", 0.0)["ok"], false);
        assert_eq!(tools_json("", "em3", "granite", 0.0)["ok"], false);
    }
}
