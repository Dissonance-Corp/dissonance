//! Session token storage in the OS credential store:
//! GNOME/Secret Service (Linux) · Windows Credential Manager (WMI®) · Keychain (macOS).

use anyhow::Context;
use keyring::Entry;

/// Store the raw session token. Errors surface to the UI (user can paste a
/// token manually if the daemon is unavailable).
pub fn save_token(token: &str) -> anyhow::Result<()> {
    entry()?
        .set_password(token)
        .context("failed to store the session token in the system credential store")
}

pub fn load_token() -> anyhow::Result<Option<String>> {
    match entry()?.get_password() {
        Ok(t) => Ok(Some(t)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(anyhow::anyhow!(e)).context("failed to read the session token"),
    }
}

pub fn clear_token() {
    let entry = match entry() {
        Ok(e) => e,
        Err(_) => {
            tracing::warn!("could not open the credential store to clear the token");
            return;
        }
    };
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => {}
        Err(e) => tracing::warn!("failed to clear the saved token: {e}"),
    }
}

// -- trusted-device secret (one per account) --------------------------------
//
// After the e-mailed code the server hands this app a secret that marks it as a
// known device of the account for 30 days (the web keeps it in a cookie). Sent back
// at sign-in, it skips the code. The server trusts it per account, so each typed
// username / e-mail has its own entry.

fn device_entry(who: &str) -> anyhow::Result<Entry> {
    Entry::new(&crate::config::keyring_service(), &format!("device:{}", who.trim().to_lowercase()))
        .context("failed to open the system credential store")
}

/// The saved device secret for this username / e-mail, if any. Blocking.
pub fn load_device_secret(who: &str) -> Option<String> {
    device_entry(who).ok()?.get_password().ok()
}

/// Keeps the device secret the server just issued. Blocking.
pub fn save_device_secret(who: &str, secret: &str) -> anyhow::Result<()> {
    device_entry(who)?
        .set_password(secret)
        .context("failed to store the device secret in the system credential store")
}

// -- voice E2EE passphrases (one per voice channel) -------------------------

fn channel_key_entry(channel_id: &str) -> anyhow::Result<Entry> {
    Entry::new(&crate::config::keyring_service(), &format!("e2ee:{channel_id}"))
        .context("failed to open the system credential store")
}

/// Saves (`Some`) or forgets (`None`) a channel's E2EE passphrase. Blocking.
pub fn set_channel_key(channel_id: &str, passphrase: Option<&str>) -> anyhow::Result<()> {
    let entry = channel_key_entry(channel_id)?;
    match passphrase {
        Some(p) => entry.set_password(p).context("failed to store the channel key"),
        None => match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(anyhow::anyhow!(e)).context("failed to delete the channel key"),
        },
    }
}

/// The channel's E2EE passphrase, if one is set. Blocking.
pub fn load_channel_key(channel_id: &str) -> anyhow::Result<Option<String>> {
    match channel_key_entry(channel_id)?.get_password() {
        Ok(p) => Ok(Some(p)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(anyhow::anyhow!(e)).context("failed to read the channel key"),
    }
}

// -- end-to-end encryption store key (one per account) ----------------------

/// The key that encrypts this account's end-to-end encryption store on disk
/// (`crate::e2ee::vault`): made the first time, kept in the OS credential store, never
/// written anywhere else. Without it the store cannot be read, which is the point: a
/// copy of the app's files alone gives no message. Blocking.
pub fn e2ee_store_key(user_id: &str) -> anyhow::Result<[u8; 32]> {
    use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
    // Screenshot runs (`DISSONANCE_SCREENSHOT`, for development): a key for this run only,
    // without the system's credential store. On macOS every new build has to be allowed
    // into the Keychain again, in a dialog nobody is there to answer, and the run waited on
    // it. Its encryption store is then readable by this run alone, which is all it needs.
    if std::env::var_os("DISSONANCE_SCREENSHOT").is_some() {
        return Ok(crate::e2ee::vault::new_key());
    }
    let entry = Entry::new(&crate::config::keyring_service(), &format!("e2ee-store:{user_id}"))
        .context("failed to open the system credential store")?;
    match entry.get_password() {
        Ok(saved) => B64
            .decode(saved.trim())
            .ok()
            .and_then(|bytes| <[u8; 32]>::try_from(bytes).ok())
            .context("the saved key of the encryption store is not a key"),
        Err(keyring::Error::NoEntry) => {
            let key = crate::e2ee::vault::new_key();
            entry.set_password(&B64.encode(key)).context("failed to store the key of the encryption store")?;
            Ok(key)
        }
        Err(e) => Err(anyhow::anyhow!(e)).context("failed to read the key of the encryption store"),
    }
}

/// Forgets the key (signing out): what is left of the store on disk can no longer be read.
pub fn clear_e2ee_store_key(user_id: &str) {
    if let Ok(entry) = Entry::new(&crate::config::keyring_service(), &format!("e2ee-store:{user_id}")) {
        let _ = entry.delete_credential();
    }
}

fn entry() -> anyhow::Result<Entry> {
    Entry::new(&crate::config::keyring_service(), crate::config::KEYRING_ENTRY)
        .context("failed to open the system credential store")
}

/// Opens the smoke-test entry under its own service name so the test never
/// touches the real session token. (Not `new_with_target`: on macOS the
/// target names a keychain domain — User/System/… — not a namespace.)
#[cfg(test)]
fn test_entry() -> keyring::Result<Entry> {
    Entry::new(
        &format!("dissonance-smoke-{}", std::process::id()),
        crate::config::KEYRING_ENTRY,
    )
}

#[cfg(test)]
mod smoke_tests {
    use super::*;

    #[test]
    fn keyring_smoke() {
        let entry = test_entry().expect("open smoke entry");
        let t0 = std::time::Instant::now();
        // CI runners / headless boxes have no keychain service at all:
        // that's the environment, not a bug — skip instead of failing.
        match entry.set_password("smoke-test-value") {
            Ok(()) => {}
            Err(keyring::Error::PlatformFailure(e)) | Err(keyring::Error::NoStorageAccess(e)) => {
                eprintln!("skipping keyring smoke test: no credential store here ({e})");
                return;
            }
            Err(e) => panic!("save: {e:?}"),
        }
        let v = entry.get_password().expect("load");
        assert_eq!(v, "smoke-test-value");
        let _ = entry.delete_credential();
        println!("keyring smoke took {:?}", t0.elapsed());
    }
}
