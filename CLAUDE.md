# Notes for Claude Code sessions

Dissonance is a self-hosted Discord-like chat. The repository is
`Dissonance-Corp/dissonance` on GitHub (an organization).

| Folder | What |
| --- | --- |
| `backend/` | Elixir/Phoenix API + websockets (Postgres, Redis, LiveKit for voice) |
| `frontend/` | Web client (React + Vite). The **reference design** |
| `desktop-native/` | Native desktop client (Rust, egui/eframe, LiveKit Rust SDK). Current focus |
| `desktop/` | Older Electron desktop client |
| `design/themes/` | Color tokens shared by web and native |
| `docs/` | Deployment, testing, voice, signing, self-hosted runner |

## How we work

- One branch and one pull request per change, branched from `main`. The
  owner (Paulo Gabriel, `paulonotz0r`) reviews and merges; don't merge PRs
  yourself.
- Commit messages, PR titles/bodies, issues and code comments are in
  **English**. Commits and PR titles have a conventional prefix:
  `feat(desktop): …`, `fix(desktop): …`, `chore(desktop): …`, `ci: …`,
  `docs: …`. PR bodies: what changes, what was tested (and what wasn't).
- Never force-push. To fix a PR conflict, merge `main` into the branch.
- When one PR needs another that isn't merged yet, branch from the other
  PR's branch and say so in the body ("merge #N first").

## Text and translations

- No hard-coded UI text, on either client. Every string lives in
  `frontend/src/i18n/catalog/<area>.json` as `"key": {"pt-BR": …, "en": …}`
  with all nine languages (pt-BR, en, es, de, zh-CN, ru, ja, ko, hi) and
  `{name}` placeholders. The web reads it with `t()` (react-i18next); the
  native app bakes the same files in (`build.rs`) and reads them with
  `crate::i18n::t` / `tf`. Tests on both sides fail if a language or a
  placeholder is missing.

## Docs

- `docs/<name>.md` is in English (the reference); `docs/pt-BR/<name>.md` is
  the same page in Portuguese, with the same file name. Line 3 of each is
  the language switch. A change to one goes to the other in the same PR.
  Details and how to add a language: `docs/README.md`.

## Native desktop UI (`desktop-native/`)

- The web client is the reference. Before changing a screen, read the
  matching React component in `frontend/src/components` and port its
  layout, sizes and colors. Visual parity is how changes are judged.
- Shared pieces: `crates/dissonance/src/widgets.rs` (buttons, fields,
  menus, avatars) and `views/frame.rs` (settings rail, colored page header,
  profile cover, save bar). Reuse them rather than drawing new variants.
- Icons are Lucide glyphs in `icons.rs`. Take codepoints from lucide-static
  **0.501.0** `font/info.json`; never guess them.
- Check every UI change with the **screenshot mode** (signed-in screens
  against a local backend): environment variables and screen names are in
  `docs/testing.md`, "For maintainers". Build, capture, look at the PNG.
- `cargo test -p dissonance-core` must pass; `cargo build -p dissonance`
  should have no warnings.
- After changing `crates/dissonance-e2ee` or `crates/dissonance-e2ee-wasm`,
  rebuild the web's package (`node frontend/scripts/build-e2ee.mjs`) and
  commit `frontend/src/e2ee/pkg` in the same PR. `cargo test -p
  dissonance-e2ee` fails while it is stale, and the release build runs it.

## Releases (native)

- Batch several merged PRs into one release. Don't suggest a tag after
  every PR: only when a set of changes is done, or for an urgent fix.
- To release: a PR that bumps `version` in `desktop-native/Cargo.toml` (and
  `Cargo.lock`), titled `chore(desktop): version X.Y.Z`. After it's merged,
  tag `native-vX.Y.Z` on `main`. Installed apps compare their own version
  with the server's, so never tag without the bump.
- `desktop-release.yml` builds and publishes to the Dissonance server
  (`/api/desktop/releases`). Check afterwards with
  `curl "https://www.dissonance.com.br/api/desktop/releases/native/latest?platform=windows-x86_64&kind=installer&channel=stable"`.
  For Linux use `platform=linux-x86_64` with `kind=package` (the `.deb`)
  and `kind=archive` (the `.tar.gz`); `kind=installer` doesn't exist there.
- Re-running a failed job uses the workflow file as it was at the tag, so
  a fix merged later doesn't reach that release's re-run.
- What people notice in a release goes in "What's new" (`docs/whats-new.md`):
  add it in the PR that makes the change.
- **Where jobs run** (`docs/self-hosted-runner.md`): in a public repository,
  all on GitHub's machines (free), and a release tag waits for a
  maintainer's approval (environment `release`). In a private one, Actions
  minutes are limited: jobs run on the owner's PC (Windows, and Linux in
  WSL) and wait in the queue while it is off. There, the variables
  `HOSTED_CI`, `HOSTED_LINUX`, `HOSTED_WINDOWS` and `RELEASE_MACOS` =
  `true` use GitHub's (`gh variable list` says which are on), and don't add
  workflows or triggers that run often there.
- Every `runs-on` that names `self-hosted` must send a public repository to
  GitHub's machines (`.github/scripts/fork-runners.sh` checks it).

## Releases (server)

- Self-hosted instances (`./dissonance`, `docs/setup-wizard.md`) install
  and update to `server-vX.Y.Z` tags, never to `main`. Batch merged PRs,
  as for native releases.
- To release: a PR titled `chore: server version X.Y.Z` that bumps
  `version` in `backend/mix.exs` and adds a `## X.Y.Z` section to
  `docs/server-releases.md` and `docs/pt-BR/server-releases.md` (what an
  operator must do first, then what changed). After it's merged, tag
  `server-vX.Y.Z` on `main`. `update` checks `/api/health`'s version
  against the tag, so never tag without the bump.
- The production server updates itself from `main`: it looks every five
  minutes and takes a merge once its checks passed
  (`infra/deploy/follow-main.sh`, `docs/deployment.md` section 7).

## Local setup

- Backend stack: `compose.yaml` (Postgres, Redis, LiveKit, backend).
  Backend tests: `MIX_ENV=test mix test` inside the backend container.
  The `S3_*` variables are optional: without `S3_ACCESS_KEY` and
  `S3_SECRET_KEY` nothing is copied to S3 (uploads live on disk). For the
  desktop app to join voice, set
  `LIVEKIT_URL=http://127.0.0.1:7880`.
- Demo data for screenshots: users ana / bruno / carla / dani (password
  `correct horse battery`) and a server "Gaming Night", created through the
  API (`/auth/password/register`, `/api/servers`, …). Log in with
  `POST /auth/password/login` and `{"username": "ana", …}`; the `token` field
  is the screenshot session token.
- Linux build of the native app needs clang ≥ 21 and the GTK/ALSA/X11/
  Wayland development packages listed in `desktop-release.yml` ("Linux
  build dependencies").

## Agent skills

### Issue tracker

Issues live in GitHub Issues on `Dissonance-Corp/dissonance` (`gh` CLI). See `docs/agents/issue-tracker.md`.

### Triage labels

The five default labels: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: one root `GLOSSARY.md` and `docs/adr/`, both created when first needed. See `docs/agents/domain.md`.
