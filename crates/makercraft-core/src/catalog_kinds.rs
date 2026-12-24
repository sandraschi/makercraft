//! Typed content of the catalog pack kinds (E13): the links of a `reference` pack, the
//! procedure of a `workflow` pack, the palette of a `skin` pack, the sections of a cookbook.
//! Unknown fields are refused, the same as in a pack manifest.

use crate::packs::{check_size, MAX_MANIFEST_BYTES};
use crate::workflows::{WorkflowDef, WorkflowStep};
use serde::{Deserialize, Serialize};

/// File of a `reference` pack that holds its links.
pub const LINKS_FILE: &str = "links.toml";
/// File of a `workflow` pack that holds its procedure.
pub const WORKFLOW_FILE: &str = "workflow.toml";
/// File of a `skin` pack that holds its palette.
pub const SKIN_FILE: &str = "skin.toml";
/// File of a `cookbook` pack that holds the cookbook.
pub const COOKBOOK_FILE: &str = "cookbook.md";
/// Sections every cookbook has, as headings.
pub const COOKBOOK_SECTIONS: &[&str] = &[
    "What you end up with",
    "Skills",
    "Equipment",
    "Steps",
    "Cost and time",
    "Pitfalls",
    "Starter build",
];
/// Lowest contrast between a text colour and a background in a skin (WCAG AA for body text).
pub const MIN_CONTRAST: f64 = 4.5;

/// One curated external link. Links only, no copied text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RefLink {
    pub url: String,
    pub title: String,
    /// What the link is good for.
    #[serde(default)]
    pub good_for: String,
    /// Licence of what is linked, when known.
    #[serde(default)]
    pub licence: String,
    /// Date the link was last opened and found alive, like 2026-12-24.
    #[serde(default)]
    pub checked: String,
    /// A dead link is marked, not deleted.
    #[serde(default)]
    pub dead: bool,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLinks {
    #[serde(default)]
    link: Vec<RefLink>,
}

fn sized_toml<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, String> {
    check_size(text.len(), MAX_MANIFEST_BYTES).map_err(|e| e.to_string())?;
    toml::from_str(text).map_err(|e| e.to_string())
}

/// Parse `links.toml`: `[[link]]` tables.
pub fn parse_links(text: &str) -> Result<Vec<RefLink>, String> {
    let raw: RawLinks = sized_toml(text)?;
    for link in &raw.link {
        if link.title.trim().is_empty() {
            return Err(format!("link {:?} has no title", link.url));
        }
    }
    Ok(raw.link)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawStep {
    tool: String,
    description: String,
    #[serde(default)]
    requires_confirm: bool,
    #[serde(default = "yes")]
    stop_on_error: bool,
}

fn yes() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawWorkflow {
    id: String,
    title: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    steps: Vec<RawStep>,
}

/// Parse `workflow.toml` into the same shape the built-in workflows have. Steps are numbered
/// in file order. A workflow is a plan to read and follow; nothing in it is executed here.
pub fn parse_workflow(text: &str) -> Result<WorkflowDef, String> {
    let raw: RawWorkflow = sized_toml(text)?;
    let id_ok = !raw.id.is_empty()
        && raw.id.len() <= 64
        && raw
            .id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if !id_ok {
        return Err(format!(
            "bad workflow id {:?}: use a-z, 0-9 and '_'",
            raw.id
        ));
    }
    if raw.title.trim().is_empty() {
        return Err("workflow has no title".to_string());
    }
    if raw.steps.is_empty() {
        return Err("workflow has no steps".to_string());
    }
    let mut steps = Vec::with_capacity(raw.steps.len());
    for (i, s) in raw.steps.into_iter().enumerate() {
        let tool_ok = !s.tool.is_empty()
            && s.tool
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.');
        if !tool_ok {
            return Err(format!("step {}: bad tool name {:?}", i + 1, s.tool));
        }
        steps.push(WorkflowStep {
            step: i + 1,
            tool: s.tool,
            description: s.description,
            requires_confirm: s.requires_confirm,
            stop_on_error: s.stop_on_error,
        });
    }
    Ok(WorkflowDef {
        id: raw.id,
        title: raw.title.trim().to_string(),
        summary: raw.summary,
        steps,
    })
}

/// Colours of a skin, each `#rrggbb`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkinColours {
    pub background: String,
    pub panel: String,
    pub text: String,
    pub text_muted: String,
    pub accent: String,
    pub ok: String,
    pub warn: String,
    pub danger: String,
}

/// A theme as data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Skin {
    pub name: String,
    #[serde(default)]
    pub light: bool,
    /// `compact`, `normal` or `bench` (large targets for a touch screen or dirty hands).
    #[serde(default)]
    pub density: String,
    pub colours: SkinColours,
}

/// Parse `skin.toml`.
pub fn parse_skin(text: &str) -> Result<Skin, String> {
    let skin: Skin = sized_toml(text)?;
    if skin.name.trim().is_empty() {
        return Err("skin has no name".to_string());
    }
    if !matches!(skin.density.as_str(), "" | "compact" | "normal" | "bench") {
        return Err(format!(
            "density {:?} is not one of compact, normal, bench",
            skin.density
        ));
    }
    Ok(skin)
}

/// `#rrggbb` as red, green, blue.
#[must_use]
pub fn parse_hex(text: &str) -> Option<[u8; 3]> {
    let hex = text.trim().strip_prefix('#')?;
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }
    let part = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some([part(0)?, part(2)?, part(4)?])
}

fn luminance(rgb: [u8; 3]) -> f64 {
    let channel = |v: u8| {
        let c = f64::from(v) / 255.0;
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(rgb[0]) + 0.7152 * channel(rgb[1]) + 0.0722 * channel(rgb[2])
}

/// WCAG contrast ratio of two colours, from 1 (the same) to 21 (black on white).
#[must_use]
pub fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// One text colour on one background of a skin.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SkinPair {
    pub text: &'static str,
    pub on: &'static str,
    /// `None` when one of the two colours is not `#rrggbb`.
    pub ratio: Option<f64>,
    pub passes: bool,
}

/// Contrast of every text colour of a skin on both of its backgrounds.
#[must_use]
pub fn skin_pairs(skin: &Skin) -> Vec<SkinPair> {
    let c = &skin.colours;
    let texts = [
        ("text", &c.text),
        ("text_muted", &c.text_muted),
        ("accent", &c.accent),
        ("ok", &c.ok),
        ("warn", &c.warn),
        ("danger", &c.danger),
    ];
    let grounds = [("background", &c.background), ("panel", &c.panel)];
    let mut out = Vec::with_capacity(texts.len() * grounds.len());
    for (text, text_hex) in texts {
        for (on, on_hex) in grounds {
            let ratio = parse_hex(text_hex)
                .zip(parse_hex(on_hex))
                .map(|(a, b)| (contrast(a, b) * 100.0).round() / 100.0);
            out.push(SkinPair {
                text,
                on,
                ratio,
                passes: ratio.is_some_and(|r| r >= MIN_CONTRAST),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_parse_and_unknown_fields_are_refused() {
        let ok = parse_links(
            "[[link]]\nurl = \"https://example.org\"\ntitle = \"Example\"\ngood_for = \"x\"\nchecked = \"2026-12-24\"\n",
        );
        assert!(ok.is_ok_and(|l| l.len() == 1 && !l[0].dead && l[0].licence.is_empty()));
        assert!(parse_links("[[link]]\nurl = \"u\"\ntitle = \"t\"\nrun = \"rm\"\n").is_err());
        assert!(parse_links("[[link]]\nurl = \"u\"\ntitle = \" \"\n").is_err());
        assert!(parse_links("").is_ok_and(|l| l.is_empty()));
    }

    #[test]
    fn a_workflow_numbers_its_steps_and_stops_on_error_by_default() {
        let wf = parse_workflow(
            "id = \"a_b\"\ntitle = \"T\"\n[[steps]]\ntool = \"laser_job\"\ndescription = \"plan\"\n[[steps]]\ntool = \"laser_job\"\ndescription = \"write\"\nrequires_confirm = true\n",
        );
        assert!(wf.as_ref().is_ok_and(|w| w.steps.len() == 2
            && w.steps[1].step == 2
            && w.steps[1].requires_confirm
            && w.steps[0].stop_on_error));
        assert!(parse_workflow("id = \"Bad Id\"\ntitle = \"T\"\n").is_err());
        assert!(
            parse_workflow("id = \"a\"\ntitle = \"T\"\n").is_err_and(|e| e.contains("no steps"))
        );
        assert!(parse_workflow(
            "id = \"a\"\ntitle = \"T\"\n[[steps]]\ntool = \"rm -rf\"\ndescription = \"x\"\n"
        )
        .is_err_and(|e| e.contains("bad tool name")));
    }

    #[test]
    fn contrast_is_the_wcag_ratio() {
        assert!((contrast([0, 0, 0], [255, 255, 255]) - 21.0).abs() < 1e-9);
        assert!((contrast([255, 255, 255], [255, 255, 255]) - 1.0).abs() < 1e-9);
        // The grey #767676 on white is the well-known edge of AA: about 4.54.
        assert!((contrast([0x76, 0x76, 0x76], [255, 255, 255]) - 4.54).abs() < 0.01);
        assert_eq!(parse_hex("#1a2B3c"), Some([0x1a, 0x2b, 0x3c]));
        assert_eq!(parse_hex("1a2b3c"), None);
        assert_eq!(parse_hex("#12345"), None);
    }

    #[test]
    fn light_grey_on_white_fails_a_skin() {
        let text = "name = \"Pale\"\nlight = true\n[colours]\nbackground = \"#ffffff\"\npanel = \"#f4f4f4\"\ntext = \"#111111\"\ntext_muted = \"#b0b0b0\"\naccent = \"#0b57d0\"\nok = \"#0e7434\"\nwarn = \"#925400\"\ndanger = \"#ba1c1c\"\n";
        let skin = parse_skin(text);
        assert!(skin.is_ok(), "{skin:?}");
        let pairs = skin.map(|s| skin_pairs(&s)).unwrap_or_default();
        assert_eq!(pairs.len(), 12);
        let failing: Vec<&str> = pairs.iter().filter(|p| !p.passes).map(|p| p.text).collect();
        assert_eq!(failing, vec!["text_muted", "text_muted"]);
        assert!(parse_skin(&text.replace("light = true", "density = \"huge\"")).is_err());
        let broken = parse_skin(&text.replace("#111111", "black"));
        assert!(broken.is_ok_and(|s| skin_pairs(&s)
            .iter()
            .any(|p| p.text == "text" && p.ratio.is_none() && !p.passes)));
    }
}
