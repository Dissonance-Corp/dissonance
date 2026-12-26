//! Themes people make, saved with the account, and the community gallery (backend
//! `Dissonance.Themes`, web `lib/themesApi.ts`). Their colors are the design tokens of
//! `design/themes`; `crate::theme_gen` makes and checks them.

use serde::{Deserialize, Serialize};

use crate::theme_gen::{Colors, Source};

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Author {
    pub id: String,
    pub name: Option<String>,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CustomTheme {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    /// "dark" or "light".
    pub base: String,
    pub colors: Colors,
    pub radius: f32,
    /// Its typeface (`inter` when none was picked).
    pub font: String,
    /// `pixel` for pixel art; `default` otherwise.
    pub style: String,
    /// How the editor's generator made it (to edit it again from the same choices).
    pub source: Option<Source>,
    /// Tokens changed by hand after generating.
    pub overrides: Vec<String>,
    pub published: bool,
    pub published_at: Option<String>,
    /// How many people use it.
    pub uses: i64,
    pub mine: bool,
    pub author: Option<Author>,
    pub updated_at: Option<String>,
}

/// What is sent to save one.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeBody {
    pub name: String,
    pub description: Option<String>,
    pub base: String,
    pub colors: Colors,
    pub radius: f32,
    pub font: String,
    pub style: String,
    pub source: Option<Source>,
    pub overrides: Vec<String>,
}

/// The gallery's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GallerySort {
    #[default]
    Popular,
    New,
}

impl GallerySort {
    pub fn as_str(self) -> &'static str {
        match self {
            GallerySort::Popular => "popular",
            GallerySort::New => "new",
        }
    }
}

/// The app's theme id of a custom theme (`appearance.theme`).
pub fn key(id: &str) -> String {
    format!("custom:{id}")
}

/// The custom theme's id in a theme key, if it is one.
pub fn id_of(key: &str) -> Option<&str> {
    key.strip_prefix("custom:")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_s_shape_is_read() {
        let t: CustomTheme = serde_json::from_value(serde_json::json!({
            "id": "t1", "name": "Aurora", "description": null, "base": "dark",
            "colors": {"accent": "#C44681", "bg-primary": "#0D1913"}, "radius": 16,
            "source": {"hue": 165, "chroma": 0.04, "accentHue": 345, "accentChroma": 0.2},
            "overrides": [], "published": true, "publishedAt": "2026-11-15T15:00:00Z", "uses": 3,
            "mine": false, "author": {"id": "ana", "name": "Ana", "avatarUrl": null}, "updatedAt": "2026-11-15T15:00:00Z"
        }))
        .unwrap();
        assert_eq!(t.colors.get("accent").map(String::as_str), Some("#C44681"));
        assert_eq!(t.source.map(|s| s.accent_hue), Some(345.0));
        assert_eq!(t.author.and_then(|a| a.name).as_deref(), Some("Ana"));
        assert_eq!(id_of(&key("t1")), Some("t1"));
        assert_eq!(id_of("dark"), None);
    }
}
