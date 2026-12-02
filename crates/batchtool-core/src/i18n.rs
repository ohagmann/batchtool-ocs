//! German and English texts.
//!
//! The plugin follows the language of Open CAD Studio: German when the host
//! runs in German, English otherwise. The language is chosen once at start
//! ([`set_language`]); every user-facing text is written in both languages
//! next to each other with [`tr!`](crate::tr), so a text and its translation
//! never drift apart.

use std::sync::atomic::{AtomicBool, Ordering};

static GERMAN: AtomicBool = AtomicBool::new(false);

/// The language of the texts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    German,
    English,
}

impl Language {
    /// The language for a BCP 47 tag such as `de-DE` or `en-US`: German for
    /// every `de` tag, English for everything else (and for none).
    pub fn from_tag(tag: Option<&str>) -> Language {
        match tag {
            Some(t) if t.trim().to_ascii_lowercase().starts_with("de") => Language::German,
            _ => Language::English,
        }
    }
}

pub fn set_language(language: Language) {
    GERMAN.store(language == Language::German, Ordering::Relaxed);
}

pub fn language() -> Language {
    if german() {
        Language::German
    } else {
        Language::English
    }
}

/// Whether texts are German.
pub fn german() -> bool {
    GERMAN.load(Ordering::Relaxed)
}

/// A text in the current language: `tr!("Datei", "File")`, also with
/// formatting, `tr!("{n} Dateien", "{n} files")`. Always returns a `String`.
#[macro_export]
macro_rules! tr {
    ($de:literal, $en:literal) => {
        if $crate::i18n::german() {
            format!($de)
        } else {
            format!($en)
        }
    };
    ($de:literal, $en:literal, $($arg:tt)*) => {
        if $crate::i18n::german() {
            format!($de, $($arg)*)
        } else {
            format!($en, $($arg)*)
        }
    };
}

/// „1 Datei“ / „3 Dateien“ in the current language.
pub fn count(n: usize, de: (&str, &str), en: (&str, &str)) -> String {
    let (one, many) = if german() { de } else { en };
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_from_tag() {
        assert_eq!(Language::from_tag(Some("de-DE")), Language::German);
        assert_eq!(Language::from_tag(Some("DE")), Language::German);
        assert_eq!(Language::from_tag(Some("en-US")), Language::English);
        assert_eq!(Language::from_tag(Some("fr-FR")), Language::English);
        assert_eq!(Language::from_tag(None), Language::English);
    }
}
