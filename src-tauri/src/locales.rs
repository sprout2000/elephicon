//! Translations of the menu and the dialogs.

use std::collections::HashMap;

pub struct Language {
    /// The language code saved in the settings.
    pub code: &'static str,
    /// The name shown in the Language menu.
    pub label: &'static str,
    json: &'static str,
}

macro_rules! language {
    ($code:literal, $label:literal, $file:literal) => {
        Language {
            code: $code,
            label: $label,
            json: include_str!(concat!("../../src/locales/", $file)),
        }
    };
}

/// The languages Elephicon is translated into, in the order of the Language
/// menu. To add a language, create src/locales/{code}.json and add it here.
pub const LANGUAGES: &[Language] = &[
    // https://github.com/sprout2000/elephicon/pull/241 by thepoladov13
    language!("az", "Azərbaycan", "az.json"),
    // https://github.com/sprout2000/elephicon/pull/108 by DrDeee
    language!("de", "Deutsch", "de.json"),
    language!("en", "English", "en.json"),
    // https://github.com/sprout2000/elephicon/pull/240 by kant
    language!("es", "Español", "es.json"),
    // https://github.com/sprout2000/elephicon/issues/243 by logounet
    language!("fr", "Français", "fr.json"),
    // https://github.com/sprout2000/elephicon/pull/140 by LightwithoutLisonlyight
    language!("it", "Italiano", "it.json"),
    language!("ja", "日本語", "ja.json"),
    // https://github.com/sprout2000/elephicon/pull/163 by aerocyber
    language!("ml", "Malayalam", "ml.json"),
    // https://github.com/sprout2000/elephicon/pull/136 by godrix
    language!("pt", "Português", "pt.json"),
    // https://github.com/sprout2000/elephicon/pull/135 by kitt3911
    language!("ru", "Русский", "ru.json"),
    // https://github.com/sprout2000/elephicon/pull/159 by umitseyhan75
    language!("tr", "Türkçe", "tr.json"),
    // https://github.com/sprout2000/elephicon/pull/223 by whitebear60
    language!("uk", "Українська", "uk.json"),
    // https://github.com/sprout2000/elephicon/pull/151 by ArcherGu
    language!("zh-CN", "简体中文", "zh_cn.json"),
];

/// Finds the language for a locale such as "de-AT", falling back to English.
pub fn find_language(locale: &str) -> &'static Language {
    let primary = |code: &str| code.split(['-', '_']).next().map(str::to_lowercase);
    let find = |code: &str| LANGUAGES.iter().find(|l| primary(l.code) == primary(code));

    find(locale)
        .or_else(|| find("en"))
        .expect("English is always available")
}

pub struct Translator(HashMap<String, String>);

impl Translator {
    pub fn new(language: &Language) -> Self {
        Self(serde_json::from_str(language.json).expect("the translation must be valid JSON"))
    }

    /// Translates a text. The keys are the English texts.
    pub fn t<'a>(&'a self, key: &'a str) -> &'a str {
        self.0.get(key).map_or(key, String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_languages() {
        for (locale, code) in [
            ("ja", "ja"),
            ("ja-JP", "ja"),
            ("de-AT", "de"),
            ("es-419", "es"),
            ("zh", "zh-CN"),
            ("zh-Hans-CN", "zh-CN"),
            ("nl-NL", "en"),
            ("", "en"),
        ] {
            assert_eq!(find_language(locale).code, code, "{locale}");
        }
    }

    #[test]
    fn translations_have_the_same_keys() {
        let keys = |language| {
            let mut keys: Vec<_> = Translator::new(language).0.into_keys().collect();
            keys.sort();
            keys
        };
        for language in LANGUAGES {
            assert_eq!(
                keys(language),
                keys(find_language("en")),
                "{}",
                language.code
            );
        }
    }
}
