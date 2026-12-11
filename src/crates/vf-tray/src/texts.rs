//! The drop bar's words, in the languages of the other SwapCraft programs: its own catalog plus the shared one, which
//! names the formats. The language is the one chosen in the hub.

use std::sync::Once;

use vf_core::i18n;

const CATALOG: &str = include_str!("../assets/tray.tsv");
const SHELL: &str = include_str!("../../vf-ui/assets/shell.tsv");

fn loaded() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| i18n::init(&[SHELL, CATALOG]));
}

/// Reads the chosen language again: the bar stays running while the person changes it in the hub.
pub fn refresh() {
    loaded();
    i18n::init(&[]);
}

pub fn t(key: &str) -> String {
    loaded();
    i18n::t(key)
}

/// [`t`], replacing each `{name}` with its value.
pub fn tf(key: &str, args: &[(&str, &str)]) -> String {
    loaded();
    i18n::tf(key, args)
}

/// The tests that look at words all ask for the same language, so they can run side by side.
#[cfg(test)]
pub fn italian_for_tests() {
    loaded();
    i18n::set_language(i18n::Lang::It, false);
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_text_has_all_five_languages() {
        assert_eq!(vf_core::i18n::gaps(super::CATALOG), Vec::<(String, &str)>::new());
    }
}
