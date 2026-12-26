# LiveKit Setup (Voice and Video Channels)

**English** · [Português (Brasil)](pt-BR/livekit-setup.md)

Dissonance uses [LiveKit](https://livekit.io/) as its open-source WebRTC SFU (Selective Forwarding Unit) server for low-latency audio, video and screen sharing.

---

## 1. Local Architecture (Podman / Docker)

LiveKit runs as a containerized service in `compose.yaml`:

```yaml
livekit:
  image: docker.io/livekit/livekit-server:latest
  command: --config /etc/livekit.yaml
  ports:
    - "7880:7880"         # WebSocket / HTTP API
    - "7881:7881"         # WebRTC TCP fallback
    - "7882:7882/udp"     # WebRTC UDP (one port, multiplexed)
  volumes:
    - ./infra/livekit.yaml:/etc/livekit.yaml:ro
```

---

## 2. Environment Variable Configuration

In `.env`:

```bash
LIVEKIT_URL=http://localhost:7880
LIVEKIT_API_KEY=devkey
LIVEKIT_API_SECRET=secretsecretsecretsecretsecretsecret
```

---

## 3. Connection Flow in Voice Channels

1. **Joining the Channel:** The user clicks a channel of type `voice` in Discord/Dissonance.
2. **Token Generation:** The frontend sends a `POST /api/channels/:id/voice/token` request to the Phoenix backend.
3. **Validation:** The backend validates the user's permissions in the server and generates a JWT signed with `LIVEKIT_API_SECRET` containing the room claims (`room: channel_id`, the user's identity, audio/video publishing permissions).
4. **WebRTC Connection:** The frontend initializes `livekit-client` (`Room.connect(url, token)`), connecting microphone, camera or screen sharing.
5. **Presence & Mute State:** Speaking state (speaking indicator), muted microphone and deafening are synchronized in real time through the Phoenix Channel and LiveKit track events.

---

## 4. Production Requirements (TURN / STUN)

In a production environment behind a restrictive NAT or a corporate firewall:
- You need to configure a **STUN/TURN** server (such as coturn or LiveKit Cloud's own TURN service).
- Open TCP ports `7880`, `7881` and UDP `7882` in the cloud provider's firewall/security group.

---

## 5. LiveKit on the same server, behind the HTTPS proxy (production)

This is how the official server runs: the LiveKit from `compose.yaml` on the same host, without its own domain.

- **Signaling through the site's domain.** The HTTPS proxy sends `/rtc` (signaling) and `/twirp` (API, used by the backend to moderate calls) to `127.0.0.1:7880`, and the rest to the frontend. With Caddy:

  ```caddy
  www.yourdomain.com {
  	@livekit path /rtc /rtc/* /twirp/*
  	handle @livekit {
  		reverse_proxy 127.0.0.1:7880
  	}
  	handle {
  		reverse_proxy 127.0.0.1:5173
  	}
  }
  ```

- **Variables** (`.env`):
  - `LIVEKIT_URL=wss://www.yourdomain.com`: the address the apps receive; the backend calls the API at the same address (`https://…/twirp`).
  - `LIVEKIT_API_KEY` and `LIVEKIT_API_SECRET`: a new pair, for this server only (`openssl rand -hex 32` for the secret, 32+ characters). LiveKit receives the same pair through `LIVEKIT_KEYS`.
  - `LIVEKIT_NODE_IP`: the server's public IP (it goes into the ICE candidates).
  - `PUBLISH_IP=127.0.0.1`: 4000 and 5173 only on the host itself.
  - `TRUST_PROXY=true`: the backend uses the visitor's IP that the proxy appends to `X-Forwarded-For`.
- **Frontend.** What listens on `5173` is the static build with Caddy (`compose.prod.yaml`, see `deployment.md`), not the Vite server. It already forwards `/rtc` to LiveKit; the proxy's `/rtc` above is a shortcut that skips that hop. The root (`/`) is the landing page with the downloads, served by the frontend itself; the app lives at `/app/`. Don't redirect `/` to `/app/` in the proxy, or the landing page disappears.
- **Host network.** LiveKit runs with `network_mode: host` (`compose.yaml`). Behind Docker's NAT the media reached the container and LiveKit didn't answer (no call connected). The backend calls the API through `LIVEKIT_API_URL=http://host.docker.internal:7880`.
- **Firewall** (UFW, which applies to LiveKit because it is on the host network): TCP `80`, `443`, `7881` and UDP `7882` open. Media goes straight to the IP, outside the proxy (WebRTC doesn't go through HTTP). `7880` only needs to accept the host itself and the Docker networks (`ufw allow from 172.16.0.0/12 to any port 7880 proto tcp`).
- **UDP buffer** (LiveKit warns about it in the log): `net.core.rmem_max=5000000`, `net.core.rmem_default=5000000` and `net.core.wmem_max=5000000` in a file under `/etc/sysctl.d/`.
- **Networks that block UDP** still connect through TCP `7881`. Networks that only let 443 through would need LiveKit's TURN/TLS, which is not configured.
