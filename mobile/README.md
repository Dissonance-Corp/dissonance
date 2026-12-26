# Dissonance for Android and iPhone

Capacitor projects that open the hosted web app
(`https://www.dissonance.com.br/app/`) in a WebView. The apps carry no copy
of the web client: a server deploy updates them at once, with no new app
release.

What the native shell adds: push notifications on Android (FCM), voice
calls that keep running in the background, the camera in portrait, lives
in full screen and landscape, casting a live to a TV on Android (the
system's Cast picker, `CastPlugin.java`), and Google sign-in through the
system browser (Google blocks it inside a WebView).

```
mobile/
├── android/              # Android Studio / Gradle project
├── ios/                  # Xcode project
├── assets/               # icon sources, made by design/logo/render.mjs
├── www/offline.html      # shown when the server can't be reached
├── capacitor.config.ts
└── scripts/              # helpers (notification sound)
```

## Build

```bash
cd mobile
npm install
npm run android:debug     # APK in android/app/build/outputs/apk/debug/
npm run android:release   # signed APK (needs the keystore settings)
npm run sync              # copy config and plugins into both projects
```

Android needs JDK 21 and the Android SDK (`android-36`). iOS needs a Mac
with Xcode. Set `DISSONANCE_URL` before `npx cap sync` to point the app at
another server.

Everything else (signing, Google sign-in, push setup, background voice,
permissions, known limits and the device test plan) is in
[`../docs/mobile.md`](../docs/mobile.md).
