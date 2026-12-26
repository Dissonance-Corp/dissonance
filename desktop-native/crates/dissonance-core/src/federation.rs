//! Federation between instances (docs/federation.md), as the admin panel sees it: the reasons
//! the server gives, in words (web `lib/federationReasons.ts`).

use crate::api::ApiError;
use crate::text::tr;

/// A reason the server gave (an error code, or a peer's last error) in the app's language when
/// it is known; network failures (nxdomain, econnrefused, timeout…) in one sentence; anything
/// else as it came.
pub fn reason(code: &str) -> String {
    let english = match code {
        "invalid_domain" => "That isn't a valid domain",
        "self" => "That is this instance",
        "federation_off" => "Federation is off",
        "key_changed" => "Its key changed without a signature",
        "fingerprint_mismatch" => "Its key doesn't match the fingerprint given",
        "not_federating" => "It doesn't federate (or isn't a Dissonance instance)",
        "not_allowed" => "It hasn't added this instance yet",
        "unknown_key" => "It doesn't know this instance's key yet: try again in a few seconds",
        "unreachable" => "Couldn't reach it",
        "bad_card" => "Its answer wasn't understood",
        "no_common_version" => "It speaks another version of the protocol",
        "" => return String::new(),
        other if unreachable(other) => return tr("admin.federation.error.unreachable", "Couldn't reach it", &[]),
        other => return other.to_string(),
    };
    tr(&format!("admin.federation.error.{code}"), english, &[])
}

fn unreachable(code: &str) -> bool {
    matches!(code, "nxdomain" | "econnrefused" | "timeout" | "closed" | "private_address" | "insecure" | "ehostunreach" | "enetunreach")
        || code.starts_with('%')
        || (code.len() == 8 && code.starts_with("http_5") && code[5..].chars().all(|c| c.is_ascii_digit()))
}

/// The reason of a refused request: the server's code in words, else the error as it is.
pub fn error_reason(e: &ApiError) -> String {
    match e {
        ApiError::Status(body, _) => match body.get("error").and_then(|v| v.as_str()) {
            Some(code) => reason(code),
            None => e.to_string(),
        },
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_failures_like_the_web() {
        assert_eq!(reason("nxdomain"), "Couldn't reach it");
        assert_eq!(reason("http_503"), "Couldn't reach it");
        assert_eq!(reason("%Mint.TransportError{reason: :econnrefused}"), "Couldn't reach it");
        assert_eq!(reason("fingerprint_mismatch"), "Its key doesn't match the fingerprint given");
        assert_eq!(reason("http_404"), "http_404");
        assert_eq!(reason("something_new"), "something_new");
        assert_eq!(reason(""), "");
    }

    #[test]
    fn reads_the_code_of_a_refusal() {
        let e = ApiError::Status(serde_json::json!({ "error": "self" }), 422);
        assert_eq!(error_reason(&e), "That is this instance");
    }
}
