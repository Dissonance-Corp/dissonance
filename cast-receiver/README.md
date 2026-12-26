# Dissonance Cast receiver

The page a Chromecast loads to play a call's shared screen on a TV. When
someone watching a live clicks the Cast button, the TV joins the LiveKit
room as a hidden, read-only viewer and plays the screen, its sound, and the
voices in the call.

A plain static site: no dependencies, no build.

```
cast-receiver/
├── receiver/
│   ├── index.html, receiver.css, logo.png
│   ├── js/               # main, screencast (LiveKit), mixer (audio), messages, ui, config
│   └── vendor/           # the pinned livekit-client build and polyfills
├── test/                 # node --test
├── Caddyfile, Dockerfile # how it is served over public HTTPS
└── package.json
```

```bash
cd cast-receiver
npm test        # node --test "test/*.test.js"
```

CI (`ci-cast-receiver.yml`) runs on pull requests that touch this folder.

How the sender, the backend and the receiver hand off (launch token,
authorization), the configuration (`CAST_APPLICATION_ID`,
`CAST_RECEIVER_URL`, `LIVEKIT_CAST_URL`), publishing and the device tests
are in [`../docs/cast.md`](../docs/cast.md).
