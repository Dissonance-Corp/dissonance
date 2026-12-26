# Code signing for the desktop app (Electron)

**English** · [Português (Brasil)](pt-BR/desktop-code-signing.md)

> The same Azure Trusted Signing secrets also sign the native
> client (`.github/workflows/desktop-release.yml`: the exe and the NSIS
> installer). Without them, the native Windows build comes out unsigned.

This guide explains how the `desktop/` installer starts coming out **signed**. Today it comes out unsigned, on purpose: nobody has a certificate yet.

**Effect of not signing**
- **Windows:** SmartScreen shows "Windows protected your PC" on the first install. Auto-update keeps working.
- **macOS:** Gatekeeper blocks the app (you have to right-click → Open), and **auto-update doesn't work**.
- **Linux:** no signing needed.

Nothing in the code needs to change when the credentials arrive. The [`desktop-electron-release.yml`](../.github/workflows/desktop-electron-release.yml) workflow signs on its own as soon as the *secrets* exist. Without them, it warns in the log and builds the installer unsigned.

> About this guide: the names of the secrets and options below were checked against the `electron-builder` 26.18.0 the project uses. The steps in the Microsoft and Apple portals **were not checked** (they depend on paid accounts and the screens change). Follow their official documentation if anything differs.

## How the workflow decides

| Platform | Signs when | If something is missing |
|---|---|---|
| Windows | **all** 7 Azure secrets exist | warning in the log, unsigned installer |
| macOS | `CSC_LINK` exists | warning in the log, unsigned app |
| macOS (notarize) | `CSC_LINK` **and** `APPLE_ID`, `APPLE_APP_SPECIFIC_PASSWORD`, `APPLE_TEAM_ID` | signed, but not notarized (warning in the log) |

When the credentials exist, signing becomes **mandatory** (`forceCodeSigning`): if it fails, the build fails instead of publishing an unsigned installer by mistake. The secrets live in the repository's *Settings → Secrets and variables → Actions*; in a public repository, in the `release` environment instead ([self-hosted-runner.md](self-hosted-runner.md), "The release secrets").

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
| `AZURE_SIGNING_PUBLISHER` | publisher name **exactly as it appears in the certificate**, e.g. `CN=Minha Empresa Ltda, O=Minha Empresa Ltda, L=Sao Paulo, C=BR` |

`AZURE_TENANT_ID`, `AZURE_CLIENT_ID` and `AZURE_CLIENT_SECRET` are read directly by Microsoft's signing module. The four `AZURE_SIGNING_*` are passed to `electron-builder` by the workflow, because it rejects the `azureSignOptions` block if any of the fields `endpoint`, `codeSigningAccountName`, `certificateProfileName` and `publisherName` is missing.

### Careful with `publisherName`
The installed app checks the signature of each update against this name. If it doesn't match the certificate **exactly**, **the update is refused** on every computer. After the first signed version, don't change the publisher name without planning the migration. Installing a signed version over an unsigned one is allowed: the old app doesn't verify anything, because it didn't record any publisher.

## macOS: Developer ID and notarization

Requires a paid **Apple Developer** account.

### What to get
1. In Apple's developer portal, create a **Developer ID Application** certificate.
2. Export it as a `.p12` (Keychain Access → export), with a password.
3. Convert it to base64: on macOS, `base64 -i certificate.p12 | pbcopy`.
4. Generate an **app-specific password** at appleid.apple.com (*Sign-In and Security → App-Specific Passwords*).
5. Write down the **Team ID** (10 characters, in the developer account).

### GitHub secrets

| Secret | Value |
|---|---|
| `CSC_LINK` | the `.p12` in base64 |
| `CSC_KEY_PASSWORD` | password of the `.p12` |
| `APPLE_ID` | e-mail of the Apple account |
| `APPLE_APP_SPECIFIC_PASSWORD` | the app-specific password (not the account password) |
| `APPLE_TEAM_ID` | Team ID |

Without `APPLE_ID`, `APPLE_APP_SPECIFIC_PASSWORD` and `APPLE_TEAM_ID` the app comes out signed but **not notarized**, and Gatekeeper still blocks it. `electron-builder` also accepts the App Store Connect API key (`APPLE_API_KEY`, `APPLE_API_KEY_ID`, `APPLE_API_ISSUER`) instead of e-mail and password, and its documentation recommends that option; the current workflow does **not** pass these three variables through (they would have to be added to the "macOS signing" step).

The app is already ready for the *hardened runtime*: [`build/entitlements.mac.plist`](../desktop/build/entitlements.mac.plist) allows the JIT that Electron needs, the microphone and the camera.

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

The Electron app (`desktop/`) is not covered by this: it updates through
`electron-updater`, which checks the operating system's signature above when there is one.

## How to test after setting it up

1. From GitHub: *Actions → Desktop (Electron) release → Run workflow* (a manual run doesn't publish anything, it only produces the installers as artifacts).
2. Check in the log of the "Build installers" step that the "SEM assinatura" warning does **not** appear.
3. Windows: download the `.exe`, right-click → *Properties → Digital Signatures*. It should list the publisher.
4. macOS: `codesign --verify --deep --strict --verbose=2 Dissonance.app` and `spctl --assess --type execute --verbose Dissonance.app` (it should say *accepted* and *Notarized Developer ID*).
5. Only then publish a `desktop-v…` tag and test the update from one version to the next.

## What has not been validated yet

- No real signing has been done (there are no credentials). What was verified: the configuration format passes `electron-builder`'s validation; the workflow step builds the right arguments in the six scenarios (no secrets, complete Azure, incomplete Azure, macOS with and without `CSC_LINK`, Linux); `forceCodeSigning` makes the build fail when there is no certificate.
- The PowerShell `TrustedSigning` module is installed by `electron-builder` itself on the GitHub runner; it has not been run.
- The final validation needs a run of the workflow with the real secrets.
