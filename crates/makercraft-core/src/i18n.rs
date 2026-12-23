//! MakerCraft interface translations over upstream `craft-i18n`
//! (`storytold/craft-libs`, pinned rev `249a41bd9306a1b34330ac94e596a1a8b881378a`).
//!
//! Replaces the retired compile-time `enum I18nKey` model per `CRAFT_I18N_STANDARD`:
//! - Embedded TSV catalogs (`i18n/*.tsv`) with stable `@id` keys.
//! - Mandatory `en-XA` (pseudo-Latin) and `ar-XB` (pseudo-RTL) catalogs embedded for QA.
//! - Real German umlauts (no ASCII transliteration).
//! - Only complete locales whose scripts render with shipped fonts are offered in the picker.
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unimplemented)]
#![deny(clippy::todo)]

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{
    atomic::{AtomicU8, Ordering},
    LazyLock,
};

/// Embedded locale identifiers (offered locales + mandatory pseudo-locales).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Lang {
    #[default]
    En,
    De,
    EnXa,
    ArXb,
}

impl Lang {
    /// Locales offered in the user-facing language picker (font-verified & 100% complete).
    pub const OFFERED: [Self; 2] = [Self::En, Self::De];

    /// All embedded locales including mandatory QA pseudo-locales.
    pub const ALL_EMBEDDED: [Self; 4] = [Self::En, Self::De, Self::EnXa, Self::ArXb];

    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::De => "de",
            Self::EnXa => "en-xa",
            Self::ArXb => "ar-xb",
        }
    }

    /// Display name from `@id language.name` (never hardcoded).
    #[must_use]
    pub fn display_name(self) -> String {
        t(self, "language.name")
    }

    #[must_use]
    pub fn from_code(code: &str) -> Self {
        let trimmed = code.trim();
        if trimmed.eq_ignore_ascii_case("en-xa") {
            return Self::EnXa;
        }
        if trimmed.eq_ignore_ascii_case("ar-xb") {
            return Self::ArXb;
        }
        let base = trimmed
            .split(['-', '_'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        match base.as_str() {
            "de" => Self::De,
            _ => Self::En,
        }
    }

    fn to_craft(self) -> craft_i18n::Lang {
        ENGINE
            .from_code(self.code())
            .unwrap_or(craft_i18n::Lang::EN)
    }
}

const EN_TSV: &str = include_str!("../i18n/en.tsv");
const EN_XA_TSV: &str = include_str!("../i18n/en-XA.tsv");
const AR_XB_TSV: &str = include_str!("../i18n/ar-XB.tsv");

static EMBEDDED: &craft_i18n::Embedded = &[
    ("de", "", include_str!("../i18n/de.tsv")),
    ("ar-xb", "", AR_XB_TSV),
];

fn parse_id_tsv(raw: &'static str) -> BTreeMap<&'static str, &'static str> {
    let mut map = BTreeMap::new();
    for line in raw.lines() {
        let mut parts = line.splitn(3, '\t');
        if let (Some("@id"), Some(id), Some(val)) = (parts.next(), parts.next(), parts.next()) {
            map.insert(id, val);
        }
    }
    map
}

/// English `@id` source table parsed once from `i18n/en.tsv` (`craft-i18n` treats `Lang::EN` as
/// pass-through so we resolve `@id` keys for English and fallback directly from `en.tsv`).
static EN_IDS: LazyLock<BTreeMap<&'static str, &'static str>> =
    LazyLock::new(|| parse_id_tsv(EN_TSV));
static EN_XA_IDS: LazyLock<BTreeMap<&'static str, &'static str>> =
    LazyLock::new(|| parse_id_tsv(EN_XA_TSV));
static AR_XB_IDS: LazyLock<BTreeMap<&'static str, &'static str>> =
    LazyLock::new(|| parse_id_tsv(AR_XB_TSV));

static ENGINE: LazyLock<craft_i18n::I18n> = LazyLock::new(|| {
    let offered: Vec<&str> = Lang::OFFERED.iter().map(|l| l.code()).collect();
    let (i18n, problems) = craft_i18n::I18n::new(EMBEDDED, &offered);
    for p in &problems {
        eprintln!("translation catalog: {p}");
    }
    i18n
});

/// Warm the catalogs at startup so the first frame does not pay for parsing.
pub fn init() {
    LazyLock::force(&EN_IDS);
    LazyLock::force(&EN_XA_IDS);
    LazyLock::force(&AR_XB_IDS);
    LazyLock::force(&ENGINE);
}

/// Stable `@id` lookup. Never fails: falls back to `i18n/en.tsv`, then `id`.
#[must_use]
pub fn t(lang: Lang, id: &str) -> String {
    match lang {
        Lang::En => EN_IDS.get(id).copied().unwrap_or(id).to_string(),
        Lang::EnXa => EN_XA_IDS
            .get(id)
            .or_else(|| EN_IDS.get(id))
            .copied()
            .unwrap_or(id)
            .to_string(),
        Lang::ArXb => AR_XB_IDS
            .get(id)
            .or_else(|| EN_IDS.get(id))
            .copied()
            .unwrap_or(id)
            .to_string(),
        Lang::De => ENGINE
            .get(lang.to_craft(), "@id", id)
            .or_else(|| EN_IDS.get(id).copied())
            .unwrap_or(id)
            .to_string(),
    }
}

/// Lookup with explicit context.
#[must_use]
pub fn tc(lang: Lang, context: &str, key: &str) -> String {
    ENGINE.tc(lang.to_craft(), context, key).to_string()
}

/// CLDR plural lookup.
#[must_use]
pub fn trn(lang: Lang, one: &str, other: &str, n: i64) -> String {
    let count = u64::try_from(n.max(0)).unwrap_or(0);
    ENGINE.trn(lang.to_craft(), count, one, other)
}

/// Fill `{name}` placeholders in one pass.
#[must_use]
pub fn fmt(template: &str, args: &[(&str, &str)]) -> String {
    craft_i18n::fmt(template, args)
}

/// Offered locales for the language picker.
#[must_use]
pub fn offered() -> &'static [Lang] {
    &Lang::OFFERED
}

/// Every problem reported by `craft-i18n` across all embedded catalogs.
#[must_use]
pub fn check_all() -> Vec<String> {
    ENGINE.check_all()
}

static ACTIVE: AtomicU8 = AtomicU8::new(0);

/// Stamp the active locale for this frame.
pub fn set_active(lang: Lang) {
    let code = match lang {
        Lang::En => 0,
        Lang::De => 1,
        Lang::EnXa => 2,
        Lang::ArXb => 3,
    };
    ACTIVE.store(code, Ordering::Relaxed);
}

/// Active locale stamped for the current frame.
#[must_use]
pub fn active() -> Lang {
    match ACTIVE.load(Ordering::Relaxed) {
        1 => Lang::De,
        2 => Lang::EnXa,
        3 => Lang::ArXb,
        _ => Lang::En,
    }
}

/// Shorthand lookup using the frame-active locale.
#[must_use]
pub fn tr(id: &str) -> String {
    t(active(), id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogs_pass_craft_i18n_check_all() {
        init();
        let problems = check_all();
        assert!(
            problems.is_empty(),
            "i18n catalog problems:\n{}",
            problems.join("\n")
        );
    }

    #[test]
    fn german_uses_real_umlauts_and_pseudo_locales_exist() {
        assert_eq!(t(Lang::En, "menu.insert"), "Insert");
        assert_eq!(t(Lang::De, "menu.insert"), "Einfügen");
        assert_eq!(t(Lang::De, "menu.modify"), "Ändern");
        assert_eq!(t(Lang::De, "tab.dashboard"), "Übersicht");
        assert_eq!(
            t(Lang::De, "ui.zoom_in"),
            "Oberfläche vergrößern (Strg+Mausrad)"
        );
        assert!(t(Lang::EnXa, "menu.file").contains("Fîlë"));
        assert!(t(Lang::ArXb, "menu.file").contains("eliF"));
    }

    fn ids_of(raw: &'static str) -> Vec<&'static str> {
        parse_id_tsv(raw).into_keys().collect()
    }

    #[test]
    fn every_catalog_has_the_same_ids() {
        let en = ids_of(EN_TSV);
        assert_eq!(en, ids_of(include_str!("../i18n/de.tsv")), "de.tsv");
        assert_eq!(en, ids_of(EN_XA_TSV), "en-XA.tsv");
        assert_eq!(en, ids_of(AR_XB_TSV), "ar-XB.tsv");
    }

    #[test]
    fn new_project_choices_have_rows_matching_their_labels() {
        use crate::project_new::{
            APPENDAGE_ENDS, AUDIO, BOARDS, CASES, DECORATIONS, DISPLAYS, DRIVES, MASTS, POWER,
            ROBOTS,
        };
        let groups = [
            ("board", BOARDS),
            ("case", CASES),
            ("power", POWER),
            ("display", DISPLAYS),
            ("audio", AUDIO),
            ("drive", DRIVES),
            ("mast", MASTS),
            ("robot", ROBOTS),
            ("end", APPENDAGE_ENDS),
            ("deco", DECORATIONS),
        ];
        for (group, list) in groups {
            for c in list {
                let key = format!("np.{group}.{}", c.id);
                assert_eq!(t(Lang::En, &key), c.label, "en row {key}");
                assert_ne!(t(Lang::De, &key), key, "de row {key}");
            }
        }
        assert_eq!(t(Lang::De, "np.limits.title"), "Größe und Gewicht");
        assert_eq!(
            fmt(&t(Lang::De, "np.err.legs"), &[("max", "12")]),
            "Ein Roboter auf Beinen braucht 1 bis 12 Beine."
        );
        assert_eq!(
            fmt(
                &t(Lang::De, "np.err.number"),
                &[("label", "Laufzeit"), ("text", "x")]
            ),
            "Laufzeit: \"x\" ist keine ganze Zahl über null. Für keine Grenze leer lassen."
        );
    }

    #[test]
    fn offered_locales_are_only_complete_font_verified_locales() {
        assert_eq!(offered(), &[Lang::En, Lang::De]);
        assert_eq!(Lang::En.display_name(), "English");
        assert_eq!(Lang::De.display_name(), "Deutsch");
    }
}
