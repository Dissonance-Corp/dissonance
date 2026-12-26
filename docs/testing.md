# Testing Dissonance (desktop)

**English** · [Português (Brasil)](pt-BR/testing.md)

Thanks for testing! This page covers both desktop clients:

- **Native Rust client (`desktop-native/`) — the desktop app people
  download.** Sections 1 to 4.
- **Electron app (`desktop/`) — the older client.** Section 5. Its last
  release is `desktop-v0.4.2` (30 November 2026); new desktop work happens in
  the native client.

## 1. Install (native Rust client)

Download it from the front page of your Dissonance server (the address
without `/app`, e.g. `https://www.dissonance.com.br`): it offers the newest
build for your computer. The server also lists every file at
`/api/desktop/releases/native`. Once installed, the app updates itself from
that server.

| System | File | Steps |
|---|---|---|
| Arch / Manjaro | `…-linux-x86_64.tar.gz` | `tar xf` it, then `./install.sh` (per-user, no root) — or use `desktop-native/packaging/arch/PKGBUILD` with `makepkg -si` |
| Debian / Ubuntu / Mint / Pop | `dissonance_…_amd64.deb` | `sudo apt install ./dissonance_*.deb` |
| Other Linux | `…-linux-x86_64.tar.gz` | `./install.sh` |
| Windows 10/11 | `dissonance-…-windows-x86_64-setup.exe` | run it: it installs for your user, no admin needed. The `…-windows-x86_64.zip` is the portable build: unzip, run `Dissonance.exe`. If SmartScreen warns (a build without the signing secrets): **More info → Run anyway** |
| macOS 11+ (Apple Silicon) | `…-macos-aarch64.dmg` | Drag to Applications and open it. It isn't notarized, so macOS refuses the first time: **System Settings → Privacy & Security → Open Anyway**, then open it again (up to macOS 14, right-click → Open also works) |
| macOS (Intel) | `…-macos-x86_64.dmg` | same as above |

Linux needs a sound server (PipeWire or PulseAudio — every desktop has
one) and a keyring (GNOME Keyring / KWallet) to remember your sign-in.

## 2. Get in

1. Open Dissonance. On the start page, add the server address you were
   given (e.g. `chat.example.com`). The dot turns green when it's reachable.
2. **Create account** with the invite code you received (or **Continue with
   Google** if the server offers it).
3. Next launches sign you in automatically.

Want two accounts on one computer (e.g. to call yourself)? Start a second
copy with a profile: `DISSONANCE_PROFILE=second dissonance` (Linux/macOS) or
`set DISSONANCE_PROFILE=second && Dissonance.exe` (Windows).

## 3. Report a problem

Settings (⚙ bottom-left) → About → **report a problem…** → describe what
happened → **save report**. A text file appears in `Downloads/Dissonance`;
send it to whoever runs the server. It contains app/OS info, device names,
settings and recent logs — never passwords or tokens.

## 4. What to test

Tick what you tried; note anything odd in a report. Things marked ★ have
**not been tested on real hardware yet** — they need you most.

### Start & account
- [ ] Start page shows the logo, server status, sign-in options
- [ ] Create account with an invite code; wrong code shows a clear error
- [ ] Sign out → sign in with username + password
- [ ] ★ Continue with Google (browser opens, comes back by itself)
- [ ] Settings → Appearance: switch themes, accent color, text size, density
- [ ] Admins: Settings → Invite friends → code copied to clipboard
- [ ] A new account: the tour starts by itself and walks through the app;
      the profile menu (your avatar, bottom left) → **Take the tour** runs
      it again
- [ ] After an update: **What's new** shows once; the profile menu opens it
      again
- [ ] Settings → My Account → change your photo: **Adjust photo** lets you
      drag and zoom it; the crop is what others see
- [ ] Settings → Appearance → **Create a theme**: everything changes live
      while you edit; saved, it is also there on the web (same account).
      **Community** tab: **Try it** on a theme, then keep it or go back
- [ ] Settings → Appearance → **Your Dissonance in a file**: **Export**,
      change something, **Import**: it comes back as it was

### Voice ★
- [ ] Join a voice channel, talk, mute/unmute, deafen/undeafen
- [ ] ★ With **speakers** (not headphones): do others hear an echo of
      themselves? Try Settings → Voice → echo cancellation on vs off
- [ ] Settings → Voice: pick another mic/speaker, change mic gain (meter moves)
- [ ] Right-click someone in the call → change their volume
- [ ] Mic quality Standard / High / Music — can people hear a difference?
- [ ] ★ Settings → Voice → Input mode → **Push-to-talk**: pick a key; in a
      call, others hear you only while it is held (also with a game or
      another window in front), and the mic key lights up meanwhile
- [ ] Settings → Voice → Call shortcuts: a key for mute and one for deafen
      switch them from any window
- [ ] ★ macOS, with another window in front: a function key or right Ctrl
      works as push-to-talk right away. A letter works after Settings →
      Voice → Call shortcuts → **Open System Settings**, allowing Dissonance
      under Input Monitoring and reopening the app. After an update macOS
      may want it allowed again (switch it off and on in that list)
- [ ] Soundboard → right-click a sound → **Keyboard shortcut…**: pick a key;
      in a call in that server it plays the sound for everyone from any
      window (Windows, macOS, Linux under X11). The key shows on the sound, and
      Settings → Overlay → Sound shortcuts lists them all
- [ ] Linux, in an X11 session with a compositor running (most desktops
      have one; with a bare window manager, run picom): Settings → Overlay
      → turn it on with "In every call", join a call and put another
      window in front. The call shows in the corner, see-through around
      the names, and clicks go through it. With no compositor it shows on
      black, and the page says so. On Wayland the page says the overlay
      isn't there
- [ ] ★ macOS, in a call with Settings → Overlay on: put a game in full
      screen (the green button, or the game's own). The call shows over it,
      see-through around the names, and clicks go through it. **Ctrl+Tab**
      opens the interactive mode without leaving the game's screen: click,
      type in the chat, Esc, and the keys are the game's again. Try the
      sound wheel with the game holding the pointer
- [ ] Settings → Overlay → In your lives (Windows, macOS): share your whole screen
      in a call with the overlay showing. Whoever watches doesn't see the
      overlay; turn "Show the overlay in my lives" on and they do, without
      restarting the live. The notices only reach the live with "Show the
      notices too" on as well
- [ ] Settings → Sounds: switch the pack and play it, pick another sound for
      an event, add a sound of your own; the web (same account) follows
- [ ] Settings → Voice & Video → **Tell when someone joins the call**: in a
      call, someone joining shows in the top left corner of the screen,
      over any program; off, it doesn't
- [ ] ★ Interactive mode (Windows; macOS; Linux under X11): in a call, with a game
      in front, press **Ctrl+Tab** (Settings → Overlay → **Overlay key**):
      the call's keys, who is in it, the **Text chat** and the soundboard
      show as cards. Drag them, send a message from the chat, change
      someone's volume; Esc gives the game back
- [ ] Sound wheel: soundboard → right-click a sound → **Pin to the wheel**;
      Settings → Overlay → **Wheel key**. In a call, hold the key, move the
      mouse towards a sound and let go: everyone hears it
- [ ] Windows, in a call: the taskbar button shows your voice state (mic
      muted, transmitting)
- [ ] ★ Call between **two different computers** on the network (not the
      same machine)

### Video ★
- [ ] Turn on your camera; others see you
- [ ] Share your screen; others see it (click a tile to enlarge)
- [ ] ★ Linux on Wayland: the system "choose what to share" dialog appears
- [ ] ★ macOS: the screen-recording / camera / mic permission prompts appear
      and sharing works after allowing
- [ ] ★ macOS 14+, in a call: share a window that plays sound, then a screen.
      The others hear it, and never hear themselves back
- [ ] Draw on someone's live: the others see the stroke while you draw it
- [ ] Watching a live, **Clip**: the last 30 seconds, with sound, saved to a
      file or sent to a text channel; the clip plays in the chat
- [ ] ★ Remote control: the person sharing turns on Settings → Activity &
      notifications → **Let people ask to control my screen**. A viewer
      presses **Request control** on the live; nothing happens until the
      sharer allows it; then the viewer's mouse and keys work on the shared
      computer, and the sharer takes control back at any moment
- [ ] ★ Remote control of a Mac: with the option on, Settings asks to allow
      Dissonance under Accessibility (**Open System Settings**); only then can
      viewers ask. Click, double-click, drag, scroll and type; share a window,
      move it, and the clicks still land in it. The viewer's pointer shows on
      the Mac with their name, and Ctrl+Option+Delete takes control back
- [ ] ★ **Cast to TV** on a live (a Chromecast on the same network)

### In-call extras
- [ ] Call chat: messages arrive for everyone in the call
- [ ] 📎 send a file in the call; it lands in `Downloads/Dissonance`
- [ ] Wi-Fi off for ~10 s during a call → "reconnecting…", then back
- [ ] Encryption: right-click a voice channel → set a passphrase; everyone
      uses the same one → 🔒 shows; someone with a different passphrase is
      flagged "different passphrase"

### Text
- [ ] Servers, channels, DMs, sending/editing/deleting messages, reactions,
      attachments, notifications while the window is in the background
- [ ] ★ Group DM: "New message", tick two or more friends, create the group;
      everyone sees the messages; add a friend, rename it, set an icon
      (the member list, top right); remove someone as the owner; leave
- [ ] Drag a picture or a file from the desktop into the chat: its
      thumbnail shows and it sends
- [ ] Before sending a picture, **Mark as spoiler** (the eye): it arrives
      covered and shows on a click
- [ ] Open a picture: the wheel zooms, dragging moves it, a double click
      zooms in and back out. A picture that can't load shows a card saying
      so
- [ ] Click somewhere else in the window, then press Enter: you are typing
      in the message box again
- [ ] Wi-Fi off, send a message: it stays in the chat, marked as not sent,
      after you switch to another chat and come back
- [ ] Right-click a server → **Notification settings**: **Mute server** for
      a while, **Only @mentions**, **Suppress @everyone and @here**; what you
      silenced stays quiet
- [ ] The last people who messaged you show under your servers, in the
      rail; a click opens the conversation
- [ ] DM: **Start a voice call** / **Start a video call**; your friend gets
      a card to answer; hang up from either side

### Encrypted conversations ★
- [ ] In a DM: **Encrypt this conversation**. Both see the lock; messages,
      edits and files arrive; the web, signed in to the same account,
      reads the new ones too
- [ ] The lock in the conversation's header → **Safety numbers**: compare
      the digits with your friend, **Mark as verified**
- [ ] Settings → Sessions → **Backup of encrypted messages** → **Turn on**:
      the recovery key shows once; write it down. Sign in on another
      computer (or the web), **Restore** with the key: the old encrypted
      messages come back
- [ ] An encrypted group DM; add someone later: they read what comes after
- [ ] A call in an encrypted conversation: it works, and it is encrypted
      too

### Inbox, calendar and alarm clock
- [ ] **Inbox** (the rail, under Home): mentions, replies, reminders, friend
      requests; a click goes there and marks it read
- [ ] Calendar (the rail): **New event** on a day, invite a friend; they
      accept or decline; a poll with dates puts its event there when it
      closes
- [ ] **Alarm clock** (the rail): an alarm a minute ahead, on today; it
      rings with the window closed to the tray, and over a game. A
      **Timer** rings at the end. The rail shows the next one's time

### Desktop shell (native, Windows)

- [ ] Close the window: it goes to the tray; the tray icon's menu opens it
      again; "Quit Dissonance" really quits. Settings → Activity &
      notifications → "Close to tray" off: closing quits.
- [ ] With the app hidden in the tray, launch it again from the Start
      Menu: the window comes back (no second copy).
- [ ] Unread messages while the window is minimized, or only in the tray: a
      toast arrives and the taskbar button shows the count; clicking the
      toast brings the window to the front and opens that conversation.
- [ ] "Start with system" on, sign out and in: the app is running.
- [ ] Move/resize the window, quit, relaunch: same place and size.
- [ ] Minimize, quit while minimized, relaunch: the window opens at its
      normal size, and the channel list keeps its width.
- [ ] ★ Updates (Windows), with an older version installed and a newer one out: at
      launch a small window with the logo installs it and the new version
      opens; or, with the app open, **Restart to update** from the tray; or
      just quit: it installs on the way out.
- [ ] ★ Updates (macOS), with the older version in Applications: the tray
      shows **Restart to update**, and the new version opens; or quit from
      the tray and open the app again: it is the new version. macOS asks
      again for the microphone, camera and screen permissions (the app is
      not notarized). Opened from the disk image instead, the app offers
      **Download**.

### Server owners and admins
- [ ] Server settings → **Assisted moderation**: turn it on, add a banned
      word; a message with it waits in the review queue (the count shows on
      the tab and in the server menu); decide what to do with it. Nothing
      happens by itself
- [ ] Server settings → **Plan** (only on a server that charges for
      hosting): the plan and what it uses of each limit; buying seats goes
      to the payment page (`BILLING=test` on a local server)
- [ ] Admin panel → **Attacks**: what the server refused in the last hour;
      block an address and unblock it

## 5. Electron app (older client)

Builds come from GitHub → Releases, tagged `desktop-vX.Y.Z` (normal releases,
not pre-releases). Installed apps update themselves from the Dissonance server
(the workflow uploads each build there), not from GitHub. Versions up to 0.2.8
still point to GitHub: install a newer build by hand once.

| System | File | Notes |
|---|---|---|
| Windows 10/11 | `Dissonance-X.Y.Z-win-x64.exe` | SmartScreen: **More info → Run anyway** while builds are unsigned |
| macOS | `Dissonance-X.Y.Z-mac-<arch>.dmg` (drag to Applications) | Unsigned: **right-click → Open → Open**. Auto-update does not work unsigned |
| Linux | `.AppImage` (updates itself) or `.deb` (does not) | |

File names follow `Dissonance-${version}-${os}-${arch}.${ext}` (`artifactName`
in `desktop/package.json`); check the release page for the exact names.

Sign in with your account on the start page; "Entrar com Google" opens your
normal browser and returns to the app by itself.

For maintainers: how to build and release is in
[`desktop/README.md`](../desktop/README.md). `cd desktop && npm test` runs
the automated tests; the checklist below is what no unit test can cover. Run
it on a **packaged** build (`npm run dist:win`, install it), because tray,
start with the system, links and updates do not exist in `npm start`.

### Checklist (Electron)

Tick an item when it works; for a failure, write what happened next to it.
Items marked ★ have never been run on real hardware.

**Install & start**
- [ ] Installs per-user, creates Start menu + desktop shortcuts, opens the app
- [ ] Offline (Wi-Fi off, then start): offline page shows; **Tentar de novo** works once back online
- [ ] Close, reopen: window size and position are remembered
- [ ] Opening a second copy focuses the first (no second window)

**Login**
- [ ] Password account signs in; session survives closing and reopening the app
- [ ] ★ **Entrar com Google**: system browser opens, returns to the app signed in
- [ ] Close the Google tab without signing in: the app shows no broken state (after 5 min a timeout message)

**Voice, camera, screen**
- [ ] Join a voice channel, talk, mute/deafen; another computer hears you
- [ ] Camera on: others see you
- [ ] Share screen: the picker lists screens and windows with thumbnails; sharing the chosen one works
- [ ] ★ Dissonance's own window does not show up in the picker
- [ ] ★ Thumbnails are not blank (Windows can log `wgc_capture_session` errors)
- [ ] Share a screen with audio on, and with audio off
- [ ] Cancel the picker: nothing is shared and the call keeps working
- [ ] ★ Windows, two people: a viewer draws (pincel and laser) on your share; you see it over your screen/window, the viewer does not see it twice, and **Limpar** erases it
- [ ] ★ Same with a shared window: the drawing follows when you move or resize it, hides when minimised, and disappears when you stop sharing

**Title bar (Windows)**
- [ ] The bar is the Dissonance colour with red/yellow/green buttons at the left; the page starts right below it, with nothing hidden behind it
- [ ] Yellow minimises, green maximises and then restores, red closes (or hides to the tray when that option is on); double-click on the bar maximises
- [ ] Dragging the bar moves the window; modals and toasts stay below the bar
- [ ] Fullscreen (video) hides the bar and brings it back on exit
- [ ] Offline page shows the same bar and its buttons work
- [ ] macOS/Linux: the native title bar is unchanged

**Notifications & badge**
- [ ] A message in the background shows a system notification
- [ ] Tray → **Silenciar notificações** stops them
- [ ] Taskbar icon shows the unread dot; it clears after reading
- [ ] In a voice channel the taskbar icon shows the call instead: red crossed-out microphone (muted), red crossed-out headphones (sound off), green microphone while you talk, dark disc with a green microphone while connected and silent, yellow while (re)connecting. Leaving the call brings the unread dot back. Hovering the tray icon says the same in words

**Tray & system**
- [ ] ★ Tray icon looks right (light and dark taskbar, 100% and 150% scaling)
- [ ] Closing the window hides to tray; tray → **Abrir Dissonance** brings it back; **Sair** really quits
- [ ] Tray → **Fechar para a bandeja** off: closing the window quits
- [ ] ★ Installer: the last page has **Iniciar o Dissonance com o Windows**. Checked, sign out/in to Windows: the app opens with its window on screen, and the tray item **Iniciar com o sistema** is ticked
- [ ] **Iniciar com o sistema** on from the tray, sign out/in: the window opens on screen
- [ ] Off again: it no longer starts with Windows

**Links**
- [ ] `dissonance://invite/CODE` from the browser (or Win+R) opens the app on the invite page, also when the app is closed
- [ ] ★ Which page exactly opens for an invite when already signed in
- [ ] A link to another site clicked inside the app opens in the system browser, not in the window

**Updates** (needs two published versions, e.g. `desktop-v0.2.0` then `0.2.1`)
- [ ] ★ With 0.2.0 installed and 0.2.1 released: within ~15 s the tray shows downloading, then **Reiniciar para atualizar (0.2.1)**
- [ ] Restarting from the tray installs it; the tray shows the new version
- [ ] Quitting normally (without clicking restart) also installs it
- [ ] ★ With 0.2.0 installed and 0.2.1 released, open the app: a small window with the logo shows "Procurando atualizações…", then the download bar and "Instalando a versão 0.2.1…"; the new version opens by itself
- [ ] No update (or no network): the small window shows for about a second and the app opens

**Other platforms** (when someone has the hardware)
- [ ] ★ macOS: DMG installs; screen-recording/camera/mic prompts; picker works
- [ ] ★ Linux: AppImage runs, tray shows (or close-to-tray is off), screen share on Wayland and X11

## For maintainers

- Cut a release: bump `version` in `desktop-native/Cargo.toml`, merge, then
  push a tag `native-vX.Y.Z` → `.github/workflows/desktop-release.yml`
  builds Linux and Windows (installer + zip; macOS too in a public repository,
  when the repository variable `RELEASE_MACOS` is `true`, or when "Run workflow" asks for it), publishes it as a *stable* build on GitHub and uploads
  every file to the
  server (`POST /api/desktop/releases`, secrets `DESKTOP_RELEASE_URL` +
  `DESKTOP_RELEASE_TOKEN`; the server needs the same token in its env), which
  is where installed apps look for it (checked ~10 s after start and every
  6 h; Windows downloads it on its own and installs it on "Restart to
  update", when the app quits (the installer's `/S /NORUN`: the app stays
  closed) or at the next start).
  A tag with a suffix (`native-vX.Y.Z-beta.1`) is a *testing* build: only
  testing builds of the app are offered it. Every native release stays
  flagged "pre-release" on GitHub, on purpose: the Electron app's updater
  follows GitHub's "latest" (see the workflow header). "Run workflow"
  builds without publishing (artifacts only).
- Windows signing: the Azure Trusted Signing secrets of the Electron
  workflow (docs/desktop-code-signing.md) also sign the native exe and
  installer when set; without them SmartScreen warns on first run.
- Local packages: `cd desktop-native && cargo build --release -p dissonance
  && packaging/package.sh linux` (needs `cargo install cargo-deb`).
- Server for testers: set `REGISTRATION=invite` (default), create the first
  account on the empty server with the setup code from the backend log (it
  becomes admin), then mint invite codes
  in Admin → Invites (one sign-up each). `SERVER_NAME` is shown on the start page.
- Screenshots for UI review: `DISSONANCE_SCREENSHOT=out.png dissonance`
  renders the start page. With `DISSONANCE_SCREENSHOT_TOKEN=<session token>`
  (and `DISSONANCE_PROFILE=shot` so the run keeps its own config) it signs
  in and `DISSONANCE_SCREEN` picks the view: `settings`,
  `settings:appearance|voice|activity|overlay|language|about`, `server:<id>`,
  `server:<id>/<channel id>`, `dm:<conversation id>`,
  `call:<server id>/<voice channel id>`, `friends:online|all|pending|add`,
  `profile:<user id>`, `invite:<server id>`, `switcher`, `new-dm`, `server-dialog`
  `server-settings:<server id>[:profile|channels|members|roles|invites|plan|danger[:<role id>[:display|permissions|members]]]`,
  `whats-new` ("What's new", never marked seen), `alarms` (the alarm clock; `alarms:timer`, its timer side),
  `tour[:<step>]` (the tour on the home screen, at that step, 1-based; never
  marked as seen),
  `poll:<poll id>`, `poll-create:<channel id>`, `share:<server id>/<voice
  channel id>` (joins, shares the first screen, draws a demo stroke),
  `share-options:<server id>/<voice channel id>` (same, with the stream
  menu open), `live:<server id>/<voice channel id>` (joins like `call:` but
  stays on the chat: with someone else sharing in that room and the live
  watched, the floating live shows; lives come in only once watched, so
  click its "Watch live" first; run the sharer as a second profile with
  `share:`) or
  `camera:<server>/<voice channel>` (joins with the default camera on),
  `calendar[:<event id>]` (the calendar, on that event),
  `inbox[:mentions]` (the inbox open beside the rail, on that tab),
  `wow-status` (WoW Forever's status open beside the rail; the account needs it on),
  `wow-back` (the "servers are back" popup),
  `theme-editor` (the theme editor on the theme in use; `theme-editor:demo` with a font and
  the elements' own colors set),
  `settings:appearance:community` (the community theme gallery) or
  `admin[:servers|users|allowlist|invites|federation|security|logs]`.
  `DISSONANCE_SEARCH=<text>` opens the channel search with that query.
  `DISSONANCE_DRAFT=<text>` starts the message box with that text.
  `DISSONANCE_ATTACH=<path>|<path>` starts the message box with those
  files attached.
  `DISSONANCE_ATTACH_TO=thread` puts those files in the open thread's
  box instead (with `DISSONANCE_OPEN=thread:<id>`).
  `DISSONANCE_SEND=<ms>` sends the message box (text and files) that
  many milliseconds after start, once.
  `DISSONANCE_TOAST=kind:title[:description[>key]]|kind:title` shows those
  toasts (kinds: `success`, `info`, `warning`, `error`); `>key` adds a key
  with that label under the description.
  `DISSONANCE_OPEN_IMAGE=1` opens the first image attachment drawn in the
  image viewer.
  `DISSONANCE_CROP=<path>` (with `DISSONANCE_SCREEN=settings`) opens that
  picture in the dialog that adjusts a profile photo.
  `DISSONANCE_SKELETON_DEMO=1` keeps every picture, GIF, sticker and video
  card "still coming": the pulsing placeholders they show while loading.
  `DISSONANCE_CONTROL_DEMO=request|notice|setting` shows the controle
  remoto as on the computer being shared: a request to answer, the
  "someone is controlling" notice, or (any screen) the option in Settings,
  on any system. `DISSONANCE_CONTROL_DEMO=busy` (on a live being watched)
  shows the viewer's side while the person sharing uses their mouse;
  `DISSONANCE_CONTROL_DEMO=taken` shows the "Pedir controle" key of a
  watched live as taken by someone else.
  `DISSONANCE_CONTROL_DEMO=ghost` (Windows, with `share:`) shows the
  controller's pointer, named "Bruno", over the shared screen; add
  `DISSONANCE_OVERLAY_CAPTURABLE=1` to see it in a desktop capture.
  `DISSONANCE_CLIP=<file.webm>:<name>` starts with the window of a live's
  clip open (Salvar / Enviar em #canal), as after "Clipar".
  `DISSONANCE_OPEN=thread:<thread id>` (with `DISSONANCE_SCREEN=server:<id>/<its
  channel>`) opens that thread beside its channel.
  `DISSONANCE_TITLEBAR=custom` draws the Windows title bar on any system
  (to review it on Linux/macOS).
  `DISSONANCE_OVERLAY_CAPTURABLE=1` (Windows, with `share:`) leaves the
  drawing overlay on your real screen capturable, so a desktop capture shows
  the demo stroke; normally it's excluded from capture, so the ink never
  goes back out in the stream.
  `DISSONANCE_OVERLAY_DEMO=1` (Windows, macOS, Linux under X11) shows the overlay over games with
  made-up people, with no call and over any window, Dissonance's own
  included; it needs no screenshot run and no backend. Words after it,
  separated by commas, change it for the run: a corner (`top_right`,
  `bottom_left`, `bottom_right`), a size (`small`, `large`), `speaking`
  (only who speaks), `photos` (no names), `many` (more people than fit).
  `wheel` shows the sound wheel instead: open in the middle of the screen
  with made-up sounds, following the mouse, playing nothing. (The real one
  needs a call in a server with sounds and a key in Settings › Overlay;
  `cargo test -p dissonance the_mouse_is_read -- --ignored`, run by hand
  on a desktop, checks that the mouse is read while another program has
  the focus: it moves the pointer three pixels and back.)
  `panel` starts with the interactive mode open (it covers the screen and
  takes the focus; Esc closes it): outside a call it shows the pieces and
  cards to drag (the text chat is the one open in the app), in a call also
  the call's keys, the people, the server's text chat and the soundboard.
  `DISSONANCE_OVERLAY_HERE=1` (screenshot runs) draws that interactive mode
  inside the window, instead of over the desktop: with `call:` for the cards
  of a call.
  `toasts` turns the overlay's notices on and keeps made-up ones coming
  (someone joining, a message, a sound played). The real ones need the
  notices turned on in Settings › Overlay and, outside a recognized game,
  "In every call" with a call going: a message that notifies you while the
  app's window isn't focused, someone joining or leaving your call, a sound
  someone else plays.
  `arrivals` keeps made-up people coming into the call (the pill in the top
  left corner, Settings › Voice). The real one shows over any program but
  Dissonance, in a call. `card` shows the alarm clock's card (bottom left).
  The overlay is excluded from capture like the drawing overlay, unless
  Settings › Overlay › In your lives says otherwise (`in_lives` under
  `overlay`, and under `overlay.toasts` for the notices, in the profile's
  `config.json`): add `DISSONANCE_OVERLAY_CAPTURABLE=1` to see it in a
  desktop capture whatever the settings say. To see what a viewer gets, run
  the sharer with `share:` and a second profile with `live:`. In a
  screenshot run with `call:`, the overlay as saved in that profile
  (Settings › Overlay, "In every call") also shows over Dissonance's own
  window, where it normally hides. There the app's own window counts as any
  other program's, so a rule of Settings › Overlay › Games and programs for
  `dissonance.exe` (`overlay_rules` in the profile's `config.json`) can be
  tried without a game: with "With a game in front" the call shows only
  once that rule exists, and a rule with `"show": false` hides it and keeps
  the sound wheel from opening.
  On Linux the overlay can be tried with no desktop at all: an X server in
  memory (`Xvfb :99 -screen 0 1920x1080x24`), a window manager with a
  compositor (`dbus-launch xfwm4 --compositor=on`, or `openbox` and
  `picom`), any window as the "game", and the app with `DISPLAY=:99` and
  `LIBGL_ALWAYS_SOFTWARE=1`. `import -window root shot.png` (ImageMagick)
  captures what the compositor shows, `xdotool` holds keys, moves the mouse
  (`mousemove_relative`: the wheel reads raw movement) and says which window
  has the keyboard, and `WINIT_X11_SCALE_FACTOR=1.5` tries a scaled screen.
  A call needs a sound server: `pulseaudio` with a `module-null-sink` will
  do. The "window in front" there is the one with the keyboard, so a window
  has to have it for anything to show. There is nothing like
  `DISSONANCE_OVERLAY_CAPTURABLE` on Linux: X can't keep a window out of
  capture.
  `DISSONANCE_POINTER` plays mouse input once the screen has settled, then
  captures: steps separated by `;`, in window points (the PNG's pixels at
  100% scale): `drag:x1,y1,x2,y2` (e.g. select message text),
  `click:x,y`, `rclick:x,y` (context menus), `move:x,y` (hover),
  `scroll:x,y,dy` (the mouse wheel over x,y; a positive dy shows what is
  above),
  `key:ArrowUp` (also `ArrowDown`, `Escape`, `Enter`: a key press, e.g.
  Up-arrow in the message box; `key:Shift+Enter` holds Shift), `type:text` (typed into the field that has
  the focus, e.g. a code; it can't contain `;`), `wait:ms` (between steps: a real pause, e.g. for a live to arrive before
  clicking its keys; as the last step: hold that long before capturing,
  default 500, e.g. to grab a popped-out window with a desktop capture
  meanwhile).
  `DISSONANCE_THEME=light` and `DISSONANCE_SCREENSHOT_SETTLE_MS=15000`
  (calls need longer) are optional.
- Performance: `DISSONANCE_PERF=1` logs, every two seconds, the UI
  thread's CPU time per frame (average and worst), the decoded pictures and
  the textures on the GPU. Run it with screenshot mode on a channel full of
  messages (`DISSONANCE_POINTER=scroll:x,y,-3000;wait:800;…` scrolls it) to
  compare a change against `main`. It also logs who asked for the frames
  (file and line of each repaint request) and which core events woke the
  window. To see how idle a screen really is,
  add `DISSONANCE_SCREENSHOT_IDLE=1`: screenshot mode then stops drawing every
  frame and wakes only twice a second, so any frames beyond those are the
  app's own. Screenshot runs keep the key of the encryption store in memory
  for the run, without the system's credential store: on macOS every new build
  would otherwise ask for the Keychain again, in a dialog nobody answers.
- Video in the chat: a build from source has no video helper next to it, so
  a video opens in the system's player. To play it in the app (and to run
  the tests that decode video), put one next to the binary with
  `desktop-native/packaging/ffmpeg/fetch.sh` (see the README there), or
  point `DISSONANCE_FFMPEG` at one. In screenshot
  mode, `DISSONANCE_POINTER=click:x,y;wait:1500` on a video card captures
  it playing (its sound comes out of the speaker).
- Idle presence: after 5 minutes without input (on Windows anywhere on the
  computer, elsewhere in the app's window) the app tells the server it is
  idle, and an "online" status shows as away. `DISSONANCE_IDLE_SECS=<n>`
  shortens the wait (0: idle at the first check, every 15 s).
- Two instances on one machine (federation, [federation.md](federation.md)):
  run two backends with their own databases, `PORT=4000` and `PORT=4001`,
  `FEDERATION=allowlist`, `FEDERATION_DOMAIN=localhost:4000` and
  `localhost:4001`, and `FEDERATION_INSECURE_HTTP=true` (plain HTTP and local
  addresses between them; refused in production). The admin routes need an
  owner with two-factor on. Each team adds the other in Admin › Federation
  (or `POST /api/admin/federation/peers`), and "Test connection" sends a
  signed request. A guest: `POST /api/federation/identity-token
  {"audience": "localhost:4001"}` on the home instance with the person's
  session, then `POST /api/federation/guest-session {"token"}` on the other
  one; the answer's `token` is a session there (`Authorization: Bearer`).
  For the web, give each instance its own web app: a second Vite with
  `VITE_API_URL=http://localhost:4001 npx vite --port 5174 --strictPort`,
  and `FRONTEND_URL=http://localhost:5174` on that backend (its card's
  `web`). Then `http://localhost:5173/app/federation/go?to=localhost:4001`
  opens the other instance as a guest.

## Who may call each route (backend)

`backend/test/dissonance_web/authorization_matrix_test.exs` calls every route of the
router as someone who should not get in. It expects:

- 401 without a session;
- 403 on `/api/admin` for anyone outside the platform team;
- 403 or 404 for a signed-in outsider using another person's ids. This includes the
  outsider's own server with another server's channel, role or invite in the URL.

A new route fails it until it is classified. Either it is checked like the others (teach
`@ids` which of the victim's things its `:id` is), or it goes in `@public` (no session on
purpose) or `@open` (it touches only the caller's own data), with the reason.

## End-to-end (web, Playwright)

The suite in `frontend/src/test/e2e` drives the web app in Chromium against a running
stack: signing in, two people messaging (channel and DM), a locked DM after unfriending,
someone outside a server trying to read it, a request from another site (CSRF), joining by
invite link, messages sent while offline, joining and leaving a call, and end-to-end
encryption between two browsers (its worker and store, two tabs of one account, a reload).

**Locally** (the dev stack from `compose.yaml` running, web at http://localhost:5173):

```sh
cd frontend
npx playwright install chromium   # once
npm run test:e2e                  # report: npx playwright show-report
```

- The tests use ten fixed accounts (`e2e_ana` … `e2e_intruso`, password `correct horse
  battery staple`). The first run creates them, so it needs `REGISTRATION=open` on the
  backend; later runs reuse the saved sessions (`frontend/.playwright/auth`, 30 days).
- On an empty database, that first run also needs the setup code from the backend's log:
  `E2E_SETUP_CODE=XXXX-XXXX-XXXX npm run test:e2e`. `e2e_ana` becomes the server's owner.
- Sign-up allows 10 new accounts per IP every 10 minutes and sign-in 20 attempts per
  minute: the suite stays under both. Restarting the backend resets the counters.
- The call test needs the `livekit` service and gives Chromium a fake microphone.
- `PLAYWRIGHT_BASE_URL` points the suite elsewhere.

**On Actions:** Actions → "E2E" → Run workflow (`.github/workflows/e2e.yml`). On which
machine: [self-hosted-runner.md](self-hosted-runner.md).

- It starts a fresh stack with Docker Compose (sign-up open, a new secret), Playwright in
  its official image, everything removed at the end. `compose.e2e.yaml` drops the fixed
  container names and keeps Postgres and LocalStack off the host, so other stacks on the
  machine don't clash. On a self-hosted runner, ports 4000, 5173 and LiveKit's
  (7880–7882) must still be free, so stop a local Dissonance stack before a run.
- A failed run uploads the HTML report as an artifact (7 days).
