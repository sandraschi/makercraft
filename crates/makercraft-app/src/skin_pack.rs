//! Skins from packs (E13): read a `skin.toml`, refuse one that is hard to read, turn it into
//! the palette the shared skin engine draws with, and remember the choice.

use craft_biz_ui::skins::{CardDecorStyle, SkinPalette};
use eframe::egui::{self, Color32};
use makercraft_core::catalog_kinds::{parse_hex, parse_skin, skin_pairs, Skin};
use makercraft_core::{dispatch, Command};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::skin_bridge::Ink;

/// Which skin of which pack. `dir` is the project folder the pack came from, empty for
/// built-in and user packs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkinChoice {
    pub pack: String,
    pub file: String,
    #[serde(default)]
    pub dir: String,
}

/// A skin ready to draw with.
#[derive(Clone)]
pub struct PackSkin {
    pub choice: SkinChoice,
    pub skin: Skin,
    pub ink: Ink,
    palette: SkinPalette,
}

impl PackSkin {
    pub fn palette(&self, decor: CardDecorStyle) -> SkinPalette {
        SkinPalette {
            decor,
            ..self.palette
        }
    }
}

fn mix(a: Color32, b: Color32, share: f32) -> Color32 {
    let m = |x: u8, y: u8| (f32::from(x) * share + f32::from(y) * (1.0 - share)).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Text colours of a skin that are too close to their background, as `text on ground`.
pub fn unreadable(skin: &Skin) -> Vec<String> {
    skin_pairs(skin)
        .iter()
        .filter(|p| !p.passes)
        .map(|p| match p.ratio {
            Some(r) => format!("{} / {} ({r:.1}:1)", p.text, p.on),
            None => format!("{} / {}", p.text, p.on),
        })
        .collect()
}

/// Build a skin from the text of its file. A skin with unreadable text is refused.
pub fn from_text(choice: SkinChoice, text: &str) -> Result<PackSkin, String> {
    let skin = parse_skin(text)?;
    let failing = unreadable(&skin);
    if !failing.is_empty() {
        return Err(failing.join(", "));
    }
    let colour = |hex: &str| {
        parse_hex(hex)
            .map(|[r, g, b]| Color32::from_rgb(r, g, b))
            .ok_or_else(|| format!("{hex:?} is not a colour"))
    };
    let c = &skin.colours;
    let (panel, text_colour, muted) = (colour(&c.panel)?, colour(&c.text)?, colour(&c.text_muted)?);
    let (accent, ok, warn) = (colour(&c.accent)?, colour(&c.ok)?, colour(&c.warn)?);
    let palette = SkinPalette {
        is_light: skin.light,
        canvas: colour(&c.background)?,
        chassis: panel,
        card_fill: panel,
        card_border: mix(muted, panel, 0.45),
        text_primary: text_colour,
        text_secondary: muted,
        accent_a: accent,
        accent_b: accent,
        accent_ok: ok,
        accent_warn: warn,
        decor: CardDecorStyle::Clean,
    };
    let ink = Ink {
        heading: accent,
        muted,
        ok,
        warn,
        danger: colour(&c.danger)?,
    };
    Ok(PackSkin {
        choice,
        skin,
        ink,
        palette,
    })
}

/// Read a skin through the pack reader.
pub fn load(choice: &SkinChoice) -> Result<PackSkin, String> {
    let answer = dispatch(Command::PackRead {
        kind: "skin".to_string(),
        id: choice.pack.clone(),
        file: choice.file.clone(),
        dir: choice.dir.clone(),
    });
    match answer["content"].as_str() {
        Some(text) => from_text(choice.clone(), text),
        None => Err(answer["error"].as_str().unwrap_or("").to_string()),
    }
}

/// Every skin of the built-in and user packs, with its name.
pub fn available() -> Vec<(SkinChoice, String)> {
    let answer = dispatch(Command::CatalogList {
        dir: String::new(),
        kind: "skin".to_string(),
        pack: String::new(),
        tag: String::new(),
        level: String::new(),
    });
    answer["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["entry"] == "skin")
        .map(|e| {
            let text = |key: &str| e[key].as_str().unwrap_or("").to_string();
            let choice = SkinChoice {
                pack: text("pack"),
                file: text("file"),
                dir: String::new(),
            };
            (choice, text("title"))
        })
        .collect()
}

/// Put the skin's colours on the widgets. The shared engine does this only for its own skins.
pub fn apply(ctx: &egui::Context, p: &SkinPalette) {
    let mut v = if p.is_light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    let line = |width: f32, colour: Color32| egui::Stroke::new(width, colour);
    v.panel_fill = p.canvas;
    v.window_fill = p.chassis;
    v.faint_bg_color = p.chassis;
    v.extreme_bg_color = p.canvas;
    v.override_text_color = Some(p.text_primary);
    v.weak_text_color = Some(p.text_secondary);
    v.hyperlink_color = p.accent_a;
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.bg_fill = p.card_fill;
        w.weak_bg_fill = p.card_fill;
        w.fg_stroke = line(1.0, p.text_primary);
        w.bg_stroke = line(1.0, p.card_border);
    }
    v.widgets.hovered.bg_stroke = line(1.4, p.accent_a);
    v.widgets.active.bg_stroke = line(1.6, p.accent_a);
    // Selected rows keep the normal text colour, so the tint stays faint.
    v.selection.bg_fill = mix(p.accent_a, p.canvas, 0.18);
    v.selection.stroke = line(1.4, p.accent_a);
    ctx.set_visuals(v);
}

/// Where the choice is kept, next to the other app settings.
pub fn choice_path() -> PathBuf {
    makercraft_core::bench::BenchConfig::default_path().with_file_name("skin_pack.json")
}

pub fn read_choice(path: &Path) -> Option<SkinChoice> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// Remember a choice; `None` goes back to the built-in skins.
pub fn write_choice(path: &Path, choice: Option<&SkinChoice>) -> Result<(), String> {
    match choice {
        Some(choice) => {
            let text = serde_json::to_string_pretty(choice).map_err(|e| e.to_string())?;
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            std::fs::write(path, text).map_err(|e| e.to_string())
        }
        None if path.is_file() => std::fs::remove_file(path).map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

/// A sample drawn in the skin's own colours.
pub fn preview(ui: &mut egui::Ui, skin: &PackSkin) {
    let p = &skin.palette;
    egui::Frame::new()
        .fill(p.canvas)
        .stroke(egui::Stroke::new(1.0, p.card_border))
        .inner_margin(10.0)
        .show(ui, |ui| {
            egui::Frame::new()
                .fill(p.card_fill)
                .stroke(egui::Stroke::new(1.0, p.card_border))
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.colored_label(p.accent_a, &skin.skin.name);
                    for (colour, name) in [
                        (p.text_primary, "text"),
                        (p.text_secondary, "text_muted"),
                        (skin.ink.ok, "ok"),
                        (skin.ink.warn, "warn"),
                        (skin.ink.danger, "danger"),
                    ] {
                        ui.colored_label(colour, name);
                    }
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_skin_loads_and_changes_the_widgets() {
        let skins = available();
        let Some((choice, _)) = skins.iter().find(|(c, _)| c.pack == "paper-and-ink") else {
            unreachable!("no shipped skin in {skins:?}");
        };
        let loaded = load(choice);
        assert!(loaded.is_ok(), "{:?}", loaded.as_ref().err());
        let Ok(skin) = loaded else { return };
        let p = skin.palette(CardDecorStyle::DropShadow);
        assert!(p.is_light);
        assert_eq!(p.canvas, Color32::from_rgb(255, 255, 255));
        assert_eq!(p.decor, CardDecorStyle::DropShadow);
        let ctx = egui::Context::default();
        apply(&ctx, &p);
        let visuals = ctx.global_style().visuals.clone();
        assert_eq!(visuals.panel_fill, p.canvas);
        assert_eq!(visuals.override_text_color, Some(p.text_primary));
    }

    #[test]
    fn a_skin_nobody_can_read_is_refused() {
        let text = "name = \"Fog\"\nlight = true\n[colours]\nbackground = \"#ffffff\"\npanel = \"#f3f4f6\"\ntext = \"#111827\"\ntext_muted = \"#d0d0d0\"\naccent = \"#1056b8\"\nok = \"#0e7434\"\nwarn = \"#925400\"\ndanger = \"#ba1c1c\"\n";
        let answer = from_text(SkinChoice::default(), text);
        assert!(answer.is_err_and(|e| e.contains("text_muted") && !e.contains("danger")));
    }

    #[test]
    fn the_choice_is_remembered_and_forgotten() {
        let path = std::env::temp_dir().join(format!("mc_skinpack_{}.json", std::process::id()));
        let choice = SkinChoice {
            pack: "p".to_string(),
            file: "skin.toml".to_string(),
            dir: String::new(),
        };
        assert_eq!(write_choice(&path, Some(&choice)), Ok(()));
        assert_eq!(read_choice(&path), Some(choice));
        assert_eq!(write_choice(&path, None), Ok(()));
        assert_eq!(read_choice(&path), None);
        assert_eq!(write_choice(&path, None), Ok(()));
    }
}
