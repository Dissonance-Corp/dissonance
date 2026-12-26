# Production Deployment Guide (Dissonance)

**English** · [Português (Brasil)](pt-BR/deployment.md)

This guide covers preparing and deploying Dissonance on a server or cloud provider (VPS, AWS, DigitalOcean, Hetzner, etc.).

---

## The easy way: `./dissonance setup`

For an instance of your own (for you and your friends), the setup wizard
does what the rest of this page explains: it asks a few questions, checks
the machine, writes the configuration with new secrets, gets the HTTPS
certificate, backs up every night, and keeps the instance updated. Its
design is [setup-wizard.md](setup-wizard.md).

**What you need**

- A Linux machine that stays on: a small VPS or a PC at home (amd64).
  Windows works through WSL 2. A board such as a Raspberry Pi 4/5 (arm64,
  4 GB or more) passes the wizard's tests under emulation, but hasn't been
  tried for real yet; its first build takes a while.
- Docker with Compose v2 (or Podman 5 with `podman compose`), and `git`.
- About 2 GB of memory (swap counts: the build needs it, running takes
  about 300 MB) and 8 GB of free disk.
- A domain (or subdomain) whose A record points at the machine, and ports
  80, 443, 7881/tcp and 7882/udp open in the firewall, or forwarded on the
  router at home. A connection behind CGNAT can't host yet.

**Set it up**

```bash
git clone https://github.com/Dissonance-Corp/dissonance.git
cd dissonance
./dissonance setup
```

It asks where it runs, the domain, an e-mail for the certificate, the
instance's name, who may sign up, federation (`off` by default), where
backups go (a folder on another disk, or an S3-compatible bucket), and
whether it may ask www.dissonance.com.br for this machine's address and
check it from outside (that site then learns the address). Every question
has a default. It installs the newest server release, not the development
branch. At the end it shows:

- the address of the web app, and the **setup code**: create the first
  account with it in the invite code field, and that account owns the
  instance;
- the **backups' passphrase**, once: keep it in your password manager.
  With it and where the backups are, `./dissonance restore` brings
  everything back on another machine.

The wizard writes only `.env` (mode 600) and never overwrites it. It sends
nothing anywhere except the outside check, and only if you agree.

**Day to day**

| Command | What it does |
| --- | --- |
| `./dissonance status` | The release (and whether a newer one is out), whether the instance answers over HTTPS and from outside, the certificate, the last backup, free disk, the containers |
| `./dissonance update` | Shows what the newest release changes ([server-releases.md](server-releases.md)), backs up, moves to it and restarts |
| `./dissonance backup` | A backup now (one runs every night anyway) |
| `./dissonance logs [SERVICE]` | The last lines of the backend's log (or another service's), for asking for help |
| `./dissonance restore` | On a new machine, in a fresh clone: the newest backup, with the same domain (point it at the new machine) |

**What it sets up differently from the manual way below:** the HTTPS
proxy (Caddy) runs inside the stack and gets the certificate itself
(`compose.selfhost.yaml`); there is no LocalStack, since uploads live on
disk; the backend and the web app listen on the machine only, so just 80,
443 and LiveKit's ports face the internet; and a `backup` service runs
every night. Federation, once on, is run as in section 5.

The rest of this page is the manual way, which the project's own server
uses. It updates itself from `main` (section 7).

---

## 1. Differences between Development and Production

| Resource | Development (Local) | Production |
|---|---|---|
| **Web protocol** | HTTP (`http://localhost:5173`) | **HTTPS** required (Let's Encrypt / Certbot / Cloudflare) |
| **Frontend** | Vite Dev Server (port 5173) | Static build (`npm run build`) served by Caddy in `frontend/Dockerfile` (target `prod`), wired in by `compose.prod.yaml` |
| **Object Storage (S3)** | LocalStack S3 (`http://localstack:4566`) | None by default (uploads live on disk); optionally a copy in AWS S3, Cloudflare R2 or MinIO with TLS |
| **LiveKit SFU** | LocalHost (`ws://localhost:7880`) | Dedicated domain (`wss://livekit.yourdomain.com`) with TURN |
| **Google OAuth** | Redirect to `localhost:4000` | Redirect to `https://api.yourdomain.com/auth/google/callback` |

`compose.yaml` on its own is the development environment. The server starts with both files (the updates in section 7 already do this):

```bash
docker compose -f compose.yaml -f compose.prod.yaml up -d --build
```

The production frontend is an image with the site already built and an internal Caddy (`frontend/Caddyfile`, port 5173) that compresses (zstd/gzip), caches `assets/` and `emoji/` for 1 year, revalidates only `index.html` and proxies `/api`, `/auth`, `/socket`, `/uploads` (backend) and `/rtc` (LiveKit). The host's Caddy (HTTPS) still points to `127.0.0.1:5173`, for every path including the root: the front page lives at `/` (the internal Caddy serves `home.html` there and sends the old `/app/home.html` to `/`), so the host's Caddy must not redirect `/` to `/app/`. Frontend changes only show up after a new deploy (the image is rebuilt).

---

## 2. Production Environment Variables

Create a secure `.env.prod` file on the server:

```bash
# Server & Secrets
SECRET_KEY_BASE="generate_a_secure_64_byte_key_with_mix_phx_gen_secret"
# Encrypts the two-factor secrets and the federation key. It is separate from SECRET_KEY_BASE: changing that one only
# signs everyone out. Generate it with mix phx.gen.secret and keep it; to change it, put the old one
# in DATA_ENCRYPTION_OLD_KEYS (comma-separated) until everyone has signed in again.
DATA_ENCRYPTION_KEY="generate_another_key_with_mix_phx_gen_secret"
APP_URL="https://api.yourdomain.com"
FRONTEND_URL="https://yourdomain.com"
FIRST_ADMIN_EMAIL="your-admin-email@gmail.com"

# Account e-mail (set/reset password, invites) through Resend: see docs/email.md.
# Without RESEND_API_KEY no e-mail goes out (the app keeps working).
# PUBLIC_URL must be https:// (the backend refuses to start in production otherwise).
PUBLIC_URL="https://www.dissonance.com.br"
RESEND_API_KEY="re_..."   # Resend dashboard -> API Keys ("Sending access" permission)
RESEND_FROM="Dissonance <noreply@dissonance.com.br>"
RESEND_WEBHOOK_SECRET="whsec_..."  # optional, tracks deliveries (docs/email.md)

# Database & Cache
DATABASE_URL="ecto://dissonance:YOUR_STRONG_PASSWORD@postgres:5432/dissonance_prod"
REDIS_URL="redis://:YOUR_REDIS_PASSWORD@redis:6379/0"

# Google OAuth 2.0
GOOGLE_CLIENT_ID="your-google-client-id.apps.googleusercontent.com"
GOOGLE_CLIENT_SECRET="your-google-client-secret"
GOOGLE_REDIRECT_URI="https://api.yourdomain.com/auth/google/callback"

# Storage S3 / R2: optional. Uploads live on disk (backend/priv/static/uploads); with these
# set, each new one is also copied to the bucket (which must exist; files uploaded before are
# not sent). Without the two keys nothing is copied, nor with S3_ENDPOINT on LocalStack
# (development only). A copy that fails never fails the upload: the backend's log says
# "[Storage] S3 copy of ... failed" and why.
S3_ACCESS_KEY="your-access-key"
S3_SECRET_KEY="your-secret-key"
S3_BUCKET="dissonance-uploads-prod"
S3_REGION="us-east-1"
# Only for MinIO, Cloudflare R2 and the like (without it, Amazon S3 in S3_REGION): S3_ENDPOINT="https://your-r2-id.r2.cloudflarestorage.com"

# Desktop app updates: the release workflow publishes the builds to this
# server (POST /api/desktop/releases) and installed apps fetch the new
# version from here. Generate a long secret and store the same value on GitHub as
# DESKTOP_RELEASE_TOKEN (with DESKTOP_RELEASE_URL = this server's public URL).
# The token only lets builds be stored here: the native app installs one only when
# the release job signed it (docs/desktop-code-signing.md, "The update signature").
DESKTOP_RELEASE_TOKEN="a-long-secret"
# Ceiling for a whole request (the retired Electron app's installer was
# ~120 MB, which is why the default is 300 MiB); chat attachments are still limited by
# MAX_UPLOAD_BYTES. If there is a reverse proxy in front (nginx etc.), its body
# limit also has to allow this (nginx: client_max_body_size 300m).
MAX_REQUEST_BYTES=314572800

# LiveKit WebRTC
LIVEKIT_URL="https://livekit.yourdomain.com"
LIVEKIT_API_KEY="your-livekit-api-key"
LIVEKIT_API_SECRET="your-strong-livekit-api-secret"

# GIF search in the picker (the Tenor API shut down in June 2026).
# KLIPY (https://partner.klipy.com, free; requires the "Search KLIPY" placeholder
# in the search box, which the app already shows) or GIPHY (https://developers.giphy.com; the
# free beta key has ~100 searches/hour — the server keeps the responses for
# 10 min in Redis to stretch that). Without a key, search disappears and the picker
# still has favorites and the GIFs already posted on the server.
KLIPY_API_KEY=""
GIPHY_API_KEY=""
# With both keys, which one to use: klipy | giphy
GIF_PROVIDER=""

# Assisted moderation (server owners turn it on in Server settings > Assisted moderation).
# Local rules always run (banned words, scam links, spam, mass mentions). With this key,
# messages the rules find suspect are also read by Claude (Anthropic API), with the few
# messages before them; only those messages leave your server. At most 200 per server an
# hour. Without the key, servers that turn it on get the rules alone.
ANTHROPIC_API_KEY=""
# The model it uses (default claude-opus-5-5; claude-haiku-5-5 costs much less).
AUTOMOD_MODEL="claude-opus-5-5"

# Federation with other Dissonance instances (section 5; experimental).
# off (default): nothing changes. allowlist: only the instances added in the admin panel.
# open: any instance, except the blocked ones.
FEDERATION="off"
# This instance's name for the others. Default: the host of FRONTEND_URL without "www.".
# Never change it once the instance federates: every address and remembered key points at it.
FEDERATION_DOMAIN=""
# Where this instance's source code is (the card other instances read shows it; AGPL).
SOURCE_URL="https://github.com/..."
# Where apps of other instances reach this instance's LiveKit for calls hosted here, when
# LIVEKIT_URL is an internal address. Default: this instance's own address (LiveKit behind
# the same proxy).
LIVEKIT_PUBLIC_URL=""

# Outside checks for people setting up their own instance with ./dissonance: the address they
# call from, and whether their domain answers from outside (docs/security.md, section 4).
# On by default; off answers 404.
SELFHOST_CHECKS="on"
```

---

## 3. PostgreSQL Database Backup and Restore

### Manual Backup
```bash
# Dump the database inside the container
podman compose exec postgres pg_dump -U dissonance dissonance_prod | gzip > backup_dissonance_$(date +%Y%m%d_%H%M%S).sql.gz
```

### Restoring a Backup
```bash
# Decompress and restore
gunzip -c backup_dissonance_20261028.sql.gz | podman compose exec -i postgres psql -U dissonance dissonance_prod
```

### Every night, encrypted, off the machine

The `backup` service of `compose.prod.yaml` ([`infra/backup`](../infra/backup))
copies the database, the uploads and the `.env` every night to an
S3-compatible bucket (Cloudflare R2, Backblaze B2…). restic encrypts them
before they leave the machine. It keeps 7 daily, 4 weekly and 6 monthly
copies. Without a destination in the `.env` it only waits.

**1. The bucket.** Make a private one, and a key that can read and write
objects **in that bucket only**. On Backblaze B2, also set the bucket's
lifecycle to "Keep only the last version", or deleted files keep taking
space.

**2. The `.env`**, on the server:

```bash
cd /opt/dissonance
openssl rand -hex 20     # a passphrase: save it in your password manager NOW
chmod 600 .env
nano .env                # add the lines below
```

```bash
BACKUP_REPOSITORY=s3:https://<account id>.r2.cloudflarestorage.com/<bucket>
BACKUP_S3_KEY_ID=<access key id>
BACKUP_S3_SECRET=<secret access key>
BACKUP_PASSWORD=<the passphrase>
# UTC
BACKUP_TIME=07:00
```

**Without the passphrase no backup can be read, by anyone.** The one in the
`.env` is lost with the machine.

**3. Turn it on**, and make the first copy now:

```bash
export COMPOSE_FILE=compose.yaml:compose.prod.yaml
docker compose up -d backup
docker compose exec backup backup run
docker compose exec backup restic snapshots
```

**Checking on it:** `cat .backup/last` is when the last one finished, and
`.backup/failed` exists when the last one failed (`docker compose logs backup`
says why). Nobody is told: look now and then.

### Restoring it on a new machine

In a fresh clone, before anything else runs. Put where the backups are in a
file only you can read, `/root/restore.env` (`chmod 600`):

```bash
RESTIC_REPOSITORY=s3:https://<account id>.r2.cloudflarestorage.com/<bucket>
RESTIC_PASSWORD=<the passphrase>
AWS_ACCESS_KEY_ID=<access key id>
AWS_SECRET_ACCESS_KEY=<secret access key>
```

```bash
export COMPOSE_FILE=compose.yaml:compose.prod.yaml
docker build -t dissonance-backup infra/backup
docker run --rm --env-file /root/restore.env -v "$PWD:/host" dissonance-backup restore-files
nano .env                                  # LIVEKIT_NODE_IP: the new machine's address
docker compose run --rm backup restore-db
docker compose up -d --build
rm /root/restore.env
```

An instance made with `./dissonance setup` uses `./dissonance restore` instead.

---

## 4. Reverse Proxy with HTTPS (Nginx / Caddy)

Example Nginx configuration with support for WebSockets (`/socket`) and LiveKit:

```nginx
server {
    listen 443 ssl http2;
    server_name yourdomain.com;

    ssl_certificate /etc/letsencrypt/live/yourdomain.com/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/yourdomain.com/privkey.pem;

    # Frontend SPA
    location / {
        root /var/www/dissonance/dist;
        try_files $uri $uri/ /index.html;
    }

    # Backend API
    location /api/ {
        proxy_pass http://127.0.0.1:4000;
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
    }

    # Phoenix Channels WebSocket
    location /socket {
        proxy_pass http://127.0.0.1:4000/socket;
        proxy_http_version 1.1;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection "Upgrade";
        proxy_set_header Host $host;
    }
}
```


---

### Watching for attacks

The admin panel's **Attacks** tab (admins only, web and desktop app) shows
what the backend refused in the last hour, minute by minute: sign-in and
per-person limits that were hit, wrong passwords and codes, requests from
blocked addresses, oversized or cross-site requests, and sockets opened
without a session. It lists the addresses that caused the most of it in
the last 10 minutes and says whether things look calm, worth watching or
like an attack. Any address there (or typed in) can be blocked for an
hour, a day, a week or until unblocked: every request and socket from it
is refused with 403. Blocks are in the admin log.

- **Set `TRUST_PROXY=true`** behind the proxy. Without it every request
  seems to come from the proxy, the tab shows one address, and that address
  can't be blocked (private and loopback addresses never can: it would shut
  everyone out).
- **It can't see a volumetric attack.** A flood that fills the server's
  connection never reaches the backend. Only protection in front of the
  server stops it: Cloudflare (or another proxy that absorbs floods) or
  the hosting provider's DDoS protection.
- The counts live in the backend's memory: a restart starts them again,
  and with several backends each counts its own share.

## 5. Federation with other instances (operator's guide)

Federation lets people of this instance join servers on other Dissonance
instances as guests, be friends and talk (always end-to-end encrypted) with
people there ([federation.md](federation.md)). It is **experimental** and
off by default: it has had internal security reviews and no independent one
yet ([security.md](security.md), section 8). Turn it on only with instances
whose operators you know.

### What it needs

- **A domain that never changes** (`FEDERATION_DOMAIN`, by default the host
  of `FRONTEND_URL` without `www.`). Every address and every key other
  instances remember points at it.
- **HTTPS on port 443** with a valid certificate, reachable from the
  internet. The federation routes are under `/api/`, which the proxy of
  section 4 already passes to the backend; nothing else to open.
- **`TRUST_PROXY=true`** behind the proxy, so the limits per IP address
  (guest sign-ins, requests that make this instance fetch a key) see the
  real address.
- **Voice for calls across instances.** People of other instances join
  calls hosted here through this instance's LiveKit. Set
  `LIVEKIT_PUBLIC_URL` to the address they reach it at (`wss://…`) when
  `LIVEKIT_URL` is an internal one; without it, this instance's own address
  is used, which works when LiveKit is behind the same proxy (`/rtc`).
- **Backups of the database and of `DATA_ENCRYPTION_KEY`**, which encrypts
  the instance key. Losing that key makes every peer pause this instance
  until their operators trust the new one.

At home rather than on a VPS: [federation.md](federation.md), section 17.

### Turning it on

1. Choose a mode and set it in the `.env`, then restart the backend:
   - `FEDERATION=allowlist` (recommended): only the instances your team adds
     in the admin panel.
   - `FEDERATION=open`: any instance that isn't blocked. Each one is still
     limited, but anyone with many domains gets many peers.
2. Set `SOURCE_URL` to where your instance's code is (the AGPL asks you to
   offer it to the people who use it, guests included).
3. In **Admin panel > Federation**, copy this instance's **key
   fingerprint** and give it to the other instance's team through a
   channel you trust (not the same chat you'd be federating).

### Adding an instance

1. **Admin panel > Federation**: type its domain and paste the fingerprint
   its team gave you, then **Add**. With a fingerprint, not even the first
   contact is taken on trust; without one, its key is taken from its card.
2. They do the same with yours. Until they do, requests to them are
   refused (`not_allowed`) and wait in the queue.
3. **Test connection** sends a signed request and shows the answer.

### Day to day

- The list shows each instance's status, last contact and how many items
  wait to be delivered to it. Items are retried for up to 7 days (waits
  grow to an hour); after that the instance shows as unreachable since
  that date.
- **Pause** stops talking to an instance for a while; **Block** for good.
  Either one, or **Remove**, ends its people's guest sessions here at once.
  What waits for it stays queued while it is paused.
- **Key changed.** When an instance's key changes without being signed by
  the old one, it is paused and marked. That is a reinstall or an attack:
  ask its team, through a channel you trust, whether they reinstalled and
  what the new fingerprint is, before **Trust the new key**.
- **New key** makes a new key for this instance, signed by the current one,
  so the others keep trusting it. Only needed if you think the key leaked.
- Server owners can keep guests out of their server (server settings).
- Every change in this panel goes into the admin log.

### Turning it off

`FEDERATION=off` and a restart. Nothing is sent or accepted any more, and
every guest session here stops working at once. What other instances
already have (cards of your people, copies of encrypted conversations)
stays with them.

### Development

Two or three instances on one machine, over plain HTTP:
`FEDERATION_INSECURE_HTTP=true` and a different `PORT` and
`FEDERATION_DOMAIN` (`127.0.0.1:4001`) for each. The backend refuses to
start with it in production.

## 6. Charging for hosting (operator's guide)

An instance can charge for hosting servers: new servers start on a free
plan with limits, and their members buy seats to lift them
([hosting-plans.md](hosting-plans.md)). It is off by default, and an
instance for yourself and your friends needs none of it.

### What it needs

- **A company the payment provider accepts.** AbacatePay is the only
  provider so far (cards, in BRL). It asks for a CNPJ (a MEI is enough) and
  a verified account; until then the account stays in test mode.
- **HTTPS on a public address.** The provider sends the payer back to
  `FRONTEND_URL` and calls `https://<your domain>/api/webhooks/abacatepay`,
  which the proxy of section 4 already passes to the backend.
- **E-mail that works** ([email.md](email.md)): the warnings about a failed
  payment or seats that ended also go by e-mail.
- **Your terms, published somewhere** (`BILLING_TERMS_URL`): what is sold,
  how to cancel, refunds. The apps link to them beside the button that
  leads to paying. What they must say is your country's law, not this
  code's: in Brazil, a purchase made online can be cancelled within seven
  days, and a sale asks for an invoice.
- **Backups of the database:** who pays for what is in it.

### Rehearsing first

`BILLING=test` works like `on` with the provider's **test key**
(`abc_dev_…`): the checkout is theirs, and a payment is simulated on their
page. The two never mix: a test key sells nothing with `BILLING=on`, and a
live key nothing with `BILLING=test`. The backend says so in its log when
it starts.

Rehearse on **a copy of the instance, with its own database**, not on the
one people use. In test mode anyone can make their server paid for
nothing, the servers created meanwhile are on the free plan for good, and
the subscriptions made stay in the database tied to the test account.

### Turning it on

1. In the provider's dashboard, take the live API key and create a webhook
   to `https://<your domain>/api/webhooks/abacatepay`, with every event it
   offers (the ones this code doesn't use are ignored) and a secret of
   32 random characters or more.
2. In the `.env`: `BILLING=on`, `ABACATEPAY_API_KEY`,
   `ABACATEPAY_WEBHOOK_SECRET` and `BILLING_TERMS_URL`. Then recreate the
   backend (`docker compose -f compose.yaml -f compose.prod.yaml up -d backend`):
   a plain restart doesn't read the `.env` again.
3. Check it:
   - the backend's log has no line starting with `[Billing]` about the
     setup, and `/api/health` says `"billing": true`;
   - the Plan page of a new server shows the prices and the form to buy;
   - buy one seat yourself with a real card. The server becomes paid, and
     the provider's dashboard shows its webhooks answered with 200. Then
     refund it there: the server ends the subscription by itself.

### What changes for people

- **The servers that exist when you turn it on** are legacy: no limits,
  for good, and nothing to buy.
- **New servers** start on the free plan, or on a trial of a few days if
  their owner takes it. The limits are in section 3 of
  [hosting-plans.md](hosting-plans.md).
- **Nobody is ever removed and nothing is deleted** for lack of payment: a
  server goes back to the free plan, and what is over its limits only
  can't grow.

### Day to day

- **Prices** are rows of the `billing_prices` table (one seat per cycle,
  in cents). A product at the provider can't be changed, so a new price is
  a new row: insert it and set `active = false` on the old one. Whoever
  already pays keeps the price they bought at.
- **Limits** are the `limits` column of the `plans` table, read at every
  check: a change takes effect at once.
- **Refunds** are made in the provider's dashboard. When the provider
  confirms one, the subscription ends here and its seats go.
- **Trouble** shows in the log, on lines starting with `[Billing]`, and in
  the `billing_events` table, where each webhook received has its outcome.
  A webhook that was missed is caught up with: the provider is asked again
  every hour about a renewal that is due, and once a day about the rest.

### Turning it off

To **stop selling** and keep serving who already pays, leave `BILLING=on`
and set `active = false` on every price: nothing is offered any more, and
the subscriptions go on until their payers cancel.

`BILLING=off` (and recreating the backend) removes every limit and stops
everything else too: **the instance no longer follows the subscriptions,
but the provider keeps charging them.** Cancel them in the provider's
dashboard first.

## 7. A server that follows `main`

For a server that should always run the newest code, not the releases
`./dissonance update` installs. The server looks at `main` every five
minutes and updates itself, so GitHub holds no key to it
([`infra/deploy/follow-main.sh`](../infra/deploy/follow-main.sh)). The
project's own server is updated this way.

**When it updates.** Every commit `main` got since the last update came from
a merged pull request, and the newest result of each check on those pull
requests is good. A check still running is waited for. A check that failed,
or a commit pushed straight to `main`, holds the update until a later merge
passes that same check (for a direct push, until you run it by hand). So
**whoever can merge into `main` can run code on the server.**

**What it does.** Builds the images, saves the database in
`/var/backups/dissonance` (kept for 14 days), restarts, and waits until the
containers are healthy. It then trims Docker's build cache to 10 GB (all of
the machine's, not only Dissonance's). If the build or the backup fails, nothing that runs
has changed. An update that failed is not tried again by itself: the next
merge is, or you run it by hand. A merge that changes only docs, the desktop
apps or `.github/` restarts nothing.

These copies are only the way back from a bad update. They hold no uploads
and sit on the same disk: keep a nightly backup somewhere else too
(section 3).

### Setting it up

As root, with the stack already running in `/opt/dissonance` and its `.env`
there. `.env` and the uploads are left alone; any other file that differs
from `main` is replaced.

```bash
apt install git jq curl
cd /opt/dissonance
chown root:root .
git init -b main .
git remote add origin https://github.com/Dissonance-Corp/dissonance.git
git fetch origin main && git reset --hard FETCH_HEAD
sh infra/deploy/follow-main.sh --now     # the first update, while you watch
cp infra/deploy/dissonance-follow-main.* /etc/systemd/system/
systemctl daemon-reload
systemctl enable --now dissonance-follow-main.timer
```

If the repository is private, first put a token in
`/etc/dissonance-github-token` (`chmod 600`): a fine-grained one, for this
repository only, that can only **read** Contents, Pull requests and Actions.
The `git fetch` above asks for a sign-in: any user name, and the token as the
password.

Nothing else may deploy to the same folder: turn off any workflow that does.
Keep a copy of `.env` outside the server.

### Day to day

| Command | What it does |
| --- | --- |
| `journalctl -u dissonance-follow-main -n 50` | What the last runs did, or why they are holding |
| `systemctl list-timers dissonance-follow-main.timer` | When the next one is |
| `sh infra/deploy/follow-main.sh --now` | Update now, whatever the checks say (also after one that failed) |
| `systemctl stop dissonance-follow-main.timer` | Stop following, until `start` or the next reboot (`disable --now`: for good) |

Nobody is told when an update fails: the site stays on the old version, or
`systemctl --failed` lists the service.

### Going back

A new version may have changed the database, so going back means restoring
the copy made just before it. **What people wrote since then is lost.**

```bash
cd /opt/dissonance
export COMPOSE_FILE=compose.yaml:compose.prod.yaml
systemctl disable --now dissonance-follow-main.timer
ls -t /var/backups/dissonance            # before-<the new version>-<when>.dump
git reset --hard <the version to go back to>
docker compose stop backend
docker compose exec -T postgres sh -c 'dropdb --force -U "$POSTGRES_USER" "$POSTGRES_DB" && createdb -U "$POSTGRES_USER" "$POSTGRES_DB"'
docker compose exec -T postgres sh -c 'pg_restore --exit-on-error -U "$POSTGRES_USER" -d "$POSTGRES_DB"' < /var/backups/dissonance/<file>
docker compose up -d --build --wait
```

Turn the timer on again once `main` has the fix.
