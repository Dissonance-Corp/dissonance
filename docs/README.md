# Dissonance documentation

**English** · [Português (Brasil)](pt-BR/README.md)

| Document | What it covers |
| --- | --- |
| [windows-quickstart.md](windows-quickstart.md) | Running Dissonance on a Windows PC, step by step |
| [deployment.md](deployment.md) | Production deployment |
| [security.md](security.md) | What protects the server and the users, and where it is in the code |
| [e2ee.md](e2ee.md) | End-to-end encrypted messages and calls: the design (built in the server, the web and the native app) |
| [federation.md](federation.md) | Federation between instances: the design (built, experimental, off by default) |
| [setup-wizard.md](setup-wizard.md) | The setup wizard (`./dissonance setup`): its design; built: `setup`, `status`, `update`, `logs`, `backup`, `restore`, checks from outside |
| [server-releases.md](server-releases.md) | Server releases: what each one changes for whoever runs an instance, and how to make one |
| [hosting-plans.md](hosting-plans.md) | Charging for hosting servers on an instance: the design (built, off by default) |
| [federation-protocol.md](federation-protocol.md) | Federation between instances: the protocol, as a specification with its cases |
| [voice-video.md](voice-video.md) | Voice and video architecture |
| [livekit-setup.md](livekit-setup.md) | LiveKit setup |
| [cast.md](cast.md) | Casting a shared screen to a TV |
| [email.md](email.md) | Transactional e-mail (Resend) |
| [google-oauth-setup.md](google-oauth-setup.md) | Google Cloud Console setup for Google sign-in |
| [analytics.md](analytics.md) | Usage numbers in the admin panel |
| [mobile.md](mobile.md) | Building the Android and iPhone apps |
| [testing.md](testing.md) | Testing the desktop builds; screenshot mode for maintainers |
| [whats-new.md](whats-new.md) | "What's new": the window after an update, and how to add to it |
| [desktop-code-signing.md](desktop-code-signing.md) | Code signing the desktop installers |
| [self-hosted-runner.md](self-hosted-runner.md) | Where CI and the builds run: GitHub's machines, or self-hosted runners for a private repository |

## Languages

- **English** is the reference. It lives in `docs/<name>.md`, so every link to
  a doc from the code, the README or a workflow lands on the English page.
- **Translations** live in `docs/<language>/<name>.md`, with the same file
  name as the English page. Today there is one: `docs/pt-BR/`.
- Line 3 of every page is the language switch, right under the title:
  - English page: `**English** · [Português (Brasil)](pt-BR/<name>.md)`
  - Translated page: `[English](../<name>.md) · **Português (Brasil)**`
- Relative links to the rest of the repository need one more `../` in a
  translated page (`../backend/…` becomes `../../backend/…`). Links between
  docs stay the same, as long as the other page exists in that language.

### Changing a page

Change the English page, and the translations in the same pull request when
you can write them. If you can't, say so in the pull request and leave the
translation as it is: a page that is a little behind is better than a change
that waits for a translator. When the two disagree, the English page is right.

### Adding a language

Use the same codes as the app (`frontend/src/i18n/catalog`): `pt-BR`, `es`,
`de`, `zh-CN`, `ru`, `ja`, `ko`, `hi`.

1. Create `docs/<code>/` and translate the pages you want. A language doesn't
   need every page; a missing page simply isn't linked.
2. Keep commands, paths, variable names and code blocks as they are.
   Translate the comments inside code blocks.
3. Add the language to the switch on line 3 of the pages you translated, in
   the English page and in the other translations.
