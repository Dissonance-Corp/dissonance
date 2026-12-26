# Dissonance — native desktop client

A **fully native** desktop client for the Dissonance backend (no webview,
no Electron). It talks to the Elixir/Phoenix server directly, over the
same REST + Phoenix Channels protocol as the web client, and draws with
egui on the GPU.

It is the desktop client the project works on now (version 0.32.0, end of
December 2026) and has every feature of the web client, plus the
desktop-only ones listed below. It replaces the older Electron app, which
is retired: 0.4.2 was its last version, and installed copies keep working
but get no updates.

The web client (`frontend/`) is the reference design. The native app uses
the same color tokens (`design/themes/`), the same Lucide icons, the same
spacing and the same translations, so both read as one product. Changes
to a screen start by reading the matching React component.

## Layout

```
desktop-native/
├── Cargo.toml              # workspace (version of the app)
├── crates/
│   ├── dissonance-core/    # protocol + engine, no GUI, testable without a window
│   │   └── src/            #   api (REST), phoenix (websocket), session (actor),
│   │                       #   store, voice / audio / media (LiveKit), login
│   │                       #   (RFC 8252), secrets (keychain), update, games,
│   │                       #   cues (sounds), camera_fx (blur), gtcrn (AI noise
│   │                       #   suppression), video / player (attachments),
│   │                       #   keys / keys_x11 / keys_portal (push-to-talk),
│   │                       #   group_dm, dm_call, rail (folders), e2ee/ (the
│   │                       #   encrypted conversations), federation, inbox,
│   │                       #   calendar, alarms, themes, plans / billing,
│   │                       #   replay (clips), remote_control, cast/, diagnostics, …
│   ├── dissonance-e2ee/    # end-to-end encryption (MLS), shared with the web
│   ├── dissonance-e2ee-wasm/ # the same crate as WebAssembly, for the web app
│   ├── dissonance-release-sig/ # the update signature: the app checks it, and
│   │                       #   `sign-update` makes it in the release job
│   └── dissonance/         # eframe/egui shell
│       └── src/
│           ├── ui.rs       # panel layout (rail | sidebar | content | members)
│           ├── views/      # one module per screen or piece: chat, call, settings,
│           │               #   server_settings, friends, profile, admin, polls,
│           │               #   thread, group_dm, commands, video_player,
│           │               #   keybind, sessions, two_factor, moderation, automod,
│           │               #   soundboard, stickers, gif_picker, emoji_picker,
│           │               #   inbox, calendar, alarms, plan / seats, safety /
│           │               #   backup (E2EE), themes, clip, remote, tour,
│           │               #   whats_new, admin_bi, admin_security, …
│           ├── views/frame.rs  # settings rail, colored page header, save bar
│           ├── widgets.rs  # buttons, fields, menus, avatars, badges
│           ├── theme.rs    # design tokens → egui style; fonts; user themes
│           ├── i18n.rs     # the web's translation catalogs, baked in by build.rs
│           ├── icons.rs    # Lucide glyph constants (lucide-static 0.501.0)
│           ├── emoji.rs    # Twemoji images (data shared with the web)
│           ├── shot.rs     # screenshot mode for UI review
│           ├── game_overlay.rs  # the call on top of games (Windows, macOS, Linux under X11;
│           │                    #   game_overlay/sys_*.rs: what each system is asked)
│           ├── sound_wheel.rs   # the soundboard as a wheel over the game
│           ├── overlay_panel.rs # the overlay opened for the mouse (interactive mode)
│           ├── overlay_toasts.rs # notices over the game (messages, joins, sounds)
│           ├── overlay_chat.rs  # a text channel over the game (Ctrl+Tab)
│           ├── overlay_arrivals.rs # who just joined the call, in a corner
│           ├── frost.rs, parchment.rs, pixel_art.rs # the art of the art themes
│           └── hub.rs, tray.rs, badge.rs, titlebar.rs, overlay.rs,
│                           #   autostart.rs, updater.rs, startup_update.rs,
│                           #   window_size.rs: desktop shell
├── packaging/              # Windows installer (NSIS), .deb / .desktop, Arch
│                           #   PKGBUILD, macOS Info.plist, package.sh,
│                           #   ffmpeg/ (the video helper, see below)
├── prototypes/e2ee/        # the E2EE prototype, kept as a record
└── assets/                 # icons; fonts: Inter (OFL), Lucide (ISC),
                            #   Noto Emoji (OFL)
```

Everything that talks to the server lives in `dissonance-core`, so it can
be tested without a window, and new features land there first.

## Install

Builds come from the Dissonance server you use, not from GitHub: `GET
/api/desktop/releases/native` lists them, and the release workflow
(`desktop-release.yml`) publishes every build there.

- **Windows**: `dissonance-<version>-windows-x86_64-setup.exe`, per user,
  no admin. It registers `dissonance://` links. The `.zip` is the portable
  build.
- **Linux**: the `.deb`, or the `.tar.gz` with `install.sh`.
- **macOS**: a `.dmg` per chip, not notarized (the first time, allow it
  in System Settings → Privacy & Security). Built on every release tag of a
  public repository; in a private one, only when the repository variable
  `RELEASE_MACOS` is `true`, or on request.

The app checks the server for a new version a little after start and every
6 hours. On Windows it downloads the installer and offers "Restart to
update" (Settings → About and the tray), and installs it when you quit the
app anyway; at launch, a small update screen installs a newer version
before the window opens. On macOS it downloads the disk image and replaces
the app with "Restart to update" or when you quit (no update screen at
launch); that needs the app in a folder you can write to, such as
Applications for an administrator, not opened from the disk image.
Elsewhere "Download" fetches the package to your downloads folder and shows
it there.

The server only keeps the builds. The app takes a newer version only when
the project's release job signed it, with a key built into the app
(`update-signing-keys.pub`; `docs/desktop-code-signing.md`, "The update
signature").

## Features

**Account and servers**
- Start page with a list of servers (live status from `GET /health`) and
  sign-in with a password or, when the server enables it, Google (see
  [Sign-in](#sign-in)). Two-factor sign-in with an authenticator app;
  a Sessions tab (last use, sign out of each one); blocking people.
- Servers, categories, text and voice channels, polls channels; create,
  join by code or link, invite friends, leave, delete, transfer ownership.
  Server folders and drag-to-reorder in the rail.
- Full-screen server settings: profile and icon, channels and categories,
  members, roles (colors, hoist, permissions, order, members), invites,
  bans, welcome channel, custom emoji, stickers, soundboard. Actions the
  server would refuse are greyed out with the reason (`role_access.rs`,
  the same rules as the backend).
- Moderation: kick, ban with a reason, timeouts, slow mode, moving people
  between rooms, and a moderator view of a member (activity, roles, quick
  actions, messages).
- Friends (online, all, pending, add) with an "Active now" panel and
  nudges. DMs need a friendship: without one the message box is locked.
  Group DMs of up to 10 people, with a name, an icon and a member panel.
  The last four people who messaged you sit under your servers in the rail.
- End-to-end encrypted conversations (`dissonance-e2ee`): DMs and group
  DMs with their files, safety numbers, the account key that signs your
  devices, and an encrypted backup to restore on a new device. The app
  remembers which conversations are encrypted: plain text a server puts in
  one is not shown, and nothing is sent to it unencrypted. A line in the
  conversation tells when someone's devices or account key change.
- Voice and video calls with a friend from your conversation (`dm_call.rs`),
  encrypted in an encrypted conversation.
- Profile cards (banner, bio, roles, games, mutual friends and servers,
  World of Warcraft characters with their Armory) and a right-click menu
  on any person (volume, mute for me, profile, message, friend request,
  moderation, copy ID).
- Assisted moderation: the review queue of messages that look wrong, for
  the server's moderators.
- Per-server notifications (right-click a server): mute it for a while,
  only @mentions or nothing, no @everyone, no new events.
- The Plan page in server settings, where the instance charges for hosting:
  the plan and its limits, buying seats, cancelling, supporters.
- Servers of other instances, joined as a guest, with the instance shown
  next to people from elsewhere (federation, off unless the server turns it
  on).
- Admin panel for the Dissonance team: analytics (charts by server and
  period), servers, users, e-mail allow-list, account invites, reports,
  platform roles, suspensions, admin log, federation, and the "Attacks"
  tab (refused requests, blocked addresses). Team powers need two-factor
  sign-in.

**Chat**
- Send, edit, delete, reply, reactions with "who reacted", mentions,
  typing indicator, older messages on scroll, pins, "NEW" divider, unread
  badges, per-channel notification level.
- Markdown: headings, quotes, lists, spoilers, code blocks with syntax
  highlighting (the same cases as the web, `design/markdown/`).
- Per-channel drafts, Up-arrow edits your last message, slash commands
  (`views/commands.rs`, rules in `design/commands/`).
- Threads from a message, in a side panel with its own full composer.
- Attachments by drag and drop, file picker or paste, with the server's
  size limits; pictures sent as spoilers; full-window image viewer with
  zoom (wheel, drag, double click); a card for a picture that didn't load;
  link preview cards; audio and video play inside the chat (video through
  the ffmpeg helper, see [Video helper](#video-helper)). Only `.mp4` and
  `.webm` count as video: anything else a server labels as one is shown as
  a file, not played.
- Enter after clicking elsewhere goes back to the message box; a message
  that failed to send stays in the chat, marked, when you come back to it.
- Emoji picker (Twemoji, skin tones, server emoji), GIF picker with
  favorites, search, the server's GIFs and a caption; stickers.
- Polls in chat and in polls channels: vote, suggest, comment, close.
- Search across a server (`from:`, `has:`, `is:pinned`); quick switcher
  (Ctrl+K); focus mode with a catch-up summary; reminders.
- The inbox on the rail (mentions, replies, reminders, events, friend
  requests) and the calendar (events from polls with dates and created
  ones, with invitations).

**Voice and video** (LiveKit, official Rust SDK)
- Own audio pipeline (`audio.rs`): cpal device I/O (PipeWire/PulseAudio,
  ALSA, WASAPI, CoreAudio) → WebRTC echo cancellation, noise suppression
  and auto gain, or the AI noise suppression (GTCRN) → LiveKit. Per-user
  volume, output volume, mic gain with a level meter, device pickers, mic
  quality profiles (64 / 96 / 128 kbps, Opus RED).
- Screen sharing with native capture (X11, DXGI/WGC, ScreenCaptureKit,
  the xdg-desktop-portal picker on Wayland): a picker with screens and
  windows, quality (720p / 1080p / original), frame rate (15 / 30 / 60),
  switching the source live. On Windows 10 2004+ and macOS 14+ the
  share carries the window's own sound, never the call's voices
  (`screen_audio.rs`).
- Camera through nokhwa, with optional background blur run locally
  (`camera_fx.rs`).
- Drawing over a shared screen, compatible with the web; on Windows the
  sharer sees the drawings on their real screen (`overlay.rs`), kept out
  of the capture.
- Lives and cameras can pop out into their own always-on-top windows; a
  floating live follows you around the app.
- Clips: the last 30 seconds of the live on the stage, saved to a file or
  sent to a text channel (`replay.rs`, `views/clip.rs`).
- Remote control: someone watching your live asks to use your mouse and
  keyboard; you allow it each time, one person at a time, and take it back
  whenever you want (`remote_control.rs`; off until you turn it on). A
  Windows PC or a Mac can be controlled (`remote_input.rs`); macOS asks you
  to allow the app under Accessibility first. The Windows and Command keys
  are never pressed for the other person.
- Casting the call's live to a TV with Chromecast.
- Overlay over games (Windows, macOS and Linux under X11, off until turned on in
  Settings › Overlay): who is in the call and who is speaking, in a corner
  of the screen, in a click-through window of the app's own
  (`game_overlay.rs`). Nothing is injected into the game; on Windows a game
  in exclusive full screen hides it. On Linux it needs a compositor to be
  see-through (it shows on black without one), it isn't there on Wayland,
  and it is always part of a shared screen.
- Sound wheel: hold a key during a call and the soundboard's
  sounds show in a ring over the game; move the mouse towards one and let
  go to play it, or press its number (`sound_wheel.rs`). Sounds are pinned
  to the wheel from the soundboard's right-click menu.
- Interactive mode: a key opens the overlay for the mouse during
  a call (`overlay_panel.rs`): the call's keys, each person's volume, the
  soundboard, and the overlay's pieces to drag where you want them. It
  takes the focus from the game and gives it back on Esc.
- Notices over the game: what the desktop notifications tell,
  who joins and leaves your call, and who played a soundboard sound, as
  small cards that show for a few seconds (`overlay_toasts.rs`).
- Chat over the game: Ctrl+Tab during a call opens the call's keys, who is
  in it, a text channel and the soundboard as cards you can move
  (`overlay_chat.rs`).
- Who just joined the call, as a discreet notice in the top left corner of
  the screen, over whatever you are using (Settings › Voice turns it off).
- Rules of the overlay per game or program (Settings › Overlay): a program
  the app doesn't know as a game can be added so the overlay shows over
  it; a game can have the overlay off, or the call or the notices left out.
- The overlay in your lives (Settings › Overlay, Windows and macOS): the overlay's
  windows are kept out of screen capture, so viewers of a screen you share
  don't get them; a switch puts them in, and a second one the notices too.
- Soundboard with a trimmer, sound cues (synthesized, same notes as the
  web), the game being played next to each seat.
- Call chat and file drops over LiveKit data streams, straight to
  `Downloads/Dissonance` (no server storage).
- Reconnects by itself after drops; connection-quality bars per member.
- Optional end-to-end encryption per voice channel (passphrase kept in
  the OS keychain), compatible with livekit-client's key derivation.
- Push-to-talk and global call shortcuts (mute, deafen), set in Settings →
  Voice. They work with another window in focus on Windows, on Linux
  under X11 (`keys_x11.rs`) and on Wayland through the desktop's global
  shortcuts portal (`keys_portal.rs`). On macOS (`keys_mac.rs`) function
  keys, modifiers and mouse buttons do too; letters and digits only once
  the app is allowed under Privacy & Security → Input Monitoring and
  reopened. Punctuation keys can't be bound.
- A key of its own for any soundboard sound (the sound's right-click
  menu): during a call in that server it plays the sound from any window,
  where keys are seen outside the app (Windows, Linux under X11, macOS
  with that permission).

**Desktop**
- Notifications while the window is unfocused, minimized or in the tray:
  WinRT toasts on Windows (registered under HKCU), D-Bus on Linux.
- Tray menu (open, mute notifications, close to tray, start with the
  system, quit), unread count and your voice state on the taskbar button
  (Windows), window size and position remembered (a window closed while
  minimized opens at its normal size).
- Alarm clock (in the rail, with the time of the next one): alarms once or
  on chosen days, and timers. They ring while the app is open, even in the
  tray, and over your game; kept on this machine (`alarms.rs`).
- One instance: a second launch, a deep link or a toast click brings the
  running one back (named pipe on Windows, Unix socket elsewhere).
- Own title bar on Windows; native bar on Linux and macOS.
- Game activity: a per-OS process scan compared with the known games list
  and the local Steam library; the game's name, icon and Steam app id go to
  the server, and only if the user opted in. The World of Warcraft addon is
  installed and kept up to date by the app.
- Idle presence after 5 minutes without input.
- Themes: the built-in ones (art themes such as Fortress, Glacier,
  Parchment and Pixel art draw their own frames), a live theme editor, the
  community gallery, themes kept in your account, user themes in the config
  `themes/` folder; accent color, text size. Your customization can be
  exported to a file and imported.
- App sounds: five packs, each event with its own sound, volume and on/off,
  your own sound files; kept in your account, the same as on the web.
- "What's new" once after an update (not during a call), and a tour of the
  app for new accounts.
- Nine languages (pt-BR, en, es, de, zh-CN, ru, ja, ko, hi), from the web's
  catalogs.
- Problem reports: one text file with build, system, devices, settings
  (no secrets) and the recent log. The log names what the app was doing,
  not what it carried, and masks tokens, passwords, recovery keys and
  passphrases.

## Requirements

- Rust (stable; CI uses the latest), a session with a GPU (glow).
- Linux: clang ≥ 21 and the GTK, GLib/GIO, ALSA, X11 and Wayland
  development packages listed in `desktop-release.yml` ("Linux build
  dependencies"); a D-Bus session for notifications.
- The Elixir/Phoenix backend from this repository.

## Build and run

```bash
cd desktop-native
cargo build -p dissonance          # should have no warnings
cargo run -p dissonance            # the start page; add a server there
cargo test -p dissonance-core      # must pass

# point at another server by default
DISSONANCE_URL=https://your-host cargo run -p dissonance
```

Tests against a local LiveKit (`compose.yaml`, service `livekit`), ignored
by default:

```bash
cargo test -p dissonance-core --test video_e2e -- --ignored --nocapture
cargo test -p dissonance-core --test voice_audio_e2e -- --ignored --nocapture --test-threads=1
cargo test -p dissonance-core --test audio_e2e -- --ignored --nocapture
cargo test -p dissonance-core --test data_e2e -- --ignored --nocapture
cargo test -p dissonance-core --test e2ee_e2e -- --ignored --nocapture --test-threads=1
# restarts/stops the local LiveKit container mid-call!
cargo test -p dissonance-core --test reconnect_e2e -- --ignored --nocapture --test-threads=1
# list audio devices and the raw mic level
cargo run -p dissonance-core --example audio_probe
```

Other tests are ignored by default because they need the whole local stack
(backend and LiveKit): `voice_e2e`, `accounts_e2e`, `two_factor_e2e`,
`e2ee_messages_e2e` and `overlay_chat_e2e`; run them the same way.

The encryption crate has its own tests, which also fail when the web's
package is stale (rebuild it with `node frontend/scripts/build-e2ee.mjs`):

```bash
cargo test -p dissonance-e2ee
```

Local packages: `cargo build --release -p dissonance && packaging/package.sh
linux` (needs `cargo install cargo-deb`).

### Video helper

Video attachments play through `dissonance-ffmpeg`, a small decode-only
ffmpeg shipped next to the app as a separate program (no network, no
encoders). [`packaging/ffmpeg/`](packaging/ffmpeg/README.md) builds it;
`packaging/ffmpeg/release.env` pins the published build releases ship
(today `ffmpeg-helper-9.0.2-4`). The app looks for it next to its own
executable (or in `../lib/dissonance`, where the `.deb` puts it), then in
`DISSONANCE_FFMPEG`, then, outside Windows, the system's `ffmpeg`. For a
local run, `packaging/ffmpeg/fetch.sh` downloads it. With none of these,
videos open in the system player.

### Releasing

A PR bumps `version` in `Cargo.toml` (and `Cargo.lock`), titled
`chore(desktop): version X.Y.Z`. After it merges, tag `native-vX.Y.Z` on
`main`: `desktop-release.yml` builds Windows and Linux (and macOS, on every
tag of a public repository; where the jobs run is in
`docs/self-hosted-runner.md`), signs each file (the
`DISSONANCE_UPDATE_SIGNING_KEY` secret; without it nothing is published)
and publishes to the Dissonance server. Several merged
PRs go into one release. What people will notice goes in "What's new"
(`frontend/src/lib/whatsNew.json`, see `docs/whats-new.md`), which the app
bakes in when it is built.

### Screenshot mode

Every UI change is checked with a screenshot, signed in against a local
backend:

```bash
DISSONANCE_SCREENSHOT=out.png \
DISSONANCE_SCREENSHOT_TOKEN=<session token> \
DISSONANCE_PROFILE=shot \
DISSONANCE_SCREEN=settings:appearance \
cargo run -p dissonance
```

It renders a few frames, saves the window to the PNG and quits. Without
the token it renders the start page. The list of screens and the other
variables (pointer input, toasts, draft text, theme…) is in
`docs/testing.md`, "For maintainers".

## Sign-in

The native-app pattern from RFC 8252, a loopback redirect with PKCE:

1. The app listens on `127.0.0.1:<random port>` and opens
   `{server}/auth/desktop/google?port=…&state=…&code_challenge=…` in the
   browser.
2. After Google, the backend redirects to
   `http://127.0.0.1:<port>/callback?code=…&state=…`: a single-use code
   valid for 2 minutes, never a session token.
3. The app POSTs `code` and `code_verifier` to `/auth/desktop/exchange`,
   gets the session token back, stores it in the OS credential store and
   connects.

**Passwords** need no outside service: username and password (Argon2id),
rate limited per IP and per username. The server decides who may register
(`REGISTRATION=invite`, the default, `open` or `closed`), and whether the
Google button shows (`GOOGLE_LOGIN_ENABLED`). `/health` tells the start
page what a server offers. On an empty server the first account becomes
the admin.

Later launches use the stored token. `/api/me` doesn't return the token
(only the web's cookie session reads it), so the app keeps the one it got
at sign-in.

**Profiles**: `DISSONANCE_PROFILE=name` runs a separate identity (its own
config, keychain entries and single-instance lock), handy for testing a
call between two accounts on one machine.

## Platform notes

- **Linux**: `packaging/linux/dissonance.desktop` registers the launcher
  and the `dissonance://` scheme (the `.deb` installs it). A link opened
  while the app is running reaches it over a Unix datagram socket
  (`runtime/deep_link.sock` under the app data dir) and brings its window
  up; no link signs the app in or carries anything else it acts on.
- **Windows**: the installer registers `dissonance://`; for a portable
  build run `packaging/windows/register-scheme.reg.cmd` once. Release
  builds are signed when the Azure Trusted Signing secrets are set
  (`docs/desktop-code-signing.md`).
- **macOS**: `packaging/macos/Info.plist` declares the `dissonance` scheme.
  Game detection uses `libproc` and needs no entitlement.

## Config and data

| Where | What |
| --- | --- |
| config dir / `config.json` | servers, settings, alarms, which "What's new" releases were seen |
| config dir / `themes/` | user themes (JSON, may `extend` a built-in one) |
| local data dir / `runtime/` | lock file, deep-link socket |
| OS credential store, service `dissonance` | the session token |
| local data dir / `logs` | log files |

## Protocol cheat sheet

- REST base `{origin}/api`, JSON camelCase, errors `{"error": …}`; 401
  means the session is gone.
- Auth: `Authorization: Bearer <raw session token>`.
- Websocket: `{origin}/socket/websocket?vsn=2.0.0&token=<raw>`, frames
  `[join_ref, ref, topic, event, payload]`, heartbeats on topic `phoenix`.
- Topics: `channel:<id>`, `dm:<id>`, `user:<user_id>`, `presence:global`.
  Presence is filtered per viewer: you see friends and people who share a
  server with you.
- Voice tokens: `POST /api/channels/<id>/voice/token`.
- Updates: `GET /api/desktop/releases/native/latest?platform=…&kind=…&channel=…`.

## Adding a feature

`dissonance-core` runs an actor (`session::spawn`) on its own tokio
runtime, handling commands, socket frames, heartbeats and timers. The UI
reads cheap store versions and events from one channel. A feature is
usually:

1. The backend route or channel event.
2. In `dissonance-core`: the model and a `handle_cmd` / `handle_frame` arm.
3. In `crates/dissonance/src/views/`: the screen, ported from the matching
   React component, reusing `widgets.rs` and `views/frame.rs`, with its
   text in `frontend/src/i18n/catalog/` (all nine languages).
4. A screenshot to compare with the web.
