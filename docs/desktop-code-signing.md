# Code signing for the desktop app

**English** · [Português (Brasil)](pt-BR/desktop-code-signing.md)

> This page used to cover the Electron client too. It is retired: 0.4.2 was
> its last version, installed copies keep working but get no updates, and
> the native app replaces it. What follows is about the native app only.

This guide explains how the native app's Windows build starts coming out **signed**. Today it comes out unsigned, on purpose: nobody has a certificate yet.

**Effect of not signing**
- **Windows:** SmartScreen shows "Windows protected your PC" on the first install. Updates keep working: they are checked with the update signature below, not with this one.
- **macOS:** the app is signed ad hoc and not notarized (`desktop-native/packaging/package.sh`): the first time, allow it in System Settings → Privacy & Security → Open Anyway. The release workflow has no Developer ID or notarization step.
- **Linux:** no signing needed.

Nothing in the code needs to change when the credentials arrive. The [`desktop-release.yml`](../.github/workflows/desktop-release.yml) workflow signs the exe and the NSIS installer on its own as soon as the *secrets* exist. Without them, it warns in the log and builds them unsigned.

> About this guide: the steps in the Microsoft portal **were not checked** (they depend on a paid account and the screens change). Follow the official documentation if anything differs.

## How the workflow decides

It signs when the `AZURE_SIGNING_ENDPOINT` secret is set, and then uses the other five below: set all six together. A signing step that fails stops the build, so an unsigned installer is not published by mistake. The secrets live in the repository's *Settings → Secrets and variables → Actions*; in a public repository, in the `release` environment instead ([self-hosted-runner.md](self-hosted-runner.md), "The release secrets").

## Windows: Azure Trusted Signing

Chosen because it doesn't need a USB token (new EV certificates require hardware) and works well in CI. It costs a monthly Azure subscription and requires Microsoft to validate the publisher's identity (person or company); availability for your country/account type **was not checked**.

### What to create in Azure
1. A **Trusted Signing** account (*Artifact Signing*, the name may vary in the portal) in a region. Write down the **account name** and the **region**.
2. Go through **identity validation** and create a **Certificate Profile** (a certificate profile of the *Public Trust* type). Write down the **profile name**.
3. An **app registration** (service principal) in Microsoft Entra ID, with a *client secret*. Give it the **Trusted Signing Certificate Profile Signer** role on the account. Write down the *Tenant ID*, the *Client ID* and the *client secret* value.

### GitHub secrets (all required together)

| Secret | Value |
|---|---|
| `AZURE_TENANT_ID` | Entra ID directory (tenant) ID |
| `AZURE_CLIENT_ID` | application (client) ID |
| `AZURE_CLIENT_SECRET` | the application's secret |
| `AZURE_SIGNING_ENDPOINT` | address of the account's region, e.g. `https://weu.codesigning.azure.net` (it must be the one for the region where the account was created) |
| `AZURE_SIGNING_ACCOUNT` | name of the signing account |
| `AZURE_SIGNING_PROFILE` | name of the certificate profile |

## The update signature (native app)

This one is not optional, and it is not the operating system's signature above: it is how
an installed native app knows a newer version is the project's.

**Why.** The app asks the server it talks to for a newer version, downloads what the server
names and, on Windows, installs it without asking. That server is not who makes the builds:
it can be any instance, and the one that publishes them holds only a token
(`DESKTOP_RELEASE_TOKEN`). Before, whoever controlled the server, or had that token, chose
what every installed app would run. Now each build is signed where it is made, with a key
the servers never see.

**How.**

- The release job signs each file it publishes (`sign-update`, in
  `desktop-native/crates/dissonance-release-sig`) with the key in the
  **`DISSONANCE_UPDATE_SIGNING_KEY`** secret, and sends the signature with the file. The
  server keeps it and hands it to the app.
- The app is built with the public half of that key inside it
  ([`desktop-native/update-signing-keys.pub`](../desktop-native/update-signing-keys.pub)).
  It takes a newer version only when the signature is of a key it carries, over exactly
  this: the version, the platform and kind it asked for, the file's name, its size and its
  SHA-256. What it downloads must then have that size and that hash, wherever the server
  says the file is.
- Anything else is not taken: no signature, a signature of something else, another
  platform's file, a testing build offered to a stable one, a file name that is not a
  plain name. The app says so in Settings → About and keeps the version it has.

What is signed (Ed25519) is these lines joined by `\n`, with no line break at the end; the
signature travels as base64:

```
dissonance-desktop-update-v1
native
<version>
<platform>
<kind>
<file name>
<size in bytes>
<sha256, lowercase hex>
```

**Setting it up (once).**

1. Make a key, into a file outside the repository:
   `cargo run -p dissonance-release-sig --bin sign-update -- keygen <file>` (from
   `desktop-native/`). It prints the public half.
2. Add that line to `desktop-native/update-signing-keys.pub`, in a pull request.
3. Store the file's content as the `DISSONANCE_UPDATE_SIGNING_KEY` secret of the
   repository (in a public one, of its `release` environment), keep a copy somewhere safe and offline, and delete the file.

Without the secret, a tag publishes nothing to the server (the job fails and says why):
an unsigned version would sit there and reach nobody. With a secret whose public half is
not in the file, the same.

**The first signed version** reaches the apps already installed as before: they don't
check yet. From that version on, every update is checked.

**Losing the key, or replacing it.** Apps trust the keys they were built with, so a new
key reaches them only through an update signed with an old one: add the new line to the
file, release once still signing with the old key, then switch the secret, and remove the
old line a few releases later. If the key is lost, no update can be signed for the apps
out there: they keep their version until people install a new one by hand. If it leaks,
whoever has it and a server the apps talk to decides what they install; replace it at
once, the same way.

**Other instances and other builds.** An instance can hand out the project's builds: the
signature goes with them. Whoever builds the app from changed source has to use their own
key (their file, their secret): the project's key signs only what the project's release
job built.

## How to test after setting it up

1. From GitHub: *Actions → Desktop release → Run workflow* (a manual run doesn't publish anything, it only produces the builds as artifacts).
2. Check in the log that the two "Sign …" steps ran and that the "Unsigned Windows build" warning does **not** appear.
3. Download the installer, right-click → *Properties → Digital Signatures*. It should list the publisher.

## What has not been validated yet

- No real signing has been done (there are no credentials): the two signing steps have never run.
- The final validation needs a run of the workflow with the real secrets.
