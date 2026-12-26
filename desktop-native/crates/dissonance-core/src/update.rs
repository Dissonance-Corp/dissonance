//! Where new versions come from: the Dissonance server the app talks to
//! (`GET /api/desktop/releases/native/latest`), which the release workflow
//! feeds. Installed apps don't read GitHub; every server hands out the builds
//! it was given.
//!
//! Versions are `X.Y.Z[-pre]`; a suffix marks a testing build, offered only
//! to testing builds of the app.
//!
//! **The server only hands a build over; it is not who made it.** It may be
//! any instance, and what it names is downloaded and, on Windows, run without
//! asking. So a release is taken only when the release job signed it
//! (`dissonance_release_sig`): this version, for this platform, this file
//! name, size and SHA-256, with a key this app carries. What is downloaded
//! must then have that size and that hash, wherever the server says it is.

use serde::Deserialize;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: String,
    /// This platform's installer / package.
    pub asset: Asset,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Asset {
    pub name: String,
    /// Absolute.
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Deserialize)]
struct Latest {
    version: String,
    filename: String,
    url: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    sha256: String,
    /// The release job's signature of all the above, for this platform and kind. A build
    /// published without one comes as `null`.
    #[serde(default)]
    signature: Option<String>,
}

/// What `packaging/package.sh` and the release workflow call this build.
pub fn platform() -> &'static str {
    if cfg!(windows) {
        "windows-x86_64"
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") { "macos-aarch64" } else { "macos-x86_64" }
    } else {
        "linux-x86_64"
    }
}

/// The file the updater wants: an installer (setup.exe, dmg), a package
/// (deb) on Linux.
pub fn kind() -> &'static str {
    if cfg!(target_os = "linux") { "package" } else { "installer" }
}

/// The server's newest build newer than `current`, if any (404 = none
/// published). Stable builds skip versions with a pre-release suffix.
pub async fn newer_than(base: &str, current: &str, stable_only: bool) -> anyhow::Result<Option<Release>> {
    let Some(cur) = Version::parse(current) else { anyhow::bail!("bad current version {current}") };
    let url = format!(
        "{}/api/desktop/releases/native/latest?platform={}&kind={}&channel={}",
        base.trim_end_matches('/'),
        platform(),
        kind(),
        if stable_only { "stable" } else { "testing" }
    );
    let client = reqwest::Client::builder().user_agent(format!("dissonance-desktop/{current}")).build()?;
    let resp = client.get(&url).send().await?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let latest: Latest = resp.error_for_status()?.json().await?;
    accept(base, &cur, stable_only, latest, &dissonance_release_sig::trusted_keys())
}

/// What the server answered, as a release to install: `None` when it is not newer (or a
/// testing build offered to a stable one), an error when it is newer but not a build the
/// release job signed for this platform. Nothing of it is used before that is known.
fn accept(
    base: &str,
    current: &Version,
    stable_only: bool,
    latest: Latest,
    keys: &[dissonance_release_sig::VerifyingKey],
) -> anyhow::Result<Option<Release>> {
    let Some(v) = Version::parse(&latest.version) else { anyhow::bail!("server sent a bad version {}", latest.version) };
    if v <= *current {
        return Ok(None);
    }
    // The channel is asked of the server, and kept here whatever it answers.
    if stable_only && v.pre.is_some() {
        return Ok(None);
    }
    let build = dissonance_release_sig::Build {
        client: dissonance_release_sig::CLIENT,
        version: &latest.version,
        platform: platform(),
        kind: kind(),
        file_name: &latest.filename,
        size: latest.size,
        sha256: &latest.sha256,
    };
    if let Err(why) = dissonance_release_sig::verify_with(keys, &build, latest.signature.as_deref().unwrap_or_default()) {
        anyhow::bail!("version {} is not taken: {why}", latest.version);
    }
    let url = absolute(base, &latest.url);
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        anyhow::bail!("version {} is not at a web address", latest.version);
    }
    Ok(Some(Release { version: v.to_string(), asset: Asset { name: latest.filename, url, size: latest.size, sha256: latest.sha256 } }))
}

/// `/uploads/...` on the server, or a full URL as given.
pub fn absolute(base: &str, url: &str) -> String {
    if url.contains("://") {
        url.to_string()
    } else {
        format!("{}/{}", base.trim_end_matches('/'), url.trim_start_matches('/'))
    }
}

/// Streams `asset` to `path` (replacing it), reporting progress 0..=1. The file is kept
/// only when it has the size and the SHA-256 of the release (the signed ones, see
/// [`newer_than`]): it is what the updater runs.
pub async fn download(asset: &Asset, path: &Path, mut progress: impl FnMut(f32)) -> anyhow::Result<()> {
    use sha2::Digest;
    use std::io::Write;
    anyhow::ensure!(whole(asset), "a release without a size and a hash is not downloaded");
    let client = reqwest::Client::builder().user_agent("dissonance-desktop").build()?;
    let mut resp = client.get(&asset.url).send().await?.error_for_status()?;
    let total = asset.size as f32;
    let tmp = path.with_extension("part");
    let mut file = std::fs::File::create(&tmp)?;
    let mut hasher = sha2::Sha256::new();
    let mut got = 0u64;
    while let Some(chunk) = resp.chunk().await? {
        got += chunk.len() as u64;
        // Longer than the release: not it, and no reason to fill the disk finding out.
        if got > asset.size {
            break;
        }
        file.write_all(&chunk)?;
        hasher.update(&chunk);
        progress((got as f32 / total).min(1.0));
    }
    file.flush()?;
    drop(file);
    let digest = format!("{:x}", hasher.finalize());
    if got != asset.size || digest != asset.sha256 {
        let _ = std::fs::remove_file(&tmp);
        anyhow::bail!("download is not the release ({got} of {} bytes, sha256 {digest})", asset.size);
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// A release says how big its file is and what its SHA-256 is.
fn whole(asset: &Asset) -> bool {
    asset.size > 0 && asset.sha256.len() == 64
}

/// Is `path` this asset, whole (a download from an earlier run, kept to install now)? It
/// must have the release's size and SHA-256.
pub fn already_downloaded(asset: &Asset, path: &Path) -> bool {
    use sha2::Digest;
    if !whole(asset) {
        return false;
    }
    let Ok(bytes) = std::fs::read(path) else { return false };
    bytes.len() as u64 == asset.size && format!("{:x}", sha2::Sha256::digest(&bytes)) == asset.sha256
}

/// `X.Y.Z[-pre]`: a pre-release sorts before the plain version.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Version {
    nums: (u64, u64, u64),
    pre: Option<String>,
}

impl Version {
    fn parse(s: &str) -> Option<Self> {
        let s = s.trim().trim_start_matches('v');
        let (core, pre) = match s.split_once('-') {
            Some((c, p)) => (c, Some(p.to_string())),
            None => (s, None),
        };
        let mut it = core.split('.').map(|n| n.parse::<u64>().ok());
        let nums = (it.next()??, it.next()??, it.next()??);
        if it.next().is_some() {
            return None;
        }
        Some(Self { nums, pre })
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.nums.0, self.nums.1, self.nums.2)?;
        if let Some(pre) = &self.pre {
            write!(f, "-{pre}")?;
        }
        Ok(())
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        // Same numbers: the plain release beats any pre-release.
        (self.nums, self.pre.is_none(), &self.pre).cmp(&(other.nums, other.pre.is_none(), &other.pre))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_order_like_semver() {
        let v = |s| Version::parse(s).unwrap();
        assert!(v("0.3.0") > v("0.2.9"));
        assert!(v("0.3.0") > v("0.3.0-beta.1"));
        assert!(v("0.3.0-beta.2") > v("0.3.0-beta.1"));
        assert!(v("1.0.0") > v("0.99.99"));
        assert_eq!(v("0.3.0-rc.1").to_string(), "0.3.0-rc.1");
        assert!(Version::parse("0.3").is_none());
    }

    #[test]
    fn server_paths_become_absolute() {
        assert_eq!(absolute("https://d.example/", "/uploads/desktop/native/0.3.0/a.exe"), "https://d.example/uploads/desktop/native/0.3.0/a.exe");
        assert_eq!(absolute("https://d.example", "https://cdn.example/a.exe"), "https://cdn.example/a.exe");
    }

    // A key of these tests only (32 bytes of "1"), and the answer a server gives.
    const KEY: &str = "MTExMTExMTExMTExMTExMTExMTExMTExMTExMTExMTE=";
    const SHA: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

    fn trusted() -> Vec<dissonance_release_sig::VerifyingKey> {
        dissonance_release_sig::parse_keys(&dissonance_release_sig::public_key_of(KEY).unwrap())
    }

    /// What the release job published for this platform, signed.
    fn published(version: &str) -> Latest {
        let filename = format!("dissonance-{version}-{}-setup.exe", platform());
        let build = dissonance_release_sig::Build {
            client: dissonance_release_sig::CLIENT,
            version,
            platform: platform(),
            kind: kind(),
            file_name: &filename,
            size: 4,
            sha256: SHA,
        };
        let signature = dissonance_release_sig::sign(KEY, &build).unwrap();
        Latest { version: version.into(), filename, url: format!("/uploads/desktop/native/{version}/setup.exe"), size: 4, sha256: SHA.into(), signature: Some(signature) }
    }

    fn taken(latest: Latest, stable_only: bool) -> anyhow::Result<Option<Release>> {
        accept("https://d.example", &Version::parse("0.25.0").unwrap(), stable_only, latest, &trusted())
    }

    #[test]
    fn a_signed_release_is_taken_and_nothing_older() {
        let release = taken(published("0.26.0"), true).unwrap().unwrap();
        assert_eq!(release.version, "0.26.0");
        assert_eq!(release.asset.url, "https://d.example/uploads/desktop/native/0.26.0/setup.exe");
        assert_eq!((release.asset.size, release.asset.sha256.as_str()), (4, SHA));
        // The same version, or an older one: nothing to do, signed or not.
        assert_eq!(taken(published("0.25.0"), true).unwrap(), None);
        assert_eq!(taken(Latest { signature: None, ..published("0.24.0") }, true).unwrap(), None);
        // A testing build: only for a testing build of the app, whatever the server answers.
        assert_eq!(taken(published("0.26.0-beta.1"), true).unwrap(), None);
        assert!(taken(published("0.26.0-beta.1"), false).unwrap().is_some());
    }

    #[test]
    fn what_the_release_job_did_not_sign_is_not_taken() {
        let refused = |latest: Latest| taken(latest, true).unwrap_err().to_string();

        // No signature at all (a server from before, or one that makes its own "update").
        assert!(refused(Latest { signature: None, ..published("0.26.0") }).contains("not signed"));
        assert!(refused(Latest { signature: Some(String::new()), ..published("0.26.0") }).contains("not signed"));
        // A real release with something changed: the file, its size, its hash, its version.
        let real = || published("0.26.0");
        assert!(refused(Latest { sha256: "0".repeat(64), ..real() }).contains("not signed"));
        assert!(refused(Latest { size: 5, ..real() }).contains("not signed"));
        assert!(refused(Latest { filename: "evil-setup.exe".into(), ..real() }).contains("not signed"));
        assert!(refused(Latest { version: "0.27.0".into(), ..real() }).contains("not signed"));
        // A file name that would leave the updates folder, or reach the command line.
        assert!(refused(Latest { filename: "..\\..\\Startup\\x.exe".into(), ..real() }).contains("not described"));
        assert!(refused(Latest { filename: "a\" & calc & \".exe".into(), ..real() }).contains("not described"));
        // No size or hash to check the download against.
        assert!(refused(Latest { size: 0, ..real() }).contains("not described"));
        assert!(refused(Latest { sha256: String::new(), ..real() }).contains("not described"));
        // Signed by a key this app doesn't carry.
        let other = dissonance_release_sig::parse_keys(&dissonance_release_sig::public_key_of("MjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjI=").unwrap());
        let current = Version::parse("0.25.0").unwrap();
        assert!(accept("https://d.example", &current, true, real(), &other).is_err());
        // An app built without a key takes nothing.
        assert!(accept("https://d.example", &current, true, real(), &[]).unwrap_err().to_string().contains("no update key"));
    }

    #[test]
    fn a_server_with_builds_from_before_is_read_all_the_same() {
        // As a server answers for a build published without a signature, and as one from
        // before signatures answers: the app is told "nothing newer", or "not signed", not
        // that the answer could not be read.
        let unsigned = |version: &str, signature: &str| -> Latest {
            serde_json::from_str(&format!(
                r#"{{"client":"native","version":"{version}","platform":"windows-x86_64","kind":"installer","filename":"dissonance-setup.exe","url":"/uploads/x.exe","size":4,"sha256":"{SHA}"{signature},"notes":null,"publishedAt":"2026-12-01T12:00:00"}}"#
            ))
            .unwrap()
        };
        for signature in [r#","signature":null"#, ""] {
            assert_eq!(taken(unsigned("0.25.0", signature), true).unwrap(), None);
            assert!(taken(unsigned("0.26.0", signature), true).unwrap_err().to_string().contains("not signed"));
        }
    }

    #[test]
    fn the_file_comes_from_a_web_address_only() {
        let at = |url: &str| taken(Latest { url: url.into(), ..published("0.26.0") }, true);
        // The address is not signed (the bytes are checked): another host is fine.
        assert_eq!(at("https://cdn.example/a.exe").unwrap().unwrap().asset.url, "https://cdn.example/a.exe");
        for url in ["file:///C:/Windows/x.exe", "ms-settings://x", "javascript://x"] {
            assert!(at(url).is_err(), "{url}");
        }
    }

    #[test]
    fn platform_names_match_the_packaging() {
        assert!(["windows-x86_64", "macos-aarch64", "macos-x86_64", "linux-x86_64"].contains(&platform()));
        assert!(["installer", "package"].contains(&kind()));
    }
}

#[cfg(test)]
mod live_tests {
    #[test]
    fn a_kept_download_is_used_only_when_whole() {
        use super::{already_downloaded, Asset};
        use sha2::Digest;
        let dir = std::env::temp_dir().join(format!("dissonance-update-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("setup.exe");
        std::fs::write(&path, b"installer bytes").unwrap();
        let sha = format!("{:x}", sha2::Sha256::digest(b"installer bytes"));
        let asset = |size, sha256: &str| Asset { name: "setup.exe".into(), url: String::new(), size, sha256: sha256.into() };
        assert!(already_downloaded(&asset(15, &sha), &path));
        assert!(!already_downloaded(&asset(0, ""), &path), "a release says its size and hash");
        assert!(!already_downloaded(&asset(15, ""), &path), "no hash");
        assert!(!already_downloaded(&asset(0, &sha), &path), "no size");
        assert!(!already_downloaded(&asset(16, &sha), &path), "size differs");
        assert!(!already_downloaded(&asset(15, &"0".repeat(64)), &path), "hash differs");
        assert!(!already_downloaded(&asset(15, &sha), &dir.join("missing.exe")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A server on this machine that answers every request with `body`; its address.
    async fn serving(body: &'static [u8]) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}/setup.exe", listener.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut request = [0u8; 2048];
                    let _ = socket.read(&mut request).await;
                    let head = format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len());
                    let _ = socket.write_all(head.as_bytes()).await;
                    let _ = socket.write_all(body).await;
                });
            }
        });
        address
    }

    #[tokio::test]
    async fn a_download_is_kept_only_when_it_is_the_release() {
        use super::{download, Asset};
        const SHA: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
        let dir = std::env::temp_dir().join(format!("dissonance-download-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("setup.exe");
        let url = serving(b"test").await;
        let asset = |size, sha256: &str| Asset { name: "setup.exe".into(), url: url.clone(), size, sha256: sha256.into() };
        let nothing_kept = || !path.exists() && !path.with_extension("part").exists();

        // Other bytes, a shorter or a longer file than the release, or a release that
        // says neither size nor hash: nothing is kept.
        assert!(download(&asset(4, &"0".repeat(64)), &path, |_| {}).await.is_err());
        assert!(nothing_kept());
        assert!(download(&asset(5, SHA), &path, |_| {}).await.is_err());
        assert!(download(&asset(3, SHA), &path, |_| {}).await.is_err());
        assert!(download(&asset(0, SHA), &path, |_| {}).await.is_err());
        assert!(download(&asset(4, ""), &path, |_| {}).await.is_err());
        assert!(nothing_kept());

        let mut last = 0.0;
        download(&asset(4, SHA), &path, |p| last = p).await.unwrap();
        assert_eq!(last, 1.0);
        assert_eq!(std::fs::read(&path).unwrap(), b"test");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Against a running server with a release published:
    /// `DISSONANCE_URL=http://127.0.0.1:4000 cargo test -p dissonance-core update::live -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn fetches_and_downloads_from_the_server() {
        let base = std::env::var("DISSONANCE_URL").unwrap_or_else(|_| "http://127.0.0.1:4000".into());
        let r = super::newer_than(&base, "0.1.0", true).await.expect("server reachable").expect("a release");
        println!("newest after 0.1.0: {} {}", r.version, r.asset.url);
        let path = std::env::temp_dir().join(&r.asset.name);
        let mut last = 0.0;
        super::download(&r.asset, &path, |p| last = p).await.expect("download verified");
        assert_eq!(last, 1.0);
        assert_eq!(std::fs::metadata(&path).unwrap().len(), r.asset.size);
        assert!(super::newer_than(&base, &r.version, true).await.unwrap().is_none(), "same version is up to date");
    }
}
