# Dissonance backend

The Elixir/Phoenix server every client talks to: a JSON REST API under
`/api`, sign-in under `/auth`, Phoenix Channels over a websocket at
`/socket`, and LiveKit tokens for voice and video. It stores data in
PostgreSQL, uses Redis for PubSub, presence and per-user limits, and keeps
uploads on disk (with an optional copy in S3-compatible storage). It also
talks to other Dissonance instances when federation is on
([`../docs/federation.md`](../docs/federation.md)).

Elixir 1.18.6 / OTP 27.3 and Phoenix 1.8 (pins in [`../.tool-versions`](../.tool-versions)).

## Layout

```
backend/
├── lib/dissonance/           # the domain: one context per area, no HTTP
├── lib/dissonance_web/       # HTTP and websocket layer
│   ├── router.ex             # every route, grouped by pipeline (auth, admin, release token…)
│   ├── controllers/          # one controller per resource
│   ├── channels/             # user_socket, guest_socket + the channel topics
│   └── plugs/                # auth, admin, origin check, request size, rate limits,
│                             #   federation (signed requests), guests, private uploads
├── priv/repo/migrations/     # Ecto migrations (UUID ids everywhere)
├── test/                     # ExUnit: dissonance/ (contexts), dissonance_web/ (controllers, channels)
├── scripts/test.sh           # tests against a throwaway PostgreSQL
├── rel/                      # release start script (production image)
└── Dockerfile                # dev and `prod` targets
```

### Contexts (`lib/dissonance/`)

| Area | Modules |
| --- | --- |
| Accounts and sign-in | `Accounts` (password and Google accounts, sessions, two-factor, trusted devices (forgotten when their session is signed out or revoked), platform roles, suspension), `Blocks`, `Mail` (Resend / SMTP), `DataEncryption` (secrets at rest), `Names` |
| Servers | `Servers` (servers, members, roles, permissions, bans, timeouts, invites, welcome channel, ownership, notification settings), `Channels`, `Rail` (folders and order), `ServerActivity`, `ServerEvents`, `Automod` (assisted moderation: the review queue) |
| Chat | `Messaging` (messages, reactions, pins, read state, search), `Threads`, `DirectMessaging` (DMs and group DMs), `Polls`, `Reminders`, `Calendar` (events from polls and created ones, invitations), `Inbox`, `MessageNotices`, `FocusMode`, `LinkPreviews`, `ChatAccess` |
| End-to-end encryption | `E2EE` (devices, key packages, encrypted conversations and their files, the backup, the account key; [`../docs/e2ee.md`](../docs/e2ee.md)) |
| People | `Friendships`, `Profiles`, `PresenceStatus`, `PresenceVisibility`, `Themes` (themes in the account, community gallery), `AppSounds` (each person's app sounds and sound files) |
| Media | `Storage` (disk, optional S3 copy), `AttachmentLinks` and `PrivateAttachments` (signed links, `SIGNED_ATTACHMENTS`), `UploadSweeper` (`UPLOAD_SWEEP`), `ClipExpiry` (clips last a day), `ImageOptimizer`, `UploadLimits`, `Emojis`, `Stickers`, `Gifs` (KLIPY / GIPHY), `Soundboard`, `GameArt`, `WowArmory`, `WowForeverStatus` (whether the World of Warcraft: Forever servers are up, asked for the apps and cached) |
| Voice | `Voice` (moderation asks LiveKit who is in each room, and checks again whoever joins), `LiveKit` (tokens, webhooks), `DmCalls` (calls between two friends), `LiveThumbnails`, `ScreenCast` (Chromecast) |
| Federation | `Federation` (instance key, peers, signed requests and their outbox, guests, friends, DMs, group DMs, files, calls, typing, presence, reports, signed device lists and group adds; off unless `FEDERATION` is set) |
| Hosting plans | `Plans` (each server's plan and its limits), `Billing` (catalog, seats, supporters, AbacatePay; off unless `BILLING` is set; [`../docs/hosting-plans.md`](../docs/hosting-plans.md)) |
| Platform | `Analytics` (admin charts, daily aggregates), `Reports`, `Security` (the admin panel's "Attacks" tab, blocked addresses), `RateLimit` (per-user limits in Redis, slow mode), `Push` (FCM; a token belongs to the session that registered it), `DesktopReleases` (the desktop builds and their update signatures), `SelfhostCheck` (checks for `./dissonance`) |

### Websocket topics

Connect to `/socket/websocket?vsn=2.0.0&token=<session token>`.

| Topic | Module | What |
| --- | --- | --- |
| `channel:<id>` | `ChannelChannel` | messages, typing, reactions, threads, polls of a server channel |
| `dm:<id>` | `DmChannel` | the same for a DM or group DM |
| `user:<user_id>` | `UserChannel` | events for one person: friends, unread, notifications, server changes |
| `presence:global` | `PresenceChannel` | online status, filtered per viewer (friends and people who share a server) |

People of another instance whose web app is their own instance's (federation
guests) connect to `/socket/guest` instead (`GuestSocket`), with a guest
session's token only.

## Run

With the whole stack (from the repository root):

```bash
podman compose up backend        # also starts postgres, redis, localstack
```

Or locally, with PostgreSQL and Redis from compose:

```bash
cd backend
mix deps.get
mix ecto.setup                   # create + migrate
mix phx.server                   # http://localhost:4000
```

The variables it reads are in [`../.env.example`](../.env.example) and the
root README. The `S3_*` variables are optional: without `S3_ACCESS_KEY` and
`S3_SECRET_KEY` uploads stay on disk only. `GET /health` (also
`/api/health`) reports the server's name, its version and which sign-in
methods it offers; `./dissonance update` reads the version from it.

## Test

```bash
scripts/test.sh                  # throwaway PostgreSQL, no containers
scripts/test.sh test/dissonance/threads_test.exs
POSTGRES_HOST=localhost POSTGRES_PORT=5433 scripts/test.sh   # compose's database
podman compose exec -e MIX_ENV=test backend mix test        # inside the container
```

CI (`ci-backend.yml`) runs `mix test` on pull requests that touch `backend/`
or `design/federation/`.

Format only the files you changed (`mix format path/to/file.ex`): running
`mix format` on the whole tree rewrites files nobody touched.

## Releases

Production deploys every merge to `main`. Self-hosted instances install
`server-vX.Y.Z` tags: a PR titled `chore: server version X.Y.Z` bumps
`version` in `mix.exs` and adds a section to
[`../docs/server-releases.md`](../docs/server-releases.md) (and its pt-BR
twin); the tag goes on `main` after it merges.

## Adding a feature

Features land here first, then on the web, then on the native app, one PR
each. A new feature is usually a migration, a context function with its
tests, a controller or channel event, and a line in
[`../docs/security.md`](../docs/security.md) when it changes who can see or
do what.
