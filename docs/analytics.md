# BI (admin panel)

**English** · [Português (Brasil)](pt-BR/analytics.md)

Dissonance usage numbers for the team (`require_team`): messages, active people, new
members, times of day, rankings. Only counts, authors and times. Message content is never read.

## Architecture

The panel does not count the raw tables: it reads **daily aggregates**, so the cost depends on the number of
days and servers requested, not on how many messages exist.

```
messages, direct_messages, users, server_members
        │   (one local day at a time: INSERT … SELECT … GROUP BY)
        ▼
analytics_*_days  ◄── Dissonance.Analytics.RollupWorker (every 5 min)
        │
        ▼
GET /api/admin/analytics/v2 ── Dissonance.Analytics.Report
```

| Table | One row per | What for |
| --- | --- | --- |
| `analytics_channel_days` | day × channel | messages; channel and server rankings |
| `analytics_user_days` | day × scope × author | active people (distinct), people ranking. Scope = server, or the fixed id of DMs (`Rollup.dm_scope/0`) |
| `analytics_hour_days` | day × scope × hour | day of week × hour heatmap |
| `analytics_server_days` | day × server | who joined the server |
| `analytics_global_days` | day | DMs and sign-ups (they do not belong to a server) |
| `analytics_rollup_state` | marker | how far back the history has been processed |

- **Day** = local day in America/Sao_Paulo, as the panel has always used.
- **Active** = wrote at least one message in the day (in a channel; platform-wide, DMs too).
- **Not counted:** deleted messages and system rows. A day already processed keeps its numbers
  if a message is deleted later (only today and yesterday are redone).
- **No foreign key:** a deleted channel, server or person stays in the numbers (it shows up
  as deleted in the rankings).

### The worker

`Dissonance.Analytics.RollupWorker`, every 5 minutes, under a Postgres *advisory lock* (with
several nodes, only one works):

1. redoes **today and yesterday** (`Rollup.refresh_day/1`: deletes the day and inserts it again, so repeating is
   safe);
2. fills in the days missed while no node was running (`refreshed_through`), 31 at a time, from
   oldest to newest;
3. processes the **history** backwards, 31 days at a time, down to the first day with data
   (`backfilled_from`). An install with years of messages completes the history little by little, without
   one long query.

The indexes on `inserted_at` (messages, DMs, users, members), created with `CONCURRENTLY`, make
each day cheap to read.

## Time in voice

LiveKit notifies the backend when someone joins and leaves a call (webhooks), including when the app
closes or the internet drops: it notices the person disappearing and sends the "left". Each stay becomes a row
in `voice_sessions` (`Dissonance.Analytics.VoiceSessions`), and the rollup sums the seconds per day ×
channel × person into `analytics_voice_days`, splitting a call that crosses midnight between the two days, and
per day × server × local hour into `analytics_voice_hour_days` (the voice heatmap).

| Event | Effect |
| --- | --- |
| `participant_joined` | opens the stay (one per LiveKit participant id; a repeated event does not duplicate) |
| `participant_left` | closes the stay |
| `room_finished` | closes all stays still open in the room |

- Only **people in voice channels** count: the Cast TV (`cast:<id>`), unknown rooms and text
  channels are ignored.
- A stay without a "left" (webhook lost while the backend was down) counts for at most **12 hours** and is
  closed by the worker.
- `POST /api/webhooks/livekit` is public: the token LiveKit sends in `Authorization` (HS256 with
  the API secret, `iss` = the key, `sha256` = hash of the exact body) is checked before anything else.
  Wrong signature = `401`, and nothing is applied.

### Enabling it in LiveKit

It is on by default. Both `livekit.yaml` files (dev: `infra/livekit/livekit.yaml`; production:
`infra/livekit/livekit.prod.yaml`) send the webhooks to the backend:

```yaml
webhook:
  urls:
    # LiveKit runs on the host network: the backend at 127.0.0.1:4000.
    - http://127.0.0.1:4000/api/webhooks/livekit
```

The key that signs them (its NAME, not the secret) comes from `LIVEKIT_WEBHOOK_API_KEY`, which
`compose.yaml` sets to `LIVEKIT_API_KEY`, the same key as `LIVEKIT_KEYS`. A list (`urls`) cannot
come from an environment variable, a single value (`api_key`) can. With a URL and no known key
LiveKit does not start, so the two must stay the same key.

After a deploy, check with `docker compose logs livekit`. To test, join a call and look at
`SELECT * FROM voice_sessions ORDER BY joined_at DESC LIMIT 5`. Time in voice starts counting from
the moment the webhook is on: calls from before it are not recovered.

## API

| Route | Response |
| --- | --- |
| `GET /api/admin/analytics/v2?from=YYYY-MM-DD&to=YYYY-MM-DD&server=<id>` | report for the period (local days, inclusive; default: last 30 days; at most 366). Without `server`, the whole platform. `422` invalid date, `404` unknown server |
| `GET /api/admin/analytics/servers?q=<text>` | up to 20 servers whose name contains the text, most active first (for the filter) |
| `GET /api/admin/analytics?days=30` | the old report, computed on the raw tables. It stays until the native app uses v2 |

The v2 report contains:
- `kpis`: messages, active people, daily average of active people, new members (sign-ups on the platform;
  joins to the server with a filter), DMs (platform-wide only), minutes in voice and people in voice.
  Each one with `value` and `previous` (the period of the same length right before);
- `daily`: daily series (with the minutes in voice and `voiceUsers`, the different people in voice that day);
- `topVoiceChannels`: voice channels by minutes, with how many people passed through;
- `topVoiceUsers`: people by minutes in voice, with the days they were in voice;
- `heatmap`: messages per day of week (1 = Monday) × hour;
- `voiceHeatmap`: minutes in voice per day of week × local hour (`analytics_voice_hour_days`);
- `topChannels`, `topUsers`, `topServers` (only without a filter), `topGames` (total play time, with no
  period);
- `totals`: snapshot of right now (people, servers or members, channels, files);
- `online`: who is connected now (with a filter, only the server's members);
- `rolledUpFrom`: how far back the history has been processed (before that, the numbers are still zero).

## Tests

`test/dissonance/analytics/rollup_test.exs` (rollup, time zone, deleted messages, DMs, worker, report),
`voice_sessions_test.exs` (signature, events, split by day),
`test/dissonance_web/controllers/analytics_controller_test.exs` (access, dates, filter) and
`livekit_webhook_controller_test.exs` (signed and tampered webhook, end to end).
