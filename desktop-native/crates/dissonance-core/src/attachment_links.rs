//! Signed links of private message attachments (`/uploads/a/<file>?e=<unix>&s=<sig>`,
//! backend `Dissonance.AttachmentLinks`). They expire after 24 to 48 hours. Entering a chat
//! and reconnecting bring fresh links with the messages; this covers a chat left open for
//! days and older pages: a link about to expire, or one the server refused, is renewed with
//! `POST /api/attachments/links`, and the fresh one is shown everywhere the file is.
//!
//! Each link is asked about once, so a file the person can no longer see doesn't loop. A
//! stale link never replaces a fresher one. Anything that is not a private attachment
//! (public uploads, outside addresses) passes through untouched.

use std::collections::{HashMap, HashSet};

/// Renew a link this many seconds before it expires.
pub const RENEW_BEFORE_SECS: i64 = 10 * 60;

/// The path of `url` (relative or absolute), without query or fragment.
pub fn path_of(url: &str) -> &str {
    let bare = url.split(['?', '#']).next().unwrap_or(url);
    match bare.split_once("://") {
        Some((_, rest)) => rest.find('/').map(|i| &rest[i..]).unwrap_or("/"),
        None => bare,
    }
}

/// Whether `url` is a private attachment (`/uploads/a/<file>`), signed or not.
pub fn is_private(url: &str) -> bool {
    path_of(url).strip_prefix("/uploads/a/").is_some_and(|name| {
        name.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
            && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    })
}

/// When a signed link expires (unix seconds), if it carries an expiry.
pub fn expires_at(url: &str) -> Option<i64> {
    let query = url.split_once('?')?.1.split('#').next()?;
    query.split('&').find_map(|kv| kv.strip_prefix("e=")).and_then(|e| e.parse().ok()).filter(|e| *e > 0)
}

/// The one of `a` and `b` that lasts longer (`a` on a tie).
fn newer<'a>(a: &'a str, b: Option<&'a str>) -> &'a str {
    match b {
        Some(b) if expires_at(b).unwrap_or(0) > expires_at(a).unwrap_or(0) => b,
        _ => a,
    }
}

/// The links learned so far and the ones already asked about.
#[derive(Debug, Default)]
pub struct Links {
    fresh: HashMap<String, String>,
    asked: HashSet<String>,
}

impl Links {
    /// The link to show for `url`: the freshest known for its file.
    pub fn best(&self, url: &str) -> String {
        if !is_private(url) {
            return url.to_string();
        }
        newer(url, self.fresh.get(path_of(url)).map(String::as_str)).to_string()
    }

    /// Marks `url` as asked about. True the first time (send the request), false after.
    pub fn ask(&mut self, url: &str) -> bool {
        is_private(url) && self.asked.insert(url.to_string())
    }

    /// Keeps the fresh links the server sent.
    pub fn learn(&mut self, links: impl IntoIterator<Item = String>) {
        for link in links {
            let path = path_of(&link).to_string();
            let keep = newer(&link, self.fresh.get(&path).map(String::as_str)).to_string();
            self.fresh.insert(path, keep);
        }
    }
}

/// Whether `url` should be renewed now: private and expiring within `RENEW_BEFORE_SECS`.
pub fn expiring(url: &str, now: i64) -> bool {
    is_private(url) && expires_at(url).is_some_and(|e| e - now <= RENEW_BEFORE_SECS)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "/uploads/a/6d0b8f8e-0000-4000-8000-000000000001.png";

    #[test]
    fn recognises_private_attachments() {
        assert!(is_private(FILE));
        assert!(is_private(&format!("{FILE}?e=1&s=x")));
        assert!(is_private(&format!("https://chat.example.com{FILE}?e=1&s=x")));
        assert!(!is_private("/uploads/old.png"));
        assert!(!is_private("/uploads/a/../x"));
        assert!(!is_private("https://example.com/x.png"));
        assert_eq!(path_of(&format!("https://chat.example.com{FILE}?e=1#f")), FILE);
        assert_eq!(expires_at(&format!("{FILE}?e=1800000000&s=x")), Some(1_800_000_000));
        assert_eq!(expires_at(FILE), None);
    }

    #[test]
    fn keeps_the_freshest_link_and_asks_once() {
        let mut links = Links::default();
        let old = format!("{FILE}?e=100&s=a");
        let fresh = format!("{FILE}?e=200&s=b");

        assert_eq!(links.best(&old), old);
        assert!(links.ask(&old));
        assert!(!links.ask(&old), "asked once");
        assert!(!links.ask("/uploads/old.png"), "public files are never asked about");

        links.learn([fresh.clone()]);
        assert_eq!(links.best(&old), fresh);
        assert_eq!(links.best(&format!("https://chat.example.com{old}")), fresh);

        links.learn([format!("{FILE}?e=150&s=c")]);
        assert_eq!(links.best(&old), fresh, "an older link never wins");
        assert_eq!(links.best("/uploads/old.png"), "/uploads/old.png");
    }

    #[test]
    fn renews_shortly_before_expiry() {
        let now = 1_000_000;
        assert!(expiring(&format!("{FILE}?e={}&s=x", now + 60), now));
        assert!(!expiring(&format!("{FILE}?e={}&s=x", now + 3600), now));
        assert!(!expiring("/uploads/old.png", now));
        assert!(!expiring(FILE, now), "no expiry: nothing to renew");
    }
}
