//! How big a file may be to attach to a message (web `lib/uploadLimits.ts`).
//!
//! They mirror the server's (`Dissonance.UploadLimits`, `MAX_IMAGE_UPLOAD_BYTES`
//! and `MAX_UPLOAD_BYTES`), which is what really decides: this only spares
//! the user from sending a file that would be refused. Change both together.

const MB: u64 = 1024 * 1024;

/// Pictures: 10 MB.
pub const IMAGE_MAX_BYTES: u64 = 10 * MB;
/// Any other file: 25 MB (also what the reverse proxy lets through).
pub const FILE_MAX_BYTES: u64 = 25 * MB;

fn is_image(content_type: Option<&str>) -> bool {
    content_type.is_some_and(|m| m.starts_with("image/"))
}

/// "10 MB", "512 KB": the size as the user reads it (web `formatBytes`).
pub fn format_bytes(bytes: u64) -> String {
    if bytes >= MB {
        let mb = (bytes as f64 / MB as f64 * 10.0).round() / 10.0;
        if mb.fract() == 0.0 { format!("{mb:.0} MB") } else { format!("{mb:.1} MB") }
    } else if bytes >= 1024 {
        format!("{} KB", (bytes as f64 / 1024.0).round())
    } else {
        format!("{bytes} B")
    }
}

fn too_big_message(image: bool, name: &str, max: u64) -> String {
    let max = format_bytes(max);
    if image {
        crate::text::tr("upload.imageTooBig", "\"{name}\" is over the {max} limit for images.", &[("name", name), ("max", &max)])
    } else {
        crate::text::tr("upload.fileTooBig", "\"{name}\" is over the {max} limit for files.", &[("name", name), ("max", &max)])
    }
}

/// `Some(message)` naming the file and the limit when it is too big to send.
pub fn check(name: &str, content_type: Option<&str>, size: u64) -> Option<String> {
    let image = is_image(content_type);
    let max = if image { IMAGE_MAX_BYTES } else { FILE_MAX_BYTES };
    (size > max).then(|| too_big_message(image, name, max))
}

/// The text for a 413 from `POST /api/upload`: the server says which limit
/// (`maxBytes`, `kind`); without it (the reverse proxy refused it first), the
/// general limit.
pub fn refused_message(body: &serde_json::Value, name: &str) -> String {
    let max = body.get("maxBytes").and_then(|v| v.as_u64()).unwrap_or(FILE_MAX_BYTES);
    let image = body.get("kind").and_then(|v| v.as_str()) == Some("image");
    too_big_message(image, name, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_by_kind() {
        assert!(check("a.png", Some("image/png"), IMAGE_MAX_BYTES).is_none());
        let m = check("a.png", Some("image/png"), IMAGE_MAX_BYTES + 1).unwrap();
        assert!(m.contains("a.png") && m.contains("10 MB") && m.contains("images"), "{m}");
        // A file has the bigger limit; no type counts as a file.
        assert!(check("v.mp4", Some("video/mp4"), 20 * MB).is_none());
        assert!(check("x", None, FILE_MAX_BYTES + 1).unwrap().contains("25 MB"));
    }

    #[test]
    fn formats_like_the_web() {
        assert_eq!(format_bytes(10 * MB), "10 MB");
        assert_eq!(format_bytes(MB + MB / 2), "1.5 MB");
        assert_eq!(format_bytes(512 * 1024), "512 KB");
        assert_eq!(format_bytes(900), "900 B");
    }

    #[test]
    fn server_refusal_names_its_limit() {
        let body = serde_json::json!({ "error": "file too large", "maxBytes": 5 * MB, "kind": "image" });
        assert!(refused_message(&body, "p.jpg").contains("5 MB"));
        assert!(refused_message(&serde_json::Value::Null, "big.zip").contains("25 MB"));
    }
}
