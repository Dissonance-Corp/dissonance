//! Text the core shows to people (toasts, errors). The catalogs live in the
//! app (`frontend/src/i18n/catalog`, baked in by its build script), so the app
//! installs a [`Translator`] at startup and the core asks for catalog keys with
//! named `{arguments}`. Without one (tests, tools) each call falls back to the
//! English text given next to its key.

use std::sync::OnceLock;

pub struct Translator {
    /// The catalog text for a key with `{name}` placeholders filled, or
    /// `None` when the catalog doesn't have the key.
    pub text: fn(&str, &[(&str, &str)]) -> Option<String>,
    /// A server error message (`insufficient permissions`, `role_hierarchy`…)
    /// in the UI's language, or `None` when it isn't a known one.
    pub server_error: fn(&str) -> Option<String>,
}

static TRANSLATOR: OnceLock<Translator> = OnceLock::new();

/// Called once by the app; later calls are ignored.
pub fn install(translator: Translator) {
    let _ = TRANSLATOR.set(translator);
}

/// The text for `key`, or `english` (with the same placeholders) without a
/// translator or a catalog entry.
pub fn tr(key: &str, english: &str, args: &[(&str, &str)]) -> String {
    if let Some(text) = TRANSLATOR.get().and_then(|t| (t.text)(key, args)) {
        return text;
    }
    let mut s = english.to_string();
    for (name, value) in args {
        s = s.replace(&format!("{{{name}}}"), value);
    }
    s
}

/// A server's error message for display: translated when known, else as sent.
pub fn server_error(message: &str) -> String {
    TRANSLATOR.get().and_then(|t| (t.server_error)(message)).unwrap_or_else(|| message.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falls_back_to_english_with_arguments() {
        // No translator is installed in core tests.
        assert_eq!(tr("core.x", "couldn't load {what}: {error}", &[("what", "roles"), ("error", "boom")]), "couldn't load roles: boom");
        assert_eq!(server_error("insufficient permissions"), "insufficient permissions");
    }
}
