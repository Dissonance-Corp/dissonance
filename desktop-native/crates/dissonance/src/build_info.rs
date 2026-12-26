//! Version / commit / channel shown on the start page, in Settings and in
//! problem reports.

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const COMMIT: &str = env!("DISSONANCE_COMMIT");
pub const CHANNEL: &str = env!("DISSONANCE_CHANNEL");

/// `0.1.0 (testing, a1b2c3d4)`; stable builds omit the channel.
pub fn label() -> String {
    if CHANNEL == "stable" {
        format!("{VERSION} ({COMMIT})")
    } else {
        format!("{VERSION} ({CHANNEL}, {COMMIT})")
    }
}
