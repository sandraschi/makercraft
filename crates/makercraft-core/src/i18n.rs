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
    Fr,
    Es,
    Ja,
    Ko,
    Zh,
    EnXa,
    ArXb,
}

impl Lang {
    /// Locales offered in the user-facing language picker (font-verified & 100% complete).
    pub const OFFERED: [Self; 7] = [
        Self::En,
        Self::De,
        Self::Fr,
        Self::Es,
        Self::Ja,
        Self::Ko,
        Self::Zh,
    ];

    /// All embedded locales including mandatory QA pseudo-locales.
    pub const ALL_EMBEDDED: [Self; 9] = [
        Self::En,
        Self::De,
        Self::Fr,
        Self::Es,
        Self::Ja,
        Self::Ko,
        Self::Zh,
        Self::EnXa,
        Self::ArXb,
    ];

    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::De => "de",
            Self::Fr => "fr",
            Self::Es => "es",
            Self::Ja => "ja",
            Self::Ko => "ko",
            Self::Zh => "zh",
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
            "fr" => Self::Fr,
            "es" => Self::Es,
            "ja" | "jp" => Self::Ja,
            "ko" | "kr" => Self::Ko,
            "zh" | "cn" => Self::Zh,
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
const DE_TSV: &str = include_str!("../i18n/de.tsv");
const FR_TSV: &str = include_str!("../i18n/fr.tsv");
const ES_TSV: &str = include_str!("../i18n/es.tsv");
const JA_TSV: &str = include_str!("../i18n/ja.tsv");
const KO_TSV: &str = include_str!("../i18n/ko.tsv");
const ZH_TSV: &str = include_str!("../i18n/zh.tsv");
const EN_XA_TSV: &str = include_str!("../i18n/en-XA.tsv");
const AR_XB_TSV: &str = include_str!("../i18n/ar-XB.tsv");

static EMBEDDED: &craft_i18n::Embedded = &[
    ("de", "", DE_TSV),
    ("fr", "", FR_TSV),
    ("es", "", ES_TSV),
    ("ja", "", JA_TSV),
    ("ko", "", KO_TSV),
    ("zh", "", ZH_TSV),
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
        Lang::De | Lang::Fr | Lang::Es | Lang::Ja | Lang::Ko | Lang::Zh => ENGINE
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
        Lang::Fr => 2,
        Lang::Es => 3,
        Lang::Ja => 4,
        Lang::Ko => 5,
        Lang::Zh => 6,
        Lang::EnXa => 7,
        Lang::ArXb => 8,
    };
    ACTIVE.store(code, Ordering::Relaxed);
}

/// Active locale stamped for the current frame.
#[must_use]
pub fn active() -> Lang {
    match ACTIVE.load(Ordering::Relaxed) {
        1 => Lang::De,
        2 => Lang::Fr,
        3 => Lang::Es,
        4 => Lang::Ja,
        5 => Lang::Ko,
        6 => Lang::Zh,
        7 => Lang::EnXa,
        8 => Lang::ArXb,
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

    fn extract_placeholders(s: &str) -> Vec<String> {
        let mut out = Vec::new();
        let bytes = s.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'{' {
                if let Some(end) = s[i + 1..].find('}') {
                    let inner = &s[i + 1..i + 1 + end];
                    if !inner.is_empty()
                        && inner
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
                    {
                        out.push(inner.to_string());
                    }
                    i += end + 2;
                    continue;
                }
            }
            i += 1;
        }
        out.sort();
        out
    }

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
        for (name, raw) in [
            ("de.tsv", DE_TSV),
            ("fr.tsv", FR_TSV),
            ("es.tsv", ES_TSV),
            ("ja.tsv", JA_TSV),
            ("ko.tsv", KO_TSV),
            ("zh.tsv", ZH_TSV),
            ("en-XA.tsv", EN_XA_TSV),
            ("ar-XB.tsv", AR_XB_TSV),
        ] {
            assert_eq!(en, ids_of(raw), "{name}");
        }
    }

    #[test]
    fn all_9_locales_parity_scripts_placeholders_and_no_em_dash() {
        let raw_all: [(&str, &'static str); 9] = [
            ("en", EN_TSV),
            ("de", DE_TSV),
            ("fr", FR_TSV),
            ("es", ES_TSV),
            ("ja", JA_TSV),
            ("ko", KO_TSV),
            ("zh", ZH_TSV),
            ("en-XA", EN_XA_TSV),
            ("ar-XB", AR_XB_TSV),
        ];

        for (loc, raw) in raw_all {
            assert!(
                !raw.contains('\u{2014}'),
                "Catalog {loc} contains forbidden em dash (U+2014)"
            );
        }

        let en = parse_id_tsv(EN_TSV);
        let de = parse_id_tsv(DE_TSV);
        let fr = parse_id_tsv(FR_TSV);
        let es = parse_id_tsv(ES_TSV);
        let ja = parse_id_tsv(JA_TSV);
        let ko = parse_id_tsv(KO_TSV);
        let zh = parse_id_tsv(ZH_TSV);
        let en_xa = parse_id_tsv(EN_XA_TSV);
        let ar_xb = parse_id_tsv(AR_XB_TSV);

        let total = en.len();
        assert!(total >= 600, "Expected >= 600 keys in en.tsv, got {total}");

        let others = [
            ("de", &de),
            ("fr", &fr),
            ("es", &es),
            ("ja", &ja),
            ("ko", &ko),
            ("zh", &zh),
            ("en-XA", &en_xa),
            ("ar-XB", &ar_xb),
        ];

        let mut de_diff = 0usize;
        let mut fr_diff = 0usize;
        let mut es_diff = 0usize;

        for (&k, &en_val) in &en {
            let en_ph = extract_placeholders(en_val);
            for (loc, map) in others {
                assert!(map.contains_key(k), "Locale {loc} missing key: {k}");
                if let Some(&val) = map.get(k) {
                    assert!(!val.trim().is_empty(), "Locale {loc} empty value for {k}");
                    let ph = extract_placeholders(val);
                    assert_eq!(
                        en_ph, ph,
                        "Locale {loc} placeholder mismatch for '{k}': expected {en_ph:?}, got {ph:?}"
                    );
                }
            }
            if de.get(k).copied() != Some(en_val) {
                de_diff += 1;
            }
            if fr.get(k).copied() != Some(en_val) && fr.get(k) != de.get(k) {
                fr_diff += 1;
            }
            if es.get(k).copied() != Some(en_val) && es.get(k) != de.get(k) {
                es_diff += 1;
            }
        }

        assert!(
            de_diff * 100 / total >= 70,
            "de.tsv must be genuinely translated ({de_diff}/{total})"
        );
        assert!(
            fr_diff * 100 / total >= 70,
            "fr.tsv must be genuinely translated ({fr_diff}/{total})"
        );
        assert!(
            es_diff * 100 / total >= 70,
            "es.tsv must be genuinely translated ({es_diff}/{total})"
        );

        let ja_cjk = ja
            .values()
            .filter(|v| {
                v.chars().any(|c| {
                    ('\u{3040}'..='\u{30FF}').contains(&c) || ('\u{4E00}'..='\u{9FFF}').contains(&c)
                })
            })
            .count();
        let ko_hangul = ko
            .values()
            .filter(|v| v.chars().any(|c| ('\u{AC00}'..='\u{D7A3}').contains(&c)))
            .count();
        let zh_han = zh
            .values()
            .filter(|v| v.chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c)))
            .count();

        assert!(
            ja_cjk * 100 / total >= 80,
            "ja.tsv must contain Japanese script ({ja_cjk}/{total})"
        );
        assert!(
            ko_hangul * 100 / total >= 80,
            "ko.tsv must contain Hangul script ({ko_hangul}/{total})"
        );
        assert!(
            zh_han * 100 / total >= 80,
            "zh.tsv must contain Hanzi script ({zh_han}/{total})"
        );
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
    fn offered_locales_are_all_7_fleet_locales() {
        assert_eq!(
            offered(),
            &[
                Lang::En,
                Lang::De,
                Lang::Fr,
                Lang::Es,
                Lang::Ja,
                Lang::Ko,
                Lang::Zh
            ]
        );
        assert_eq!(Lang::En.display_name(), "English");
        assert_eq!(Lang::De.display_name(), "Deutsch");
        assert_eq!(Lang::Fr.display_name(), "Français");
        assert_eq!(Lang::Es.display_name(), "Español");
        assert_eq!(Lang::Ja.display_name(), "日本語");
        assert_eq!(Lang::Ko.display_name(), "한국어");
        assert_eq!(Lang::Zh.display_name(), "中文");
    }
}
