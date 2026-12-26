//! In-app updates from the Dissonance server the app talks to
//! (`dissonance_core::update`): checked a little after start and every 6
//! hours on stable and testing builds (never on dev builds). Windows: the
//! installer is downloaded in the background and installed at the next
//! launch by the update screen (`startup_update`), now with "Restart to
//! update" (it runs silently after the app quit and starts the app again),
//! or as the app quits (`apply_on_exit`: it installs and the app stays
//! closed, so the next start opens the new version at once). macOS: the
//! disk image is downloaded the same way, and the app in it takes the place
//! of this one with "Restart to update" or as the app quits
//! (`mac_install_command`); there is no update screen at launch there.
//! Elsewhere, and on a Mac whose copy of the app can't be replaced
//! (`replaceable_bundle`), "Download" fetches the package to the downloads
//! folder and shows it there.
//!
//! Only a release the release job signed is ever offered, downloaded or run
//! (`dissonance_core::update`): the server is just where it is kept.

use crate::hub::Hub;
use dissonance_core::store::Store;
use dissonance_core::update::{self, Release};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Idle,
    Checking,
    UpToDate,
    /// A newer version we don't install from here: its file to download.
    Available(Release),
    Downloading { version: String, percent: u8 },
    Ready { version: String, installer: PathBuf },
    Failed(String),
}

pub struct Updater {
    status: Mutex<Status>,
    rt: tokio::runtime::Handle,
    hub: Arc<Hub>,
    store: Arc<Store>,
    busy: AtomicBool,
    /// The installer was started ("Restart to update"): quitting doesn't start it again.
    installing: AtomicBool,
}

const FIRST_CHECK: Duration = Duration::from_secs(10);
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

impl Updater {
    pub fn new(rt: tokio::runtime::Handle, hub: Arc<Hub>, store: Arc<Store>) -> Arc<Self> {
        Arc::new(Self { status: Mutex::new(Status::Idle), rt, hub, store, busy: AtomicBool::new(false), installing: AtomicBool::new(false) })
    }

    pub fn status(&self) -> Status {
        self.status.lock().map(|s| s.clone()).unwrap_or(Status::Idle)
    }

    fn set(&self, s: Status) {
        if let Ok(mut cur) = self.status.lock() {
            *cur = s;
        }
        self.hub.repaint();
    }

    /// Screenshots (`DISSONANCE_UPDATE=<version>`): as if that version were
    /// ready to install (Windows) or to download (elsewhere).
    pub fn pretend(&self, version: &str) {
        if installs_itself() {
            self.set(Status::Ready { version: version.to_string(), installer: PathBuf::new() });
        } else {
            let asset = update::Asset { name: String::new(), url: String::new(), size: 0, sha256: String::new() };
            self.set(Status::Available(Release { version: version.to_string(), asset }));
        }
    }

    /// Periodic checks; dev builds (cargo run) never check.
    pub fn start(self: &Arc<Self>) {
        if crate::build_info::CHANNEL == "dev" {
            return;
        }
        let this = self.clone();
        self.rt.spawn(async move {
            tokio::time::sleep(FIRST_CHECK).await;
            loop {
                this.clone().run_check().await;
                tokio::time::sleep(EVERY).await;
            }
        });
    }

    /// A check now (tray, settings).
    pub fn check(self: &Arc<Self>) {
        let this = self.clone();
        self.rt.spawn(async move { this.run_check().await });
    }

    async fn run_check(self: Arc<Self>) {
        if self.busy.swap(true, Ordering::Relaxed) {
            return;
        }
        if matches!(self.status(), Status::Ready { .. }) {
            self.busy.store(false, Ordering::Relaxed);
            return;
        }
        self.set(Status::Checking);
        let stable = crate::build_info::CHANNEL == "stable";
        let Some(base) = self.store.base_url() else {
            self.set(Status::Failed("no server".into()));
            self.busy.store(false, Ordering::Relaxed);
            return;
        };
        match update::newer_than(&base, crate::build_info::VERSION, stable).await {
            Ok(None) => self.set(Status::UpToDate),
            Ok(Some(release)) => {
                if installs_itself() {
                    self.download(release.version.clone(), release.asset.clone()).await
                } else {
                    self.set(Status::Available(release))
                }
            }
            Err(e) => {
                tracing::warn!("update check failed: {e}");
                self.set(Status::Failed(e.to_string()));
            }
        }
        self.busy.store(false, Ordering::Relaxed);
    }

    async fn download(&self, version: String, asset: update::Asset) {
        let dir = match dissonance_core::config::data_dir() {
            Ok(d) => d.join("updates"),
            Err(e) => return self.set(Status::Failed(e.to_string())),
        };
        if let Err(e) = std::fs::create_dir_all(&dir) {
            return self.set(Status::Failed(e.to_string()));
        }
        let path = dir.join(&asset.name);
        // Fetched by an earlier run and not installed yet (macOS has no update screen at launch).
        if update::already_downloaded(&asset, &path) {
            return self.set(Status::Ready { version, installer: path });
        }
        self.set(Status::Downloading { version: version.clone(), percent: 0 });
        tracing::info!("downloading update {version}: {}", asset.name);
        let mut last = 0u8;
        let result = update::download(&asset, &path, |p| {
            let percent = (p * 100.0) as u8;
            if percent != last {
                last = percent;
                self.set(Status::Downloading { version: version.clone(), percent });
            }
        })
        .await;
        match result {
            Ok(()) => {
                tracing::info!("update {version} ready: {}", path.display());
                self.set(Status::Ready { version, installer: path });
            }
            Err(e) => {
                tracing::warn!("update download failed: {e}");
                self.set(Status::Failed(e.to_string()));
            }
        }
    }

    /// "Restart to update": the installer runs silently once the app is
    /// gone (a few seconds), and starts the app again. "Download": the
    /// package is fetched to the downloads folder and shown there.
    pub fn install(self: &Arc<Self>) {
        match self.status() {
            Status::Ready { installer, .. } => {
                if let Err(e) = run_installer_after_exit(&installer, true) {
                    self.set(Status::Failed(format!("couldn't start the installer: {e}")));
                    return;
                }
                self.installing.store(true, Ordering::Relaxed);
                self.hub.quit();
            }
            // Screenshot runs (`pretend`) have nothing to fetch.
            Status::Available(release) if !release.asset.url.is_empty() => {
                let this = self.clone();
                self.rt.spawn(async move { this.save(release).await });
            }
            _ => {}
        }
    }

    /// Where there is no installer to run: the package goes to the downloads folder,
    /// checked like any update, and its folder opens. The server's address is not handed
    /// to a browser: what a browser downloads, nothing checks.
    async fn save(&self, release: Release) {
        if self.busy.swap(true, Ordering::Relaxed) {
            return;
        }
        let dir = dissonance_core::room_data::download_dir();
        let version = release.version.clone();
        self.set(Status::Downloading { version: version.clone(), percent: 0 });
        let mut last = 0u8;
        let result = match std::fs::create_dir_all(&dir) {
            Ok(()) => {
                update::download(&release.asset, &dir.join(&release.asset.name), |p| {
                    let percent = (p * 100.0) as u8;
                    if percent != last {
                        last = percent;
                        self.set(Status::Downloading { version: version.clone(), percent });
                    }
                })
                .await
            }
            Err(e) => Err(e.into()),
        };
        match result {
            Ok(()) => {
                tracing::info!("update {version} saved in {}", dir.display());
                if let Err(e) = dissonance_core::player::open_folder(&dir) {
                    tracing::warn!("couldn't show {}: {e}", dir.display());
                }
                self.set(Status::Available(release));
            }
            Err(e) => {
                tracing::warn!("update download failed: {e}");
                self.set(Status::Failed(e.to_string()));
            }
        }
        self.busy.store(false, Ordering::Relaxed);
    }

    /// The app is quitting (its window closed for good) with an update
    /// downloaded: the installer runs silently once the process is gone,
    /// and doesn't start the app (`/NORUN`). Nothing to do when "Restart to
    /// update" already started it, or in screenshot runs (`pretend`).
    pub fn apply_on_exit(&self) {
        if self.installing.load(Ordering::Relaxed) {
            return;
        }
        if let Status::Ready { version, installer } = self.status() {
            if installer.as_os_str().is_empty() {
                return;
            }
            match run_installer_after_exit(&installer, false) {
                Ok(()) => tracing::info!("installing update {version} as the app quits"),
                Err(e) => tracing::warn!("couldn't start the installer on quit: {e}"),
            }
        }
    }
}

/// What `cmd` runs: wait for this process to exit, then the installer,
/// silent; `relaunch: false` asks it not to start the app afterwards.
/// The wait lets this process exit first; `start` returns at once. `ping`
/// rather than `timeout`, which quits without a console to read.
#[cfg_attr(not(windows), allow(dead_code))]
fn installer_script(installer: &std::path::Path, relaunch: bool) -> String {
    let flags = if relaunch { "/S" } else { "/S /NORUN" };
    format!("/C ping -n 4 127.0.0.1 >nul & start \"\" \"{}\" {flags}", installer.display())
}

#[cfg(windows)]
pub(crate) fn run_installer_after_exit(installer: &std::path::Path, relaunch: bool) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    // `raw_arg`: cmd doesn't understand the `\"` escaping `args` would add
    // around the quotes (it ran `start \"\" …` and Windows looked for `\\`).
    // CREATE_NO_WINDOW alone: cmd gets a hidden console its children share
    // (detached, every console program would open a window of its own).
    let script = installer_script(installer, relaunch);
    std::process::Command::new("cmd").raw_arg(&script).creation_flags(CREATE_NO_WINDOW).spawn()?;
    Ok(())
}

#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn run_installer_after_exit(_installer: &std::path::Path, _relaunch: bool) -> std::io::Result<()> {
    Err(std::io::Error::other("no installer to run here"))
}

/// Does this copy of the app install updates by itself? Windows always (its installer);
/// macOS when the app sits where it can be replaced.
fn installs_itself() -> bool {
    #[cfg(target_os = "macos")]
    return std::env::current_exe().is_ok_and(|exe| replaceable_bundle(&exe).is_some_and(|app| app.parent().is_some_and(writable)));
    #[cfg(not(target_os = "macos"))]
    cfg!(windows)
}

/// The `.app` this program runs from (`…/Dissonance.app/Contents/MacOS/dissonance`), when
/// it is a copy a new version can take the place of: not the one inside the disk image,
/// nor the read-only copy macOS runs while the app is still marked as downloaded
/// ("translocation"). Those keep the "Download" button.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn replaceable_bundle(exe: &std::path::Path) -> Option<PathBuf> {
    let app = exe.parent()?.parent()?.parent()?;
    let fixed = !app.starts_with("/Volumes") && !app.components().any(|c| c.as_os_str() == "AppTranslocation");
    (fixed && app.extension().is_some_and(|e| e == "app") && app.parent().is_some()).then(|| app.to_path_buf())
}

/// Can this user put a new app in `dir`? (`/Applications` refuses who is not an administrator.)
#[cfg(target_os = "macos")]
fn writable(dir: &std::path::Path) -> bool {
    let probe = dir.join(format!(".dissonance-{}", std::process::id()));
    std::fs::create_dir(&probe).is_ok() && std::fs::remove_dir(&probe).is_ok()
}

/// What replaces the app on macOS: once process `pid` is gone (it gives up after 30 s), the
/// disk image is mounted out of sight and its `Dissonance.app` copied next to `app`, then
/// put in its place. The old app comes back if that fails halfway, so there is always one.
/// `relaunch` opens the app afterwards, the new one or, after a failure, the old.
#[cfg(target_os = "macos")]
fn mac_install_command(dmg: &std::path::Path, app: &std::path::Path, pid: u32, relaunch: bool) -> std::process::Command {
    const SCRIPT: &str = r#"
dmg=$1 app=$2 pid=$3
i=0
while kill -0 "$pid" 2>/dev/null; do
  i=$((i + 1)); [ "$i" -gt 150 ] && exit 1
  sleep 0.2
done
mnt=$(mktemp -d) || exit 1
if hdiutil attach -nobrowse -readonly -noautoopen -mountpoint "$mnt" "$dmg" >/dev/null; then
  rm -rf "$app.new" "$app.old"
  if ditto "$mnt/Dissonance.app" "$app.new" && mv "$app" "$app.old"; then
    if mv "$app.new" "$app"; then rm -rf "$app.old"; else mv "$app.old" "$app"; fi
  fi
  rm -rf "$app.new"
  hdiutil detach "$mnt" >/dev/null
fi
rmdir "$mnt" 2>/dev/null
[ "$4" = open ] && open "$app"
exit 0
"#;
    let mut cmd = std::process::Command::new("/bin/sh");
    cmd.arg("-c").arg(SCRIPT).arg("sh").arg(dmg).arg(app).arg(pid.to_string()).arg(if relaunch { "open" } else { "" });
    cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    cmd
}

#[cfg(target_os = "macos")]
pub(crate) fn run_installer_after_exit(dmg: &std::path::Path, relaunch: bool) -> std::io::Result<()> {
    use std::os::unix::process::CommandExt;
    let app = std::env::current_exe()
        .ok()
        .and_then(|exe| replaceable_bundle(&exe))
        .ok_or_else(|| std::io::Error::other("this copy of the app can't be replaced"))?;
    // Its own process group: it must outlive this process.
    mac_install_command(dmg, &app, std::process::id(), relaunch).process_group(0).spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_installer_starts_the_app_again_only_on_restart() {
        let path = std::path::Path::new("C:/data/updates/dissonance-0.13.0-setup.exe");
        let restart = installer_script(path, true);
        assert!(restart.ends_with("\"C:/data/updates/dissonance-0.13.0-setup.exe\" /S"), "{restart}");
        let quit = installer_script(path, false);
        assert!(quit.ends_with("setup.exe\" /S /NORUN"), "{quit}");
        assert!(quit.starts_with("/C ping -n 4 127.0.0.1 >nul & start \"\" "), "{quit}");
    }

    #[test]
    fn only_an_installed_copy_of_the_mac_app_is_replaced() {
        let bundle = |exe: &str| replaceable_bundle(std::path::Path::new(exe));
        assert_eq!(bundle("/Applications/Dissonance.app/Contents/MacOS/dissonance"), Some("/Applications/Dissonance.app".into()));
        assert_eq!(bundle("/Users/ana/Apps/Dissonance.app/Contents/MacOS/dissonance"), Some("/Users/ana/Apps/Dissonance.app".into()));
        // Opened straight from the disk image.
        assert_eq!(bundle("/Volumes/Dissonance/Dissonance.app/Contents/MacOS/dissonance"), None);
        // Still marked as downloaded: macOS runs a read-only copy from a random folder.
        assert_eq!(bundle("/private/var/folders/q5/x/T/AppTranslocation/1B2C/d/Dissonance.app/Contents/MacOS/dissonance"), None);
        // A build from source (cargo run).
        assert_eq!(bundle("/Users/ana/dissonance/desktop-native/target/release/dissonance"), None);
    }

    /// The real thing, on a Mac: a disk image like the release's, an installed app, and the
    /// script that swaps them (without opening the app).
    #[cfg(target_os = "macos")]
    #[test]
    fn the_app_in_the_disk_image_takes_the_place_of_the_installed_one() {
        use std::process::Command;
        let dir = std::env::temp_dir().join(format!("dissonance-update-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (stage, app) = (dir.join("stage"), dir.join("Apps/Dissonance.app"));
        for (root, version) in [(stage.join("Dissonance.app"), "new"), (app.clone(), "old")] {
            std::fs::create_dir_all(root.join("Contents/MacOS")).unwrap();
            std::fs::write(root.join("Contents/MacOS/dissonance"), version).unwrap();
        }
        std::fs::write(app.join("Contents/only-in-the-old-one"), "x").unwrap();
        let dmg = dir.join("update.dmg");
        let made = Command::new("hdiutil").args(["create", "-volname", "Dissonance", "-size", "32m", "-ov", "-format", "UDZO", "-srcfolder"]).arg(&stage).arg(&dmg).output().unwrap();
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));

        // A process that is already gone, as this one will be.
        let mut gone = Command::new("true").spawn().unwrap();
        gone.wait().unwrap();
        assert!(mac_install_command(&dmg, &app, gone.id(), false).status().unwrap().success());

        assert_eq!(std::fs::read_to_string(app.join("Contents/MacOS/dissonance")).unwrap(), "new");
        assert!(!app.join("Contents/only-in-the-old-one").exists(), "the old app is replaced, not merged");
        let left: Vec<_> = std::fs::read_dir(dir.join("Apps")).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(left, ["Dissonance.app"], "nothing left beside the app");

        // A disk image that can't be mounted leaves the app as it was.
        std::fs::write(&dmg, "not a disk image").unwrap();
        assert!(mac_install_command(&dmg, &app, gone.id(), false).status().unwrap().success());
        assert_eq!(std::fs::read_to_string(app.join("Contents/MacOS/dissonance")).unwrap(), "new");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
