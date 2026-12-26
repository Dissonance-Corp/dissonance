# Dissonance web client

The React app people use in the browser at `/app`, and the one the
Android/iPhone apps load (and installed copies of the retired Electron
desktop app, through `window.dissonanceDesktop`). The same build also holds the
site's front page at the domain root (`home.html`, `src/home/`), with the
desktop downloads. It is the **reference design**:
the native desktop app ports its screens from the components here.

React 19 · TypeScript · Vite · Tailwind CSS 4 · Radix UI · Zustand ·
TanStack Query · react-i18next · livekit-client · ECharts (admin charts).
End-to-end encryption runs the native app's Rust crate as WebAssembly.

## Layout

```
frontend/src/
├── pages/          # top-level routes: channel, DMs, friends, calendar, admin, invite, landing,
│                   #   welcome, reset password, the site's front page, federation guests
├── components/     # by area: layout, messaging, dm, voice, people, settings, modals, polls,
│                   #   calendar, inbox, e2ee, federation, theme (editor), tour, admin, wow, ui
├── stores/         # Zustand stores: messaging, voice, presence, composer, threads, rail, theme,
│                   #   inbox, calendar, sounds, DM calls…
├── lib/            # logic without React, each with its test: markdown, commands, permissions,
│                   #   upload limits, voice session, game activity, sounds, cast, billing, …
├── e2ee/           # end-to-end encryption: a worker around pkg/ (the Rust crate built as
│                   #   WebAssembly by scripts/build-e2ee.mjs; committed, never edited by hand)
├── home/           # entry of the front page (home.html)
├── hooks/          # shared React hooks
├── i18n/           # translations: catalog/<area>.json, nine languages
├── theme/          # themes.css (generated from design/themes), colorMap.ts
├── data/, images/  # static data and pictures
└── test/           # test setup
```

## Develop

Node.js 22 (see [`../.tool-versions`](../.tool-versions)). With the whole
stack: `podman compose up` from the repository root, then
[http://localhost:5173](http://localhost:5173). On its own (backend on port
4000):

```bash
cd frontend
npm ci
npm run dev
```

## Check before a pull request

```bash
npm test              # Vitest unit and component tests
npm run lint          # ESLint; CI fails on any warning (--max-warnings 0)
npx tsc -b            # type check
npm run test:e2e      # Playwright, needs the stack running (CI runs it on demand)
```

CI (`ci-web.yml`) runs on pull requests that touch `frontend/` or `design/`.

## Rules

- **No hard-coded text.** Every string is a key in
  `src/i18n/catalog/<area>.json` with all nine languages (pt-BR, en, es, de,
  zh-CN, ru, ja, ko, hi) and the same `{name}` placeholders; read it with
  `t()`. The native app bakes the same files in, and tests on both sides
  fail when a language or a placeholder is missing.
- **Colors come from theme tokens** (`bg-bg-surface`, `text-text-muted`…),
  never hex. After changing `design/themes/*.json`, run
  `node scripts/gen-theme-css.mjs`. See [`../design/README.md`](../design/README.md).
- **Formatting and slash commands** follow the shared cases in
  `design/markdown/` and `design/commands/`; change the cases with the code.
- **The E2EE package** (`src/e2ee/pkg`) comes from
  `desktop-native/crates/dissonance-e2ee-wasm`. After changing that crate or
  `dissonance-e2ee`, run `node frontend/scripts/build-e2ee.mjs` from the
  repository root (it needs Rust with the `wasm32-unknown-unknown` target
  and `wasm-bindgen-cli`) and commit the new package in the same PR.
- **What's new**: what people will notice goes in `src/lib/whatsNew.json`
  and `src/i18n/catalog/whatsNew.json` in the PR that makes the change; see
  [`../docs/whats-new.md`](../docs/whats-new.md).

## Production

The production image (`Dockerfile`, target `prod`) is a static build served
by Caddy (`Caddyfile`), which also proxies `/api`, `/auth`, `/socket`,
`/uploads` and `/rtc`: see [`../docs/deployment.md`](../docs/deployment.md).
The production server takes each merge to `main` by itself (section 7
there); no workflow deploys it. (`DEPLOY.md`,
`Dockerfile.prod` and `nginx.conf.template` describe the earlier nginx
image.)
