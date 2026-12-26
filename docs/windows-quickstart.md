# Quick guide: running Dissonance on Windows

**English** · [Português (Brasil)](pt-BR/windows-quickstart.md)

Estimated time: 20 to 30 minutes (most of it is downloading and building the first time).

## 1. Install the programs

1. **Git**: https://git-scm.com/download/win
2. **Podman** (v5 or later): https://podman.io/ — install the *Podman CLI* for Windows.
3. **Docker Desktop**: https://www.docker.com/products/docker-desktop/ — it is needed only because `podman compose` uses its `docker-compose`. You don't need to keep it open.
4. Restart the computer if any installer asks you to.

> Requirement: virtualization enabled in the BIOS and WSL2 available (`wsl --install` in PowerShell as administrator, if needed).

## 2. Download the project

```powershell
git clone <REPOSITORY-URL> dissonance
cd dissonance
```

(If you received the project as a .zip, extract it and go into the folder that contains the `compose.yaml` file.)

## 3. Start the Podman virtual machine (only once)

```powershell
podman machine init
podman machine start
```

After restarting the PC, run only `podman machine start`.

## 4. Create the `.env` file

```powershell
copy .env.example .env
```

Open `.env` in Notepad or VS Code and adjust:

| Variable | What to put |
|---|---|
| `SECRET_KEY_BASE` | A long random text (64+ characters). To generate one: `[Convert]::ToBase64String((1..64 \| % { Get-Random -Max 256 }))` |
| `REDIS_URL` | Change it to `redis://redis:6379` |
| `FIRST_ADMIN_EMAIL` | Your Google e-mail |
| `GOOGLE_CLIENT_ID` and `GOOGLE_CLIENT_SECRET` | See step 5 |
| `LIVEKIT_URL`, `LIVEKIT_API_KEY`, `LIVEKIT_API_SECRET` | Voice and video. See step 6 |

> **Never send your `.env` to anyone** (not by message, not through git). It holds passwords and keys. Each person creates their own from `.env.example`.
>
> **After any change to `.env`, recreate the backend**, otherwise it keeps using the old values:
> ```powershell
> podman compose up -d --force-recreate backend
> ```
> (Run it inside the folder that contains `compose.yaml`.)

## 5. Create the Google credentials (required for sign-in)

Sign-in only works with Google. Each person who runs the project needs their own credentials.

1. Go to https://console.cloud.google.com/ and create a project.
2. Go to **APIs & Services > OAuth consent screen**:
   - User type: **External**.
   - Fill in the app name and the e-mails.
   - Under **Test users**, add your e-mail and the e-mail of anyone else who will sign in.
3. Go to **Credentials > Create credentials > OAuth client ID**:
   - Type: **Web application**.
   - Authorized JavaScript origins: `http://localhost:5173` and `http://localhost:4000`.
   - Authorized redirect URI: `http://localhost:4000/auth/google/callback`.
4. Copy the **Client ID** and the **Client Secret** into `.env`.

More details: `docs/google-oauth-setup.md`.

## 6. Voice and video (LiveKit Cloud)

For voice, video and screen sharing, the simplest way is **LiveKit Cloud**, which has a free plan and doesn't require opening ports in the firewall.

1. Create an account at https://cloud.livekit.io/ and a project.
2. In the project, go to **Settings > Keys** and create a key. **The Secret is shown only once**, so copy the API Key and the Secret together right away.
3. Copy the project URL (it starts with `wss://` and ends with `.livekit.cloud`).
4. Fill them in in `.env`, **without quotes and without spaces**:

```
LIVEKIT_URL=wss://YOUR-PROJECT.livekit.cloud
LIVEKIT_API_KEY=APIxxxxxxxxxxxx
LIVEKIT_API_SECRET=xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx
```

The API Key and the Secret must be from the **same project** as the URL. If you create a new key, update both.

**Windows clock:** LiveKit refuses tokens if the PC clock is ahead or behind. Keep automatic time turned on (Settings > Time & language > Date & time > "Set time automatically"). If it is wrong, sync it from a PowerShell **as administrator**:

```powershell
Start-Service w32time
w32tm /resync /force
```

`compose.yaml` also starts a local LiveKit (the `livekit` container). With LiveKit Cloud it is not used and can be stopped with `podman compose stop livekit`.

## 7. Start everything

```powershell
podman compose up -d --build
```

The first time it downloads the images and builds the project (several minutes). To follow along:

```powershell
podman compose logs -f backend
```

Check that everything is up:

```powershell
podman ps
```

The `postgres`, `redis`, `localstack` and `backend` containers should show up as `healthy`.

## 8. Open the app

- App: http://localhost:5173
- API: http://localhost:4000/health (should answer 200)

Click **Sign in with Google** using the e-mail set in `FIRST_ADMIN_EMAIL`. That user becomes an administrator. To let other people in, use the `/admin` panel (allowlist) or invite links.

## Everyday commands

```powershell
podman machine start          # after restarting the PC
podman compose up -d          # start
podman compose down           # stop (keeps the data)
podman compose down -v        # stop and DELETE the database and files
podman compose logs -f backend
```

## Common problems

| Symptom | Solution |
|---|---|
| I changed `.env` and nothing changed | Recreate the backend: `podman compose up -d --force-recreate backend` |
| `failed to connect to the docker API` | Run `podman machine start` |
| `no configuration file provided: not found` | You are in the wrong folder. Go into the folder that contains `compose.yaml` (`cd dissonance`) and run the command again |
| `Failed to resolve import "..."` in the browser (Vite) | A dependency is missing from the frontend's `node_modules` volume. Run `podman exec dissonance-frontend-1 npm install` and then `podman restart dissonance-frontend-1` |
| Port already in use (4000, 5173, 5433, 4566, 7880) | Close the program that uses the port or run `podman compose down` |
| `redirect_uri_mismatch` on sign-in | The URI in Google Cloud must be exactly `http://localhost:4000/auth/google/callback` |
| `access_denied` on sign-in | The e-mail is not in Google's "Test users", or is not in the app's allowlist |
| Backend keeps restarting | See `podman compose logs backend`. Usually a variable is missing from `.env` |
| Voice: `could not establish signal connection: invalid token` (or `401` for `livekit.cloud`) | There are two common causes. **1)** `LIVEKIT_API_KEY` and `LIVEKIT_API_SECRET` don't belong to the project of `LIVEKIT_URL`, or the backend was not recreated after changing `.env`. Create a new key in LiveKit Cloud, update both variables and recreate the backend. **2)** The Windows clock is ahead or behind: sync the time (see step 6) |
| Voice: asks for permission and doesn't connect | Allow the microphone in the browser (padlock icon next to the address) |
| Voice with local LiveKit doesn't work | Check `LIVEKIT_NODE_IP` (the PC's current IP) and open ports 7880, 7881 and UDP 7882 in the firewall. We don't recommend it: use LiveKit Cloud |

## Important note

This setup is for **local development**: the app only opens on `localhost`, on the computer itself. For other people to use your server over the internet, you need to host it on a server with a domain and HTTPS and update `APP_URL`, `FRONTEND_URL` and the Google URIs. This is described in `docs/deployment.md`.
