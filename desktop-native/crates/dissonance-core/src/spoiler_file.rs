//! A picture sent as a spoiler: its file name starts with `SPOILER_` (web
//! `lib/spoilerFile.ts`, the same rule). The name travels with every message,
//! encrypted ones included, so nothing else has to be stored.

pub const PREFIX: &str = "SPOILER_";

/// The server takes names of at most this many characters.
const MAX_NAME: usize = 255;

pub fn is_spoiler(name: &str) -> bool {
    name.len() > PREFIX.len() && name.starts_with(PREFIX)
}

/// The name people see: without the mark.
pub fn plain(name: &str) -> &str {
    if is_spoiler(name) {
        &name[PREFIX.len()..]
    } else {
        name
    }
}

/// `name` marked as a spoiler, or not. A long name loses its end, never its
/// extension.
pub fn named(name: &str, spoiler: bool) -> String {
    let plain = plain(name);
    if !spoiler {
        return plain.to_string();
    }
    let room = MAX_NAME - PREFIX.len();
    if plain.chars().count() <= room {
        return format!("{PREFIX}{plain}");
    }
    let extension: String = match plain.rfind('.') {
        Some(dot) if dot > 0 => plain[dot..].chars().take(16).collect(),
        _ => String::new(),
    };
    let stem: String = plain.chars().take(room - extension.chars().count()).collect();
    format!("{PREFIX}{stem}{extension}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_and_unmarks_once() {
        assert_eq!(named("foto.png", true), "SPOILER_foto.png");
        assert_eq!(named("SPOILER_foto.png", true), "SPOILER_foto.png");
        assert_eq!(named("SPOILER_foto.png", false), "foto.png");
        assert_eq!(named("foto.png", false), "foto.png");
    }

    #[test]
    fn reads_the_mark_only_at_the_start() {
        assert!(is_spoiler("SPOILER_a.png"));
        assert!(!is_spoiler("SPOILER_"));
        assert!(!is_spoiler("spoiler_a.png"));
        assert!(!is_spoiler("a_SPOILER_.png"));
        assert_eq!(plain("SPOILER_ação.png"), "ação.png");
        assert_eq!(plain("SPOILER_"), "SPOILER_");
    }

    #[test]
    fn a_long_name_keeps_its_extension() {
        let name = named(&format!("{}.png", "ã".repeat(251)), true);
        assert_eq!(name.chars().count(), 255);
        assert!(is_spoiler(&name) && name.ends_with("ã.png"));
    }
}
