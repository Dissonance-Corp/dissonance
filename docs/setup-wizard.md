# Setup wizard: design

**English** · [Português (Brasil)](pt-BR/setup-wizard.md)

**Status:** the decisions of section 2 were taken on 2026-11-18, all as
recommended. **Built:** all seven steps of section 8. `./dissonance setup`
sets up a working instance, `status`, `update` and `logs` run it across
server releases, it is backed up every night and restored onto another
machine with `restore`, it checks from outside that the instance can be
reached, and [deployment.md](deployment.md) starts with it. Section 9 lists
what comes later. It details [federation.md](federation.md), section 17.3.

A program that sets up a Dissonance instance on a machine, with the
practices of federation.md section 17.2, so that nobody has to read
[deployment.md](deployment.md) to get them right. It is for someone with a
small VPS, a PC at home or a small board, who can open a terminal and paste
a command, but has never run Phoenix, LiveKit or Caddy.

## 1. What it does

```
$ git clone https://github.com/…/dissonance && cd dissonance
$ ./dissonance setup
```

1. **Asks**, one question at a time, each with a default:
   - where it runs: a VPS, a PC at home, a small board;
   - the domain (`chat.example.com`) and an e-mail address for the
     certificate (Let's Encrypt);
   - who may register: `invite` (default), `open`, `closed`
     (`SERVER_INVITE_SIGNUP=on`, added to the `.env` by hand, also lets chat
     servers' invite links create accounts: [security.md](security.md));
   - the instance's name;
   - federation: `off` (default), `allowlist`, `open`, with what each means;
   - where backups go (section 5).
2. **Checks**, and explains each failure in plain words with what to do:

   | Check | How |
   | --- | --- |
   | Docker with Compose v2, or Podman 5 with `podman compose` | `docker compose version` / `podman compose version` |
   | Memory and disk | `/proc/meminfo`, `df`; minimums measured in step 1 of section 8 |
   | Ports 80, 443, 7881/tcp, 7882/udp free on this machine | `ss -lntu` |
   | The domain points at this machine | the domain's A/AAAA records against this machine's public address |
   | This machine's public address | asked of an outside service when the person agrees (decision 4); otherwise the public address on the machine's own interfaces (a VPS), or typed in (at home) |
   | Behind CGNAT | the router's address is in `100.64.0.0/10`, or differs from the public one |
   | Reachable from outside on 443 and 7881 | only if the person agrees: an outside check connects back (decision 4) |

   A failed check stops the setup, except "reachable from outside", which
   can be skipped (a VPS behind a provider firewall still being opened).
3. **Writes**, in the folder it runs from:
   - `.env` with new secrets, mode `600` (section 4), and this machine's
     public address for LiveKit (`LIVEKIT_NODE_IP`);
   - the backup configuration (section 5).

   The stack itself, `compose.selfhost.yaml`, is a file of the repository
   (section 3), not written by the wizard.
4. **Starts** the stack, waits for `/health`, and shows:
   - the address of the web app;
   - the **setup code** for the first account (the one the backend writes to
     its log, `Accounts.setup_code/0`);
   - the backup's recovery passphrase, **once**, with what it is for.

Other commands, all in the same program:

| Command | What it does |
| --- | --- |
| `./dissonance status` | Containers, `/health`, certificate expiry, last backup, free disk |
| `./dissonance update` | Moves to the next release (decision 3), rebuilds or pulls (decision 2), restarts; the database migrates on start |
| `./dissonance backup` | A backup now |
| `./dissonance restore` | Restores the newest backup into a fresh clone on a new machine: only where the backups are and the passphrase are asked |
| `./dissonance logs` | The backend's log, for asking for help |

It speaks English, or Portuguese when the system does (`LANG`), like
these docs. It never sends anything anywhere unless the person asked: no telemetry, no
account with the project. The only call out is the optional reachability
check, and the program says what it sends before it does.

It is **not** a page served by a fresh install: an instance waiting on the
internet to be set up is the race the setup code exists to stop
([security.md](security.md), section 1).

## 2. Decisions

Taken on 2026-11-18, all four as recommended (the first option of each).

1. **What it is written in.**
   - **POSIX shell script in the repository** (`./dissonance`), recommended.
     It runs wherever Docker runs, needs nothing installed, and the person
     can read what it does. It is checked with ShellCheck, and with an
     end-to-end test in a container (section 8).
   - A Rust binary: better errors and tests, but it has to be built for each
     platform and published, and a person can't read it before running it as
     root.
   - An Elixir release command: needs the backend built before the first
     question.
2. **Where the images come from.**
   - **Built on the machine, as production does today** (recommended for the
     first version). It needs no new CI and no registry. A build takes a
     while and needs more memory than running; on a small board it may not
     fit (measured in step 1).
   - Prebuilt images, published by the release workflow to the GitHub
     Container Registry for amd64 and arm64. Setup in a minute, small boards
     work, but each release then builds four images (the arm64 ones under
     emulation or on an arm64 runner), which costs runner time, and the
     registry is public once the repository is.
3. **What an update moves to.**
   - **Server releases**: a tag `server-vX.Y.Z` on `main`, cut like the
     native ones (several merged PRs at a time), with notes saying what an
     operator has to do (recommended). `update` moves to the newest tag and
     never to a half-finished `main`.
   - Following `main`, as the production server does: every merge reaches
     every instance, including what was merged an hour ago.
4. **The outside checks** (this machine's public address, and whether 443
   and 7881 are reachable).
   - **A small route on the project's own instance** (recommended):
     `GET /api/selfhost/ip` answers the caller's address; `POST
     /api/selfhost/reach {domain}` connects back to that domain on 443 and
     7881 and says what worked, limited per IP. The person is asked before
     each one, and told that it tells www.dissonance.com.br their address.
     What that instance answers is another machine's word, and it ends up in
     `.env` and in commands run as root, so the wizard takes one value from
     an answer (not one per line), only letters, digits, dots, dashes and
     underscores of it, and an address only when the whole value is an IPv4
     address. It writes `.env` without building a sed program from a value
     (`set_env`). `infra/selfhost-test/unit.sh` runs these functions against
     answers written to do harm.
   - A third-party service for the address (ifconfig.me and the like), and
     no reachability check: the person is told how to test it from a phone
     on mobile data.

The rest of the page follows these answers.

## 3. The stack it writes

`compose.yaml` + `compose.prod.yaml` + `compose.selfhost.yaml`, the last one
in the repository, reading the `.env`:

- **An `edge` service: Caddy on ports 80 and 443**, getting and renewing the
  certificate by itself (Let's Encrypt, the e-mail given). It stands in for
  the Caddy that the production VPS runs outside the stack, and proxies
  everything to the frontend's Caddy, unchanged. HSTS stays where it is.
- **Nothing else published:** the backend and the frontend bind to
  `127.0.0.1` (`PUBLISH_IP`), and Postgres already does. Docker's published
  ports skip `ufw`, so binding is what keeps them off the internet.
- **No LocalStack.** Uploads live on disk (`backend/priv/static/uploads`);
  S3 is only a best-effort copy. A small backend change makes the copy off
  when `S3_ENDPOINT` is empty, instead of failing quietly, and lets the
  `S3_*` variables be absent.
- **LiveKit** on the host network with production's config, the public
  address in `LIVEKIT_NODE_IP`, `LIVEKIT_URL=wss://<domain>` (the `/rtc`
  route), and the firewall rules printed for 7881/tcp and 7882/udp.
- **`restart: unless-stopped`** everywhere, so the instance comes back after
  a reboot once Docker does (the wizard enables the Docker service).

## 4. The `.env`

Everything the backend refuses to start without, and nothing it doesn't
need:

| Variable | Value |
| --- | --- |
| `SECRET_KEY_BASE` | 64 random bytes, hex |
| `DATA_ENCRYPTION_KEY` | 32 random bytes, hex (at least 32, `runtime.exs`) |
| `LIVEKIT_API_KEY`, `LIVEKIT_API_SECRET` | a random name, and 32 random bytes hex (`LiveKit.Credentials` refuses the dev pair and shorter secrets) |
| `POSTGRES_PASSWORD`, `DATABASE_URL` | random, and the address with it (the compose default has a fixed password) |
| `FRONTEND_URL`, `PUBLIC_URL`, `APP_URL` | `https://<domain>` |
| `REGISTRATION`, `SERVER_NAME` | the answers |
| `FEDERATION`, `FEDERATION_DOMAIN`, `SOURCE_URL` | the answers; the domain is final once it federates |
| `TRUST_PROXY` | `true` |
| `PUBLISH_IP` | `127.0.0.1` |

Secrets come from `/dev/urandom` (`od` or `openssl rand` when present). The
`.env` is never overwritten: running `setup` again on a configured folder
offers only `status` and `update`.

## 5. Backups

**restic**, in a container, every night at a time chosen at random at
setup (so not every instance hits a shared destination at once):

- **What:** a `pg_dump` of the database, the uploads folder, and the `.env`
  (which holds `DATA_ENCRYPTION_KEY`, without which the federation key and
  the two-factor secrets are lost).
- **Where:** a folder (another disk, mounted), or any S3-compatible bucket
  (Backblaze B2, Cloudflare R2…). restic encrypts before anything leaves
  the machine. An SFTP server comes later: it needs an SSH key handed to
  the backup container.
- **How:** a `backup` service in `compose.prod.yaml`
  (`infra/backup`: `postgres:16-alpine`, so `pg_dump` matches the
  database, and restic), waiting for `BACKUP_TIME`. `update` makes one
  before it switches releases, since migrations only go forward.
- **The passphrase** is 30 characters of Crockford base32 (150 bits) in
  groups of five, generated and shown once; the wizard asks the person to
  store it in their password manager and type its last four characters
  back. It is also in the `.env`, which the nightly backups need, and which
  is itself in every backup: so **where the backups are and the passphrase
  are all a restore needs**.
- **Kept:** 7 daily, 4 weekly, 6 monthly (`restic forget --prune`).
- `status` shows the last backup and warns after two days without one, or
  when the last one failed.
- **Restore**, in a fresh clone on the new machine: the backup image alone
  (no `.env` yet, so no compose) reads back the `.env`, the uploads and the
  dump; LiveKit gets the new machine's address; the dump goes into the
  empty database before the backend first starts; then the instance starts
  as at setup. The domain has to be pointed at the new machine; it starts
  anyway and answers once it does.

## 6. At home

- **Behind CGNAT** the first version stops and explains: the instance can't
  be reached, and the fix is a tunnel through a small VPS (WireGuard), which
  comes in a later version (section 9). Cloudflare Tunnel and the like are
  not offered: they end TLS on their machines (federation.md, section 17.2).
- **Port forwarding**: the wizard can't open the router; it prints which
  ports to forward (80, 443, 7881/tcp, 7882/udp) to which address on the
  local network, and checks again.
- **A changing home address**: the domain must follow it. The wizard
  explains dynamic DNS and checks that the name points here; it doesn't set
  up a dynamic DNS client itself.
- **The home's address is visible** to everyone who uses the instance. The
  wizard says so when it runs at home.

## 7. Platforms

- **Linux** with Docker or Podman: Debian/Ubuntu, Fedora, Arch, on amd64.
- **arm64** (Raspberry Pi 4/5 with 4 GB or more): the build fits in 2 GB
  (step 1), and the whole end-to-end test passes on arm64 under QEMU
  (`SELFHOST_TEST_PLATFORM=linux/arm64 infra/selfhost-test/run.sh`). Not
  yet tried on a real board, whose first build will take a while.
- **Windows** through WSL 2 with Docker Desktop or Podman: the same script.
  A PC that sleeps or reboots for updates takes the instance down with it;
  the wizard says so.
- macOS: not a target (an instance needs a machine that stays on).

## 8. Order of work

1. **Measure.** Done on amd64 (2026-11-18), building in containers limited
   to 2 CPUs and a memory cap, without swap:

   | Cap | Frontend (`npm ci` + build) | Backend (deps + release) |
   | --- | --- | --- |
   | 2 GB | 69 s, peak 1.9 GiB (page cache included) | 70 s, peak 1.0 GiB |
   | 1.5 GB | Node aborts | fits |
   | 1 GB | Node aborts | fits |

   Running, the whole stack takes about 290 MiB (backend 160, Postgres 79,
   the rest under 16 each); the images about 1 GB. So the checks ask for
   **2 GB of memory with swap** and **8 GB of free disk** (images, build
   cache, room for the database and uploads). The CPU was a desktop one
   (Ryzen 7 5700X): a small VPS builds several times slower.

   The same builds as **arm64**, under QEMU on that machine (so far slower
   than a real board, but the memory is the board's): the frontend in
   771 s with a peak of 2 GiB (page cache included), the backend in 497 s
   with 1.2 GiB. Both fit in 2 GB. Redis refused to start there until it
   was told to ignore its check for an arm64 kernel bug that only touches
   background saves, which this Redis never does (`compose.yaml`).
2. **The stack:** `compose.selfhost.yaml` (edge Caddy, no LocalStack,
   bindings), the S3 change in the backend, LiveKit's self-hosted config.
   Tested by hand on a VM with a real domain.
3. **`setup`:** questions, checks, `.env`, start, setup code. ShellCheck
   clean. Done; the test is `infra/selfhost-test/run.sh`, with a
   `*.localhost` domain (Caddy's own certificate) instead of Pebble, run by
   `.github/workflows/selfhost.yml`. An end-to-end test runs the wizard non-interactively
   (`--answers file`) in a Debian container with Docker inside, against a
   local ACME server (Pebble) instead of Let's Encrypt, and signs in with
   the setup code. It runs on the self-hosted Linux runner, only when the
   wizard or the compose files change.
4. **`status`, `update`, `logs`**, with server release tags (decision 3).
   Done. `setup` installs the newest `server-vX.Y.Z` tag (or `RELEASE`)
   instead of `main`. `update` fetches the tags, shows the notes of the
   releases in between ([server-releases.md](server-releases.md)), asks
   (or `--yes`), refuses when tracked files were changed here, checks out
   the tag, and hands over to that release's own `./dissonance`, which
   rebuilds, restarts and checks that `/api/health` reports the tag's
   version. Going back is restoring a backup: migrations only go forward.
   The end-to-end test installs one release of two and updates to the
   other.
5. **Backups:** `backup` and `restore`, and the restore test (back up,
   wipe, restore on a fresh container, sign in, read a message). Done: the
   end-to-end test uploads a file and makes a server, backs up, removes the
   instance with its database and folder, restores into a new clone, signs
   in and finds both.
6. **The outside checks** (decision 4), on the backend and in the wizard.
   Done. `GET /api/selfhost/ip` and `POST /api/selfhost/reach {domain}`
   (`Dissonance.SelfhostCheck`) answer on any instance unless
   `SELFHOST_CHECKS=off`; how they are guarded is in security.md, section 4.
   The wizard asks first (`OUTSIDE_CHECKS`; yes by default when someone
   sees the question, no from an answers file that doesn't say), keeps the
   answer in `.env`, takes the address from it, and after `setup` and
   `restore`, and in every `status`, says whether HTTPS and LiveKit's
   7881/tcp answer from outside and what to do when they don't. 7882/udp
   can't be checked from outside this way.
7. **Docs:** deployment.md gets "the easy way" at the top, pointing to the
   wizard; the manual way stays below it. en + pt-BR. Done, and the README
   points to it for anyone who wants an instance rather than to develop.

Each step is a PR. Steps 2 and 3 are the first usable version.

## 9. Not in the first version

- The WireGuard tunnel through a VPS, for homes behind CGNAT: its own
  design (who runs the VPS side, how keys are exchanged).
- Prebuilt images, if decision 2 starts with building on the machine.
- A dynamic DNS client.
- Mail: the wizard leaves `RESEND_API_KEY` and `SMTP_*` empty and says what
  doesn't work without them (password reset e-mails); `invite` sign-up
  works without mail.
- Moving an existing manual install under the wizard.
