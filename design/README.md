# Dissonance shared design data

Data that every Dissonance client reads, so the web and the native app look
and behave the same. Change it here, not in a client.

| Folder | What | Read by |
| --- | --- | --- |
| `themes/` | Color tokens and corner radius of each built-in theme; the art themes' pictures (`fortress/`, `frost/`, `parchment/`, `pixel/`, each with the Python script that makes them) | web (generated CSS), native (`theme.rs`, `frost.rs`, `parchment.rs`, `pixel_art.rs`) |
| `sounds/` | The app's sounds: `library/` (the five packs, their sources and licenses; see its README) and `celesta/` (join, leave, live and camera sounds, made by `make_sounds.py`) | both apps' sound settings |
| `logo/` | The logo and the icons made from it (`render.mjs`; see its README) | site, apps, installers |
| `emoji/` | Emoji list in Discord's category order, with English and Portuguese names, shortcodes, keywords and skin tones (`emoji.json`, built by `build.py` from emojibase and Twemoji) | both emoji pickers |
| `markdown/` | Message formatting cases (`cases.json`) and syntax highlighting cases (`highlight.json`): inputs and the result both clients must give | tests on both clients |
| `commands/` | Slash command cases (`cases.json`): what each command turns into | tests on both clients |
| `federation/` | Cases of the federation protocol's signatures, identity tokens and device lists (`docs/federation-protocol.md`), and `check.mjs`, a second implementation in Node that checks them (`node design/federation/check.mjs`) | backend tests (`federation_cases_test.exs`) |
| `e2ee/` | The content of an end-to-end encrypted message (`envelope.json`): what is accepted, what is kept as "update the app", what is refused (`docs/e2ee.md` §5). The layout of an encrypted file (`attachment.json`): what sealing gives, and what must not open (`docs/e2ee.md` §7). Safety numbers (`safety.json`): what two people compare (`docs/e2ee.md` §6). The backup's keys and records (`backup.json`): the written recovery key, the wrapped root key, sealed records (`docs/e2ee.md` §15). The account key (`account.json`): the key, devices signed by it, a person's safety-number part with one (`docs/e2ee.md` §15). Who a device says it is in a conversation (`identity.json`): `user/device`, or `user@domain/device` for someone of another instance, and what is refused (`docs/federation.md` 9.3) | `desktop-native/crates/dissonance-e2ee`, which is also the web's implementation (as WebAssembly) |

The web CI (`ci-web.yml`) runs when anything here changes, the backend CI
when `federation/` does, and the native tests read the same files, so a case
that one client breaks fails a test.

## Themes

- `themes/*.json` — built-in themes. `dark.json` is the canonical palette;
  others `extend` a parent and override only what differs (same model as the
  `[data-theme=…]` blocks the web generates from them).
- Color keys are the CSS custom-property names without the `--color-`
  prefix (`bg-primary` ↔ `--color-bg-primary`).
- `base` is `dark` or `light` (widget defaults, contrast decisions).
- `radius` is the corner radius in px.
- `style` (optional) names an art theme (`frost`, `parchment`, `pixel`,
  `fantasy` for Fortress): its pictures frame the app's parts on both clients. A custom
  theme with a `style` gets the same art.

The web app reads them through `frontend/src/theme/themes.css`, generated
by `node frontend/scripts/gen-theme-css.mjs` (run it after changing a JSON
file; a frontend test fails if you forget). Every key is a Tailwind color
there: `bg-surface` → `bg-bg-surface`, `text-muted` → `text-text-muted`,
`border` → `border-border/40`. The whole web shell uses these tokens (no
hard-coded hex colors; a test keeps them from coming back), so switching
theme recolors the whole app on both clients.

The desktop client loads these files directly; its test suite also checks
them against the generated CSS (`desktop-native/crates/dissonance/src/theme.rs`).
Keys it doesn't use (e.g. `text-normal`, `bg-active`) are ignored.

User themes: same format. People make them in the live theme editor
(Settings → Appearance), where they are kept in the account and can be
shared to the community gallery; the desktop app also reads JSON files
dropped into its themes folder or imported from a file. A user theme can
`extend` any built-in and change a single color.
