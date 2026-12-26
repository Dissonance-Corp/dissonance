# Dissonance

A private, invite-only, self-hosted chat for small groups of friends, in the
style of Discord: servers, text and voice channels, DMs, calls with screen
sharing. The backend is Elixir/Phoenix; the clients are a React web app, a
fully native Rust desktop app, an Electron desktop app, and Android/iPhone
apps. Anyone can run their own instance with one command
(`./dissonance setup`).

> **Status (end of December 2026):** in production at
> [www.dissonance.com.br](https://www.dissonance.com.br). End-to-end
> encrypted messages are built in the server, the web and the native app.
> Federation between instances is built too, but experimental and off by
> default until an independent review.
> The native desktop app ([`desktop-native/`](desktop-native/README.md)) is
> where desktop work happens now; it has every feature of the web client plus
> desktop-only ones (game overlay, push-to-talk, alarm clock). The server is
> released for self-hosted instances as `server-vX.Y.Z` tags
> ([`docs/server-releases.md`](docs/server-releases.md)).

---

## Table of Contents

- [What is built](#what-is-built)
- [Clients](#clients)
- [Technology Stack](#technology-stack)
- [Project Structure](#project-structure)
- [Getting Started](#getting-started)
- [Environment Variables](#environment-variables)
- [Creating the First Admin](#creating-the-first-admin)
- [Running Tests](#running-tests)
- [Releases and CI](#releases-and-ci)
- [Documentation](#documentation)
- [Development Conventions](#development-conventions)
- [License](#license)

---

## What is built

**Accounts and access**
- Username + password accounts (Argon2id, rate limited), with Google sign-in
  as an option. Who may register is set by `REGISTRATION`: single-use invite
  codes (default), `open` or `closed`.
- Two-factor sign-in with an authenticator app, an e-mail code for sign-ins
  from a new device, a sessions screen (last use, sign out of each one),
  blocking users.
- E-mails for password setup and reset and for invites (Resend, or SMTP in
  development).

**Servers and moderation**
- Servers with categories and text, voice and poll channels; a welcome
  channel; invites by code or link; transferring ownership.
- Roles with colors, hierarchy and permissions; several roles per member.
  Both clients only offer the changes the server would accept.
- Kick, ban (with a reason and a bans list), timeouts, slow mode, moving
  people between voice rooms, server-muting or disconnecting someone.
- Moderator view of a member (activity, roles, messages, quick actions).
- Assisted moderation: messages that look wrong go to a review queue for
  the server's moderators, who decide (nothing is deleted by itself).
- Per-server notification settings: mute a server for a while, only
  @mentions or nothing, suppress @everyone and new events.
- Platform roles (Owner, Admin, Support, Member), account suspension, DM
  reports, and an admin panel with analytics (charts by server and period,
  time in voice), users, e-mail allowlist, account invites, an admin log,
  federation, and an "Attacks" tab that shows refused requests and blocks
  addresses. Staff powers require 2FA.

**Chat**
- Messages with replies, reactions ("who reacted"), mentions, edits, pins,
  typing indicator, unread badges and a "NEW" line, per-channel
  notification levels and timed mutes.
- Markdown: headings, quotes, lists, spoilers, code blocks with syntax
  highlighting (rules shared by both clients in `design/markdown/`).
- Per-channel drafts, Up-arrow to edit, slash commands (`/giphy`, `/shrug`,
  `/spoiler`, `/poll`…, rules in `design/commands/`).
- Threads started from a message, with their own side panel.
- Attachments with size limits per type, image optimization (WebP), spoiler
  images, an image viewer with zoom, link previews fetched by the server,
  inline audio and video players. Optionally, attachments open only through
  signed links that expire (`SIGNED_ATTACHMENTS`).
- Emoji picker (Twemoji), custom server emoji, stickers, a GIF picker
  (KLIPY or GIPHY through the server, favorites, the server's own GIFs).
- Polls, search (`from:`, `has:`, `is:pinned`), quick switcher (Ctrl+K),
  focus mode with a catch-up summary, reminders.
- An inbox on the server rail (mentions, replies, reminders, events,
  friend requests), the same on every device.
- A calendar: events from polls with dates, and events people create, with
  invitations to accept or decline.

**Friends and DMs**
- Friends, requests, "Active now", nudges. DMs need a friendship.
- Group DMs (up to 10 people, with a name and an icon). The latest people
  who messaged you show under your servers in the rail.
- Voice and video calls between two friends, from their conversation.
- End-to-end encrypted DMs and group DMs, their files included, with safety
  numbers, an account key that signs your devices, and an encrypted backup
  ([`docs/e2ee.md`](docs/e2ee.md)). The conversation says so when someone's
  devices or account key change.
- Profiles with banner, bio, roles, games, mutual friends and servers;
  cropping your photo before using it; presence with idle detection and
  status shared across devices.
- Game activity (on by default, can be turned off): the desktop apps detect
  the running game (any Steam library game included) and show its icon and
  Steam cover, also among a profile's most played games; World of Warcraft
  characters through an addon, with an Armory view.

**Voice and video** (self-hosted LiveKit)
- Voice rooms in a "stage" layout, cameras, screen sharing with sound,
  watching a live only when you choose to, floating and pop-out lives.
- Noise suppression (WebRTC or the GTCRN AI model), input sensitivity,
  camera background blur, per-user and per-live volume.
- Drawing over a shared screen (pen, laser, eraser, undo), shown while it
  is drawn, with the sharer choosing who may draw.
- Clips: the last 30 seconds of a live, saved or sent to a channel (kept
  on the server for a day).
- Soundboard (up to 100 sounds per server) with trimmer and editing.
- App sounds for 29 moments (calls, lives, mentions, DMs, nudges…) in five
  packs, each event with its own sound, volume and on/off, plus your own
  sound files; kept in your account, the same on web and desktop.
- Casting a shared screen to a TV with Chromecast.
- End-to-end encrypted calls: with a passphrase in a voice channel, and
  in encrypted conversations.
- Native desktop only: push-to-talk and global call shortcuts (one per
  soundboard sound too), call chat and file drops over LiveKit, remote
  control of a shared screen (asked for and allowed each time), an overlay
  over games (who is in the call, notices, a sound wheel, the call's text
  chat on Ctrl+Tab), an alarm clock with timers.

**Everywhere**
- Nine languages (pt-BR, en, es, de, zh-CN, ru, ja, ko, hi) from one
  catalog shared by the web and the native app.
- Themes: built-in ones (dark, light, AMOLED, high contrast, and art themes
  such as Fortress, Glacier, Parchment and Pixel art), a live theme editor,
  and a community gallery to share and try themes. One token set for every
  client (`design/themes/`). Your customization can be exported to a file
  and imported elsewhere.
- Server folders and ordering in the server rail.
- "What's new" after an update, and a guided tour for new accounts.

**Running and hosting**
- `./dissonance setup` installs a self-hosted instance with HTTPS, nightly
  backups and updates to server releases ([`docs/setup-wizard.md`](docs/setup-wizard.md)).
- Federation (experimental, off by default): people of other instances
  join your servers as guests, become friends, exchange DMs and calls
  ([`docs/federation.md`](docs/federation.md)).
- Hosting plans (off by default): an instance can charge for hosting
  servers, with plans, seats, a 3-day trial and supporters who help pay
  ([`docs/hosting-plans.md`](docs/hosting-plans.md)).
- A front page at the domain root, with the desktop downloads.

## Clients

| Client | Folder | Notes |
|---|---|---|
| Web | [`frontend/`](frontend/README.md) | React app served at `/app`. The reference design for the other clients. |
| Native desktop | [`desktop-native/`](desktop-native/README.md) | Rust + egui, no webview. Windows installer, Linux `.deb`/`.tar.gz`, macOS `.dmg` (not notarized). Updates from the Dissonance server. Current focus. |
| Electron desktop | [`desktop/`](desktop/README.md) | The older desktop app: a hardened shell around the hosted web app, so it gets web changes with each deploy. Last released as `desktop-v0.4.2` (30 November 2026). |
| Android / iPhone | [`mobile/`](mobile/README.md) | Capacitor WebView around the hosted web app; push notifications (FCM) on Android. |
| Chromecast receiver | [`cast-receiver/`](cast-receiver/README.md) | Static page the TV loads to play a call's shared screen. |

## Technology Stack

| Layer | Technology |
|---|---|
| Backend | Elixir 1.18 · Phoenix 1.8 · Phoenix Channels · Ecto |
| Database | PostgreSQL 16 |
| Cache / PubSub / limits | Redis 7 |
| File storage | On disk, with an optional copy in S3-compatible storage (LocalStack in development) |
| Voice / video | Self-hosted LiveKit (WebRTC SFU) |
| Web | React 19 · TypeScript · Vite · Tailwind CSS 4 · Radix UI · Zustand · TanStack Query · react-i18next · livekit-client · ECharts (admin charts) |
| Native desktop | Rust · eframe/egui · tokio · LiveKit Rust SDK · cpal · ffmpeg helper for video |
| End-to-end encryption | One Rust crate (`dissonance-e2ee`), used natively by the desktop app and as WebAssembly by the web |
| Electron desktop | Electron · electron-builder · electron-updater |
| Mobile | Capacitor (Android, iOS) |
| Development | Podman · Podman Compose |
| Production | One VPS: `compose.yaml` + `compose.prod.yaml` (backend release, static web build behind Caddy, LiveKit); self-hosted instances add `compose.selfhost.yaml` |

Version pins are in [`.tool-versions`](.tool-versions) (asdf): Erlang/OTP
27.3.4.21, Elixir 1.18.6-otp-27, Node.js 22.14.0. Rust is the latest
stable.

---

## Project Structure

```
/
├── backend/             # Elixir + Phoenix API, websockets, LiveKit tokens
├── frontend/            # React + TypeScript + Vite web client (the reference design)
├── desktop-native/      # Native Rust desktop client (eframe/egui)
├── desktop/             # Electron desktop client
├── mobile/              # Android and iPhone apps (Capacitor)
├── cast-receiver/       # Chromecast receiver page
├── design/              # Shared by every client: themes, emoji, sounds, logo, markdown,
│                        #   command, E2EE and federation cases
├── infra/               # LiveKit, Caddy edge, backups, LocalStack, self-hosting tests
├── docs/                # Deployment, testing, voice, security, E2EE, federation, plans…
├── .github/workflows/   # CI, desktop releases, self-hosting test
├── dissonance           # The self-hosting tool: setup, status, update, logs, backup, restore
├── compose.yaml         # Development stack (Podman Compose)
├── compose.e2e.yaml     # Overrides on top of compose.yaml for the end-to-end tests
├── compose.prod.yaml    # Production overrides on top of compose.yaml
├── compose.selfhost.yaml # A self-hosted instance, on top of the two above
├── .env.example         # Environment variable reference
└── .tool-versions       # asdf version pins
```

---

## Getting Started

**To run an instance for you and your friends** (not to develop):
`git clone` this repository on a Linux machine with Docker and run
`./dissonance setup`. It asks a few questions, gets the HTTPS certificate,
backs up every night and keeps the instance updated; see
[`docs/deployment.md`](docs/deployment.md), "The easy way". The rest of
this section sets up a development environment.

### Prerequisites

**Option A — Podman (recommended)**
- [Podman](https://podman.io/) v5+ with `podman compose`.
- On Windows and macOS, Podman runs in a Linux VM. Once:
  ```bash
  podman machine init
  podman machine start
  ```

**Option B — Local toolchains**
- [asdf](https://asdf-vm.com/) with the `erlang`, `elixir` and `nodejs`
  plugins, plus Podman for PostgreSQL, Redis, LocalStack and LiveKit.
- For the native desktop app: Rust stable (see
  [`desktop-native/README.md`](desktop-native/README.md)).

### First-time Setup

1. **Clone the repository**

   ```bash
   git clone https://github.com/Dissonance-Corp/dissonance.git
   cd dissonance
   ```

2. **Copy and configure environment variables**

   ```bash
   cp .env.example .env
   ```

   At minimum set `SECRET_KEY_BASE` (generate with `mix phx.gen.secret`).
   Google sign-in, e-mail, GIFs and Cast are optional; see
   [Environment Variables](#environment-variables).

3. **Start the environment**

   ```bash
   podman compose up
   ```

   This starts PostgreSQL, Redis, LocalStack (S3), LiveKit, the Phoenix
   backend and the Vite dev server. The first start builds the images and
   takes a few minutes.

4. **Open the application**

   - Web: [http://localhost:5173](http://localhost:5173)
   - Backend API: [http://localhost:4000](http://localhost:4000)
   - LiveKit: `ws://localhost:7880`
   - LocalStack S3: [http://localhost:4566](http://localhost:4566)

   The first account created on an empty server becomes the admin. It
   needs the setup code the backend prints in its log at startup
   (`docker logs dissonance-backend`), typed in the invite code field.

### Running and Stopping

```bash
podman compose up -d                 # start in the background
podman compose logs -f backend       # follow one service's logs
podman compose down                  # stop (data is kept in volumes)
podman compose down -v               # stop AND delete the data (destructive)
```

---

## Environment Variables

All variables are documented in [`.env.example`](.env.example). The most
important:

| Variable | Required | Description |
|---|---|---|
| `SECRET_KEY_BASE` | ✅ | Phoenix secret key (≥ 64 bytes). `mix phx.gen.secret`. |
| `DATA_ENCRYPTION_KEY` | ❌ | Encrypts data at rest (two-factor secrets), apart from `SECRET_KEY_BASE`. ≥ 32 bytes. Old keys go in `DATA_ENCRYPTION_OLD_KEYS` while rotating. |
| `DATABASE_URL` | ✅ | PostgreSQL connection string. |
| `REDIS_URL` | ✅ | Redis connection string. |
| `FRONTEND_URL` | ✅ | Public address of the web app; in production, the only origin allowed to open the websocket. |
| `PUBLIC_URL` | ❌ | Address e-mailed links point at; `https://` in production. Falls back to `FRONTEND_URL`. |
| `S3_ACCESS_KEY` / `S3_SECRET_KEY` / `S3_BUCKET` / `S3_ENDPOINT` / `S3_REGION` | ❌ | Uploads live on disk; with these set, each file is also copied to S3-compatible storage (LocalStack in development). Without the key and secret nothing is copied. |
| `SIGNED_ATTACHMENTS` | ❌ | `true`: message attachments open only through signed links that expire in 24–48 hours. Default `false`. |
| `UPLOAD_SWEEP` | ❌ | Uploaded files nothing refers to any more, after 7 days: `report` (default, only logs them), `delete` or `off`. |
| `E2EE_BACKUP_MAX_BYTES` | ❌ | The most one account may keep in its encrypted backup. Default 100 MB. |
| `FEDERATION` / `FEDERATION_DOMAIN` | ❌ | Federation with other instances: `off` (default), `allowlist` or `open`; and this instance's name for the others (by default the host of `FRONTEND_URL` without `www.`; never change it once the instance federates). See [`docs/federation.md`](docs/federation.md) and [`docs/deployment.md`](docs/deployment.md), section 5. |
| `LIVEKIT_URL` / `LIVEKIT_API_KEY` / `LIVEKIT_API_SECRET` | ✅ | The self-hosted LiveKit server (`infra/livekit`). For the native app on a local stack, use `http://127.0.0.1:7880`. |
| `LIVEKIT_API_URL` | ❌ | Where the backend calls LiveKit's API (moderation). Compose defaults to `http://host.docker.internal:7880`. |
| `LIVEKIT_NODE_IP` | ✅ | IP LiveKit announces for media: the LAN IP in development, the public IP in production. |
| `REGISTRATION` | ❌ | Who may create accounts: `invite` (default), `open` or `closed`. |
| `SERVER_INVITE_SIGNUP` | ❌ | `on`: a chat server's invite link also lets a new person create an account ([`docs/security.md`](docs/security.md), "Registration"). `off` by default. |
| `BILLING` | ❌ | `on` charges for hosting servers: plans with limits, seats to buy ([docs/hosting-plans.md](docs/hosting-plans.md); operator's guide in [docs/deployment.md](docs/deployment.md), section 6). `test` rehearses it with payments that are not real. `off` by default: nothing is limited. |
| `ABACATEPAY_API_KEY` / `ABACATEPAY_WEBHOOK_SECRET` | ❌ | The payment provider's key and webhook secret. Without the key nothing can be bought. A test key (`abc_dev_…`) sells only with `BILLING=test`, a live one only with `BILLING=on`. |
| `BILLING_TERMS_URL` | ❌ | Where you publish the terms of your hosting plans. The apps link to it beside the button that leads to paying. |
| `GOOGLE_CLIENT_ID` / `GOOGLE_CLIENT_SECRET` / `GOOGLE_REDIRECT_URI` | ❌ | Google sign-in. See [`docs/google-oauth-setup.md`](docs/google-oauth-setup.md). |
| `GOOGLE_LOGIN_ENABLED` | ❌ | `true` shows the Google button (needs the variables above). Default `false`. |
| `FIRST_ADMIN_EMAIL` | ❌ | Google account promoted to admin on its first sign-in. |
| `RESEND_API_KEY` / `RESEND_FROM` / `RESEND_WEBHOOK_SECRET` | ❌ | Account e-mails through Resend. Without a key nothing is sent. See [`docs/email.md`](docs/email.md). |
| `SMTP_HOST` / `SMTP_PORT` / `SMTP_TLS` / `SMTP_USERNAME` / `SMTP_PASSWORD` | ❌ | Development alternative to Resend (e.g. Mailpit). |
| `KLIPY_API_KEY` / `GIPHY_API_KEY` / `GIF_PROVIDER` | ❌ | GIF search provider (`GIF_PROVIDER` picks when both have a key). Without one, the picker shows only favorites and the server's GIFs. |
| `FIREBASE_SERVICE_ACCOUNT_JSON` | ❌ | Push notifications for the Android app. |
| `CAST_APPLICATION_ID` / `CAST_RECEIVER_URL` / `LIVEKIT_CAST_URL` | ❌ | Chromecast. See [`docs/cast.md`](docs/cast.md). |
| `DESKTOP_RELEASE_TOKEN` | ❌ | Lets the release workflows upload desktop builds to `/api/desktop/releases`. |
| `SERVER_NAME` | ❌ | Name shown on the desktop start page and in `/health`. |
| `TRUST_PROXY` | ❌ | `true` behind a reverse proxy, so rate limits see real client IPs. |
| `MAX_UPLOAD_BYTES` / `MAX_IMAGE_UPLOAD_BYTES` | ❌ | Upload limits. Defaults 25 MB (any file) and 10 MB (pictures). |
| `MAX_REQUEST_BYTES` | ❌ | Largest body for the desktop releases route (installers). Default 300 MB. |
| `PUBLISH_IP` | ❌ | Host address the backend and web ports are published on; `127.0.0.1` in production behind a proxy. |
| `SESSION_COOKIE_NAME` / `SESSION_MAX_AGE` | ❌ | Session cookie name and lifetime (default 30 days). |

---

## Creating the First Admin

**Password accounts:** on an empty server, the first account created becomes
the admin. Registering it needs the setup code the backend prints in its log
at startup (`docker logs dissonance-backend`, a line starting with
`[Accounts] No accounts yet`), typed in the invite code field. Without it, a
stranger who found a fresh install could create its owner.

**Google sign-in:** set `FIRST_ADMIN_EMAIL` before the first start; that
account becomes admin when it signs in. To promote someone later:

```bash
podman compose exec backend bin/dissonance rpc 'Dissonance.Accounts.promote_to_admin("your-email@gmail.com")'
```

---

## Running Tests

### Backend (Elixir / ExUnit)

The tests need PostgreSQL. Lightest first:

```bash
cd backend

# 1. A throwaway PostgreSQL just for this run (needs the postgres binaries)
scripts/test.sh
scripts/test.sh test/dissonance/accounts_test.exs   # any `mix test` arguments

# 2. Only compose's database (published on port 5433)
podman compose up -d postgres
POSTGRES_HOST=localhost POSTGRES_PORT=5433 scripts/test.sh

# 3. Inside the running backend container
podman compose exec -e MIX_ENV=test backend mix test
```

### Web (Vitest, ESLint, TypeScript)

```bash
cd frontend
npm test              # unit and component tests
npm run lint          # CI fails on any warning
npx tsc -b            # type check
```

### End-to-end (Playwright)

```bash
cd frontend
npm run test:e2e      # needs the stack running
```

CI runs them only on demand (`e2e.yml`, "Run workflow"), with
`COMPOSE_FILE=compose.yaml:compose.e2e.yaml`.

### Native desktop

```bash
cd desktop-native
cargo test -p dissonance-core     # must pass
cargo test -p dissonance-e2ee     # the encryption crate; fails if the web's package is stale
cargo build -p dissonance         # should have no warnings
```

After changing `crates/dissonance-e2ee` or `crates/dissonance-e2ee-wasm`,
rebuild the web's package with `node frontend/scripts/build-e2ee.mjs` and
commit `frontend/src/e2ee/pkg` with the change.

UI changes are checked with the native app's screenshot mode; see
[`docs/testing.md`](docs/testing.md), "For maintainers".

### Electron desktop

```bash
cd desktop
npm ci && npm test
```

What unit tests can't cover (tray, links, updates, screen share…) is the
manual checklist in [`docs/testing.md`](docs/testing.md).

---

## Releases and CI

- The production server fetches `main` by itself every five minutes and
  updates once the merged pull requests' checks passed
  ([`docs/deployment.md`](docs/deployment.md), section 7). GitHub holds no
  key to it. Backend,
  web and Cast receiver CI run on pull requests that touch them;
  `selfhost.yml` sets up a whole self-hosted instance with `./dissonance`
  on pull requests that touch it or the compose files; `ci-workflows.yml`
  checks, on pull requests that touch `.github/`, that every third-party
  action is named by a commit (`.github/scripts/pinned-actions.sh`) and
  that no job sends a fork's pull request to a self-hosted runner
  (`.github/scripts/fork-runners.sh`).
- **Server:** self-hosted instances install and update to `server-vX.Y.Z`
  tags, never to `main`. A PR bumps `version` in `backend/mix.exs` and adds
  the release to [`docs/server-releases.md`](docs/server-releases.md); after
  it merges, the tag goes on `main`.
- **Native desktop:** a PR bumps `version` in `desktop-native/Cargo.toml`;
  after it merges, the tag `native-vX.Y.Z` on `main` runs
  `desktop-release.yml`, which builds Windows and Linux (and macOS, on
  every tag of a public repository), signs each file
  with the project's update key and publishes them to the Dissonance
  server. Installed apps update from there, and install only a build with
  that signature
  ([`docs/desktop-code-signing.md`](docs/desktop-code-signing.md)). What people
  will notice goes in "What's new" ([`docs/whats-new.md`](docs/whats-new.md))
  in the PR that makes the change.
- **Electron desktop:** the tag `desktop-vX.Y.Z` runs
  `desktop-electron-release.yml` (see [`desktop/README.md`](desktop/README.md)).
- Several merged PRs go into one release, for both the server and the apps.
- Where the builds and CI run, and what protects a release's secrets:
  [`docs/self-hosted-runner.md`](docs/self-hosted-runner.md).

---

## Documentation

The docs are in English, each with a Brazilian Portuguese version in
[`docs/pt-BR/`](docs/pt-BR/README.md). [`docs/README.md`](docs/README.md)
has the index and explains how to add a language.

| Document | Description |
|---|---|
| [`docs/deployment.md`](docs/deployment.md) | Production deployment: the easy way (`./dissonance setup`) and the manual one |
| [`docs/setup-wizard.md`](docs/setup-wizard.md) | The setup wizard: its design, and what each command does |
| [`docs/server-releases.md`](docs/server-releases.md) | Server releases: what each changes for whoever runs an instance |
| [`docs/security.md`](docs/security.md) | What protects the server and the users, and where it is in the code |
| [`docs/e2ee.md`](docs/e2ee.md) | End-to-end encrypted messages and calls: the design (built in the server, the web and the native app) |
| [`docs/hosting-plans.md`](docs/hosting-plans.md) | Charging for hosting servers on an instance: plans, seats, supporters (built, off by default) |
| [`docs/whats-new.md`](docs/whats-new.md) | "What's new" after an update, and how to add to it |
| [`docs/federation.md`](docs/federation.md) | Federation between instances: the design (built, experimental, off by default) |
| [`docs/federation-protocol.md`](docs/federation-protocol.md) | Federation between instances: the protocol, as a specification with its cases |
| [`docs/voice-video.md`](docs/voice-video.md) | Voice and video architecture |
| [`docs/livekit-setup.md`](docs/livekit-setup.md) | LiveKit setup |
| [`docs/cast.md`](docs/cast.md) | Casting a shared screen to a TV |
| [`docs/email.md`](docs/email.md) | Transactional e-mail (Resend) |
| [`docs/google-oauth-setup.md`](docs/google-oauth-setup.md) | Google Cloud Console setup for Google sign-in |
| [`docs/mobile.md`](docs/mobile.md) | Building the Android and iPhone apps |
| [`docs/testing.md`](docs/testing.md) | Testing the desktop builds; screenshot mode for maintainers |
| [`docs/desktop-code-signing.md`](docs/desktop-code-signing.md) | Code signing the desktop installers |
| [`docs/self-hosted-runner.md`](docs/self-hosted-runner.md) | Where CI and the builds run: GitHub's machines, or self-hosted runners for a private repository |
| [`docs/windows-quickstart.md`](docs/windows-quickstart.md) | Quick guide: running Dissonance on Windows |
| [`docs/analytics.md`](docs/analytics.md) | Usage numbers in the admin panel |
| [`design/README.md`](design/README.md) | Shared themes, emoji data, markdown and command rules |
| [`CLAUDE.md`](CLAUDE.md) | Working notes: branches, PRs, translations, native UI rules |

---

## Development Conventions

How to report a bug, suggest something or send a change:
[`CONTRIBUTING.md`](CONTRIBUTING.md). Security problems:
[`SECURITY.md`](SECURITY.md).

- **One branch and one pull request per change**, from `main`. Never
  force-push; to fix a conflict, merge `main` into the branch.
- **Commits, PRs, issues and code comments in English.** Commits and PR
  titles have a conventional prefix:
  `feat(desktop): …`, `fix(desktop): …`, `chore: …`, `ci: …`, `docs: …`.
- **No hard-coded UI text** on any client. Every string lives in
  `frontend/src/i18n/catalog/<area>.json` with all nine languages; tests on
  both clients fail if one is missing.
- **The web is the reference design.** A native screen starts from the
  matching React component and is checked with a screenshot.
- **Elixir:** `mix format` on the files you change (not the whole tree),
  Credo defaults, no compiler warnings. **TypeScript:** ESLint +
  Prettier (`npm run format`). **Rust:** `cargo build` with no warnings.
- **Secrets:** never commit `.env`. Rotate any secret committed by accident.
- **Security:** a change to who can see or do what, or to how the apps are
  built and updated, goes into [`docs/security.md`](docs/security.md) in
  the same pull request.
- **Dependencies:** don't add one without a clear reason.

## License

Dissonance is free software, licensed under the
[GNU Affero General Public License v3.0 or later](LICENSE) (AGPL-3.0-or-later).
You may use, study, modify and share it; if you run a modified Dissonance
server for other people, you must offer them the source of your version.
Bundled third-party assets keep their own licenses (e.g. the Inter font,
SIL OFL — `desktop-native/assets/fonts/Inter-LICENSE.txt`).
