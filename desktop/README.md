# Dissonance Desktop (Electron)

The first desktop app. It is a thin, hardened shell around the hosted web
app (`https://www.dissonance.com.br/app/`): the web client is loaded from the
server, so a server deploy updates the UI for everyone; only the shell itself
ships through the installers below. Current version: 0.4.2
(`desktop-v0.4.2`, 30 November 2026), with the update window at launch and
the installer's "start with Windows" box (both under "Release"). 0.4.0 and
0.4.1 went out for Windows only; 0.4.2 is the same app, with the Linux
build too.

New desktop work now happens in the native Rust client,
[`../desktop-native/`](../desktop-native/README.md), which has the same
features plus push-to-talk, call chat and file drops, encrypted calls and
real device selection. It has its own tags (`native-v*`) and is not built or
released by anything in this folder. This app keeps getting the web
client's features for free (it loads the site) and is still released when
the shell itself changes.

## What the shell adds

| Feature | Where |
|---|---|
| Only the Dissonance origin may stay in the window, use IPC or get permissions (mic, camera, screen, notifications, fullscreen, clipboard write) | `config.js`, `security.js`, `session.js` |
| Offline page with a retry button when the server is unreachable | `offline.html`, `main.js` |
| Windows only: own title bar in the Dissonance colour with macOS-style red/yellow/green buttons (the page draws it; macOS/Linux keep the native bar) | `window-controls.js`, `offline.html`, `frontend/.../DesktopTitleBar.tsx` |
| Window size/position remembered (clamped to the visible displays) | `window-state.js` |
| System tray, close-to-tray, mute notifications, start with the system | `tray.js`, `settings.js` |
| `dissonance://invite/CODE` links; single instance | `deep-link.js`, `main.js` |
| Unread count on the app icon (taskbar overlay / dock badge) | `badge.js`, `unread-ipc.js` |
| Screen-share picker (screens and windows, with thumbnails) | `screen-picker.*`, `screen-sources.js` |
| Viewers' drawings (pen/laser) shown over the screen or window being shared, Windows only; click-through and hidden from the capture | `annotation-overlay.js`, `overlay.html`, `overlay-geometry.js`, `window-rect.js` |
| Game activity ("playing X") | `games.js`, `game-ipc.js` |
| "Share this game" suggestion in the voice panel, with the game's own icon and, for a Steam game, its Steam cover (Windows). The page never names a window: it can only arm the one the app found, once, for a few seconds | `game-window.js`, `game-share.js`, `steam-app.js`, `game-ipc.js`, `session.js` |
| World of Warcraft: Forever (Windows): the app finds the game on disk (it does not have to be running; it checks the usual Battle.net folders on drives C to H, or the folder of a running `Wow.exe`) and installs the Dissonance addon with no question, then keeps it updated. It reads the character the addon saves (name, race, class, level, last map) to show on the profile and in voice channels. Installed on first launch and re-checked every minute, so installing the game after Dissonance works too. The tray item "Addon do WoW: Forever" turns it off. Nothing is shared unless game activity is on | `addons/Dissonance/`, `wow-addon.js`, `wow-addon-watch.js`, `wow-character.js`, `game-ipc.js` |
| Google sign-in in the system browser (loopback + PKCE), no user-agent spoofing | `login.js`, `native-login.js` |
| Automatic updates from the Dissonance server (`/api/desktop/feed/electron`), never from GitHub | `updater.js`, `electron-updater` |

Hardening: Electron Fuses (no `RunAsNode`, no `NODE_OPTIONS`, cookie
encryption, ASAR integrity), sandboxed renderer, context isolation, DevTools
closed unless `DISSONANCE_DEBUG=1`.

## Develop

Requires Node.js 22 (see [`../.tool-versions`](../.tool-versions)).

```bash
cd desktop
npm ci
npm start                 # opens the app against https://www.dissonance.com.br
npm test                  # unit tests (node --test, no window needed)
```

Environment variables read by the app:

| Variable | Effect |
|---|---|
| `DISSONANCE_URL` | Server to load instead of the default, e.g. `http://localhost:5173` for a local stack. Trust is derived from this origin. |
| `DISSONANCE_DEBUG=1` | Enables DevTools and Electron's default menu. (Ctrl+R / F5 reload the page in every build: `reload-shortcut.js`.) |

Notes:

- If `ELECTRON_RUN_AS_NODE` is set in your shell (some editors set it),
  Electron starts as plain Node and fails. Unset it first
  (PowerShell: `Remove-Item Env:ELECTRON_RUN_AS_NODE`).
- Dev runs (`npm start`) never register the app to start with the system, never
  register `dissonance://` and never check for updates: those only happen in
  an installed build.

## Build installers

```bash
npm run pack         # unpacked app in dist/win-unpacked (fast check, Windows)
npm run dist:win     # NSIS installer (x64)
npm run dist:mac     # DMG + ZIP (arm64 and x64) - must run on macOS
npm run dist:linux   # AppImage + deb (x64) - must run on Linux
```

Output goes to `dist/` (git-ignored). The `dist:*` scripts never publish.
Unsigned builds work everywhere; Windows shows a SmartScreen warning on first
install, and on macOS auto-update does not work unsigned. See
[`../docs/desktop-code-signing.md`](../docs/desktop-code-signing.md).

Auto-update support: Windows (NSIS), macOS (signed builds only) and the Linux
AppImage. The `.deb` does not update itself.

## Release

The version users get comes from `package.json`; the Git tag must match it.

```bash
cd desktop
npm version 1.2.3 --no-git-tag-version
git commit -am "chore(desktop): v1.2.3" && git push
git tag desktop-v1.2.3 && git push origin desktop-v1.2.3
```

The tag triggers
[`.github/workflows/desktop-electron-release.yml`](../.github/workflows/desktop-electron-release.yml):
it checks that the tag equals `desktop-v` + the `package.json` version, runs
`npm test`, builds Windows and Linux (Linux in an Ubuntu 22.04 container; on which
machines: [`../docs/self-hosted-runner.md`](../docs/self-hosted-runner.md)), uploads the
installers and the `latest*.yml` files to the Dissonance server (secrets `DESKTOP_RELEASE_URL` and
`DESKTOP_RELEASE_TOKEN`, see [`../docs/deployment.md`](../docs/deployment.md)), and
publishes one GitHub release where people download them.
"Run workflow" in the Actions tab builds and tests without publishing; macOS
builds only when "Run workflow" asks for it (in a private repository, GitHub counts its minutes ×10).

Installed apps never read GitHub: `updater.js` points
electron-updater at `<server>/api/desktop/feed/electron` (the `generic` provider;
the server is the one the app opens, so `DISSONANCE_URL` moves the updates too).
That route serves the newest `latest*.yml` and the installer exactly as
published. Apps installed before this change (up to
0.2.8) were built to read GitHub and cannot switch by themselves: they need a
one-time manual install of a newer build.

The server updates itself from `main`; the tag does not change it.

On Windows, every launch first shows a small window (`splash.html`,
`startup-update.js`) that looks for an update for up to 6 seconds; when there
is one it downloads it with a progress bar, installs it silently and opens the
new version. Its texts are the web catalog's `update.splash.*` keys, shipped as
`resources/i18n/dialogs.json`. `DISSONANCE_SPLASH_DEMO=1` shows it with a
pretend update on any system (`DISSONANCE_SCREENSHOT=file.png` saves a picture).

After that, the app checks again every 4 hours, downloads in the background,
and installs when the user picks "Reiniciar para atualizar" in the tray menu or
quits the app.

The installer (NSIS, assisted, per user) ends with two boxes: open Dissonance
now, and start it with Windows (`build/installer.nsh`). That writes the same
Run entry as the tray's "Iniciar com o sistema", so the tray follows it.

## Manual testing

Unit tests cover the logic that does not need a window. Everything else
(sign-in, voice, camera, screen share, tray, links, updates) is checked by
hand: see "Checklist (Electron)" in
[`../docs/testing.md`](../docs/testing.md).
