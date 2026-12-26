# Casting the shared screen (Chromecast)

**English** · [Português (Brasil)](pt-BR/cast.md)

Anyone watching another person's live in a voice call sees the Cast icon on the stage. On click, the
shared screen (picture and sound) goes to the TV, along with the voice of whoever is speaking in the call.

Cast stores nothing in the database: there is no session, preference or history.

## How it works

```
Browser (Sender)                   Backend                    TV (Receiver)              LiveKit
   │  POST .../screen-cast/launch ─►│                              │                         │
   │◄─ launchToken (120 s) ─────────│                              │                         │
   │  Cast message {launch} ────────────────────────────────────►  │                         │
   │                                │◄─ POST /receiver/authorize ──│                         │
   │                                │── hidden LiveKit token ─────►│                         │
   │                                                               │── joins as a viewer ────►
   │                                                               │◄─ screen, sound, voice ─│
```

- **Sender** (`frontend/src/components/voice/useScreenCast.ts`, `frontend/src/lib/cast/`): the
  TV picker is the system's own. Once connected, it asks the backend for the *launch token* and
  sends it to the Receiver over the `urn:x-cast:com.dissonance.screencast` namespace. One sender per
  platform, behind the same interface (`CastAdapter`); `castSender()` chooses:

  | Where | Sender | TV picker |
  | --- | --- | --- |
  | Chrome and similar | `webCastSender.ts` (Cast Web Sender SDK) | Chrome's |
  | Android app | `capacitorCastSender.ts` → `CastPlugin.java` plugin (Android Cast SDK) | Android's (`MediaRouteChooserDialog`) |
  | Native app (desktop) | `dissonance-core/src/cast/`, in Rust, outside `castSender()` (see "Native app") | the app's own list |
  | Electron app | not yet: the button does not appear | — |

  The Android WebView does not have `chrome.cast`, so the app uses the native SDK. The plugin only
  accepts sending the launch token, on the Dissonance namespace; the site sends nothing else to the TV.
- **Backend** (`Dissonance.ScreenCast`, `ScreenCastController`): the *launch token* names the channel, the
  user and, optionally, whose live it is (`sharer`) (`Phoenix.Token`, 120 s). When it is exchanged,
  access to the call is checked again (`Voice.joinable_channel/2`): someone who left the server in the
  meantime gets nothing. The `sharer` only tells the Receiver which live to play; it grants access to nothing.
  The token is valid **once** (`ScreenCast.UsedLaunches`, a random `jti` id in ETS until it expires): if
  a fake TV on the network gets it first, the real one fails instead of both watching. Each click
  on Cast asks for a new token.
- **Only next to someone who is in the call.** The spectator is hidden from the others, so it is
  never there by itself: the person has to be in that call (asked of LiveKit, `Voice.in_call?/2`,
  not of presence) both to get the launch token and when it is exchanged. The spectator then
  follows them (`Dissonance.Voice`, fed by LiveKit's webhook):
  - when they leave the call, it is taken out (after 15 s, so a dropped connection that comes
    back doesn't turn the TV off);
  - when they are kicked, banned, timed out, disconnected by a moderator or suspended, it is
    taken out with them, also when they were not in the call themselves;
  - when a change of roles takes "Connect" from them during the call, it is taken out with them;
  - a spectator that arrives when its person is not in the room, or may no longer be, is taken
    out.

  Before, any member with "Connect" could put a hidden spectator in a call they were not in, and
  it stayed there after a kick or a ban.
- **Receiver** (`cast-receiver/`): joins the room as a **hidden, read-only** viewer
  (`hidden`, no publishing, no data, 5 min) and plays the screen, its sound and the voices. The microphone
  of the person watching is not repeated on the TV (it would echo).

## Data saving and smoothness

- **The person who cast stops receiving the live.** While the TV plays someone's live, the app/browser
  of the person who started the cast stops subscribing to it (`applySubscriptions` in `useVoice.ts`, state in
  `stores/screenCastStore.ts`) and shows in place of the screen *"Casting to (TV). To watch here
  again, stop the cast on the TV."* (`ScreenCastNotice`). When the cast stops (from the TV, from the
  Chrome menu or from the button), the live comes back by itself, if the person was still watching it. Leaving the call
  or the end of the live also end the cast.
- **The TV downloads only what it plays.** The Receiver joins with `autoSubscribe: false` and asks only for the screen and the
  sound of the person being watched (`sharer`) and the voices. Cameras and other lives are never downloaded.
- **Low delay.** The Receiver asks for `setPlayoutDelay(0.1)` on all tracks (the same on video and
  audio, so as not to lose lip sync). It is a hint to the browser: if the TV's Chromium does not
  know it, nothing changes. `adaptiveStream` and `dynacast` stay off (the TV shows a single video).
- **Honest limit:** delay and stutters depend on the network, on LiveKit and on the TV's decoder.
  Only the device shows whether it turned out smooth.

All members who can join the call can cast to the TV; there is no dedicated permission.

## Configuration

| Variable | What for |
| --- | --- |
| `CAST_APPLICATION_ID` | ID of the Custom Receiver (Google Cast SDK Developer Console). Public. |
| `CAST_RECEIVER_URL` | Public HTTPS address of the Receiver. Its origin is the only one, besides `FRONTEND_URL`, accepted on `/api/screen-cast/receiver/*`. |
| `LIVEKIT_CAST_URL` | LiveKit address the TV receives. Must be `wss://` and reachable by the TV. Empty = uses `LIVEKIT_URL`. |

Either of the first two empty = Cast off: the button does not appear.

## API

| Route | Called by | Response |
| --- | --- | --- |
| `GET /api/screen-cast/config` | web app (session) | `{data: {enabled, applicationId}}` |
| `POST /api/channels/:id/screen-cast/launch` | web app (session) | body `{sharer?}`; `{data: {launchToken, expiresIn}}`; `403` no access or not in the call; `503` off |
| `POST /api/screen-cast/receiver/authorize` | Receiver (no session) | `{token, url, room, identity, sharer}`; `401` token invalid, expired or already used, or the person is no longer in the call |

`authorize` is limited to 30 attempts per minute per IP (`AuthRateLimit`).

## Native app (desktop)

The same flow, with the Cast protocol (CASTV2) spoken by the app itself, in `dissonance-core/src/cast/`:

| Module | Role |
| --- | --- |
| `discovery.rs` | mDNS/DNS-SD for `_googlecast._tcp` (`mdns-sd` crate), only during a call. Lists only devices with video output (`ca` bit 0); speakers and groups are left out |
| `channel.rs` | TLS on port 8009. The TV's certificate is self-signed: there is no chain to verify, but the handshake signature is checked against its key. Only connects to addresses found by mDNS |
| `proto.rs` | 4-byte frame (length) + `CastMessage` in protobuf, encoded by hand (7 fields) |
| `session.rs` | `CONNECT` → `LAUNCH` of the Application ID → `CONNECT` to the Receiver's `transportId` → `{type: "launch", launchToken}`; `PING`/`PONG` every 5 s; `STOP` on stop |

- The Cast button is in the call bar, next to "Stop watching", when another person's live is
  on the stage. It opens the list of TVs on the network. During the cast, the stage shows the
  "Casting to" notice in place of the live, and the app stops receiving it (`Store::casting_live`).
- The cast ends on stop (button or notice), when the TV closes the Receiver, on leaving the call and when
  the live ends. Closing the app also ends it: the TV closes the Receiver 5 s later.
- **Channel with end-to-end encryption:** Cast is not offered (the TV does not have the key).
- **Diagnostics:** `cargo run -p dissonance-core --example cast_probe` lists the TVs on the network and what
  each one is running, without opening anything on it. A TV that does not show up there does not show up in the menu either.
- **Limits:** no device authenticity check (Google's *deviceauth*); that is why the
  launch token is valid once. On Windows, the first search may ask for a firewall exception (UDP
  5353). On macOS, the app needs the "Local Network" permission.

## Receiver (`cast-receiver/`)

Static app, no build. It loads the CAF Receiver SDK from `gstatic.com` and the `livekit-client`
vendored in `receiver/vendor/` (Apache-2.0; see `LICENSE-livekit-client`).

| Module | Role |
| --- | --- |
| `screencast.js` | Connects the Cast SDK to LiveKit: exchanges the token, joins the room, chooses what to play |
| `mixer.js` | One `<audio>` per sound track (screen and voices) |
| `ui.js`, `messages.js` | Discreet screen (brand, waiting, loading, error) in 9 languages |
| `vendor/polyfills.js` | `Object.hasOwn`, `Array.prototype.at`, `queueMicrotask`, `crypto.randomUUID`: the Chromium on some TVs is old and `livekit-client` breaks without them |

The master volume is the TV's own. `API_BASE` (the backend origin) is written into `config.js`
**inside the image**; the Receiver never receives it from the Sender.

### Publishing

```bash
docker build -f cast-receiver/Dockerfile --build-arg API_BASE=https://YOUR-BACKEND -t dissonance-cast-receiver .
docker run -d -p 127.0.0.1:8080:8080 dissonance-cast-receiver   # HTTPS through the proxy in front
```

1. Publish it over HTTPS, for example `https://cast.dissonance.com.br/receiver/`.
2. In the Google Cast SDK Developer Console, register a **Custom Receiver** with that URL and note the
   Application ID (one-time fee of US$ 5). While it is not published, register the TV as a test
   device by its serial number.
3. In the backend `.env`: `CAST_APPLICATION_ID`, `CAST_RECEIVER_URL` and, if the TV cannot reach
   `LIVEKIT_URL`, `LIVEKIT_CAST_URL`.
4. To test locally, an HTTPS tunnel to the Receiver's port works as the URL. The TV has to
   reach LiveKit: with a local LiveKit, media goes through the home network (`node_ip` and
   ports 7881 TCP / 7882 UDP) and signaling through a `wss://` tunnel.

The Receiver's `Caddyfile` only serves `/receiver/*`, without a script/media CSP: a strict policy
has not been tested on a Chromecast and only goes in after it is tested.

## Tests

- Backend: `test/dissonance/screen_cast_test.exs`, `test/dissonance_web/controllers/screen_cast_controller_test.exs`.
- Frontend: `webCastSender.test.ts` (fake SDK), `capacitorCastSender.test.ts` (fake plugin), `useScreenCast.test.ts`, `screenCastStore.test.ts`, `ScreenCastNotice.test.tsx`.
- Native app: `cargo test -p dissonance-core cast::` (protobuf against reference bytes, mDNS
  parser, session against a fake TV).
- Receiver: `cd cast-receiver && npm test` (`node --test`, fake SDK and LiveKit). Its own CI in
  `.github/workflows/ci-cast-receiver.yml`.
- **None of this replaces the device.** Fake SDKs prove the logic, not that the Chromecast accepts
  `livekit-client`, the audio or WebRTC.

### Tested on a device

| Item | Result |
| --- | --- |
| Device | Samsung 55" TV (old Chromium; needed the polyfills) |
| Picker shows the TV, connects | Works |
| Picture of the shared screen | Works |
| Sound of the shared screen | Works |
| Voice of the people in the call | Works |

Not tested: Wi-Fi drop and return, token expired with the TV already in, several viewers.
**Still untested on the device:** data saving (the app stopping to receive the live being cast) and the
reduced delay (`setPlayoutDelay`).

### Lessons from the device

- **Volume:** routing the audio through a `GainNode` (Web Audio) to make it louder than 100% left the
  TV silent, even with the analyser seeing signal. The Receiver uses a plain `<audio>`; for more volume,
  use the TV's (`CastAdapter.setVolume`).
- **LiveKit tunnel:** the Receiver requires `wss://`; an `https://` address is replaced with `wss://`.
