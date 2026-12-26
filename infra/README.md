# Infrastructure

Configuration for the services the backend needs, in development and in
production.

## Services in compose.yaml (development)

| Service | Purpose | Ports on the host |
|---|---|---|
| `postgres` | PostgreSQL 16 database | 5433 |
| `redis` | Redis 7 (cache, PubSub, per-user limits) | internal only |
| `localstack` | S3-compatible object storage (LocalStack 3, the last free release) | 4566 |
| `livekit` | LiveKit server for voice, video and screen sharing | host network: 7880 (signal/API), 7881/tcp, 7882/udp (media) |
| `backend` | Elixir/Phoenix application | 4000 |
| `frontend` | Vite React dev server | 5173 |

`compose.e2e.yaml` adds overrides for the Playwright tests (no fixed
container names); CI uses `COMPOSE_FILE=compose.yaml:compose.e2e.yaml`.

## Production

The server runs `compose.yaml` with `compose.prod.yaml` on top
(`docker compose -f compose.yaml -f compose.prod.yaml up -d --build`): the
backend becomes an Elixir release and the frontend a static build served by
a Caddy inside its image, which also proxies `/api`, `/auth`, `/socket`,
`/uploads` and `/rtc`. The host's own Caddy terminates HTTPS in front of
it. LiveKit uses `livekit/livekit.prod.yaml`. The `backup` service (`backup/`:
restic and the PostgreSQL tools) backs the instance up every night when the
`.env` names a destination. The steps are in
[`../docs/deployment.md`](../docs/deployment.md) and
[`../docs/livekit-setup.md`](../docs/livekit-setup.md).

## A self-hosted instance

`compose.selfhost.yaml`, on top of the two production files, is what
`./dissonance setup` runs ([`../docs/setup-wizard.md`](../docs/setup-wizard.md)):
an `edge` service (Caddy on ports 80 and 443, `caddy/Caddyfile.selfhost`) that
gets the certificate for `DOMAIN` by itself and passes everything to the
frontend's Caddy; no LocalStack (it starts only with `--profile s3-dev`); the
database address and password from the `.env`. The backend and the frontend
bind to `PUBLISH_IP` (`127.0.0.1`), so only `edge` and LiveKit face the
internet.

```bash
docker compose -f compose.yaml -f compose.prod.yaml -f compose.selfhost.yaml up -d --build
```

## Container runtime

This project uses **Podman** (v5+) and `podman compose`.

On Windows and macOS, Podman requires a Linux VM. Set it up once:

```bash
podman machine init
podman machine start
```

## Accessing LocalStack S3

The S3 API is available at [http://localhost:4566](http://localhost:4566).

You can browse it with the AWS CLI (pointing at LocalStack):
```bash
aws --endpoint-url=http://localhost:4566 s3 ls
```

Or use any S3-compatible GUI tool (e.g. S3 Browser, Cyberduck) with:
- Endpoint: `http://localhost:4566`
- Access key: `dissonance_local` (or the value of `S3_ACCESS_KEY` in `.env`)
- Secret key: `dissonance_local_secret` (or the value of `S3_SECRET_KEY` in `.env`)

## Subdirectories

| Directory | Contents |
|---|---|
| `livekit/` | LiveKit configuration: `livekit.yaml` (development), `livekit.prod.yaml` (production) |
| `caddy/` | `Caddyfile.selfhost`: the HTTPS edge of a self-hosted instance |
| `backup/` | The `backup` service's image: restic, the PostgreSQL tools and `backup.sh` |
| `deploy/` | `follow-main.sh`: a server that updates itself from `main`, with its systemd service and timer ([`../docs/deployment.md`](../docs/deployment.md), section 7); `test.sh`: its checks |
| `selfhost-test/` | `run.sh`: the end-to-end test of `./dissonance setup`, a whole instance inside Docker-in-Docker; `unit.sh`: the wizard's own functions against answers written to do harm (`selfhost.yml` runs both on pull requests) |
| `localstack/` | LocalStack S3 bucket initialisation script |
| `minio/` | Bucket script from before LocalStack replaced MinIO; not used by any compose file |
