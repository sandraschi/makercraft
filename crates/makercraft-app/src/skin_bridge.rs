//! Bridge to the shared craft-biz-ui skin engine, the one DevCraft uses.
//!
//! The app owns one [`SkinState`]; once per frame it publishes the active palette on the
//! egui context, so page modules can draw skin cards and skin-safe text colours without a
//! reference to the app.

use craft_biz_ui::skins::{self, SkinPalette, SkinState};
use eframe::egui;
use egui::Color32;

const PALETTE_KEY: &str = "makercraft_skin_palette";
const INK_KEY: &str = "makercraft_pack_ink";

/// Call once per frame, after `SkinState::apply_to_ctx`.
pub fn publish(ctx: &egui::Context, palette: SkinPalette) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(PALETTE_KEY), palette));
}

/// Text colours of the pack skin in use; `None` with a built-in skin.
pub fn publish_ink(ctx: &egui::Context, ink: Option<Ink>) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(INK_KEY), ink));
}

/// The palette published this frame (the default skin before the first frame).
pub fn palette(ctx: &egui::Context) -> SkinPalette {
    ctx.data(|d| d.get_temp::<SkinPalette>(egui::Id::unique(PALETTE_KEY)))
        .unwrap_or_else(|| SkinState::default().palette())
}

/// Text colours that stay readable on the active skin. Dark skins take the skin's own
/// accents; light skins take fixed dark shades, because a bright accent on a white card
/// fails contrast.
#[derive(Clone)]
pub struct Ink {
    pub heading: Color32,
    pub muted: Color32,
    pub ok: Color32,
    pub warn: Color32,
    pub danger: Color32,
}

pub fn ink(ctx: &egui::Context) -> Ink {
    let own = ctx.data(|d| d.get_temp::<Option<Ink>>(egui::Id::unique(INK_KEY)));
    if let Some(own) = own.flatten() {
        return own;
    }
    let p = palette(ctx);
    if p.is_light {
        Ink {
            heading: Color32::from_rgb(16, 86, 184),
            muted: p.text_secondary,
            ok: Color32::from_rgb(14, 116, 52),
            warn: Color32::from_rgb(146, 84, 0),
            danger: Color32::from_rgb(186, 28, 28),
        }
    } else {
        Ink {
            heading: p.accent_a,
            muted: p.text_secondary,
            ok: p.accent_ok,
            warn: Color32::from_rgb(255, 205, 105),
            danger: Color32::from_rgb(255, 125, 125),
        }
    }
}

/// A skin card (shadow, glow or bracket decor as the skin says) with its border in `accent`.
pub fn accent_card(ui: &mut egui::Ui, accent: Color32, add_contents: impl FnOnce(&mut egui::Ui)) {
    let mut p = palette(ui.ctx());
    p.card_border = accent;
    skins::skin_card(ui, &p, add_contents);
}
