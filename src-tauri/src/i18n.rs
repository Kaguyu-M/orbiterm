//! Language of the messages the backend sends to the interface (errors, statuses, server logs).
//! French by default; the interface sets it at start-up and when the setting changes
//! (`set_lang` command). `tr!("français {x}", "English {x}")` formats the text of the current
//! language, with the same arguments as `format!`.

use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

/// "en" → English, anything else → French.
pub fn set_lang(lang: &str) {
    ENGLISH.store(lang.eq_ignore_ascii_case("en"), Ordering::Relaxed);
}

/// Messages in English?
pub fn en() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// `format!` of the French or the English text, by the current language.
#[macro_export]
macro_rules! tr {
    ($fr:literal, $en:literal $(,)?) => {
        if $crate::i18n::en() { format!($en) } else { format!($fr) }
    };
    ($fr:literal, $en:literal, $($arg:tt)+) => {
        if $crate::i18n::en() { format!($en, $($arg)+) } else { format!($fr, $($arg)+) }
    };
}

#[cfg(test)]
mod tests {
    // French only: switching the process-wide language here would change the messages other
    // tests running at the same time check
    #[test]
    fn french_by_default() {
        let n = 3;
        assert_eq!(tr!("{n} fichier(s)", "{n} file(s)"), "3 fichier(s)");
        assert_eq!(tr!("{} et {}", "{} and {}", 1, 2), "1 et 2");
        assert_eq!(tr!("Prêt", "Ready"), "Prêt");
    }
}
