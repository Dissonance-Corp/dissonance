# Android and iPhone app (WebView)

**English** · [Português (Brasil)](pt-BR/mobile.md)

The `mobile/` folder has the native projects (Capacitor) that open the hosted site
(`https://www.dissonance.com.br/app/`) inside a WebView. The app has no copy of the
front end: every site update applies right away, without publishing the app again.

To point to another server, set `DISSONANCE_URL` before `npx cap sync`.

## Build the APK (Android)

Requires JDK 21 and the Android SDK with the `android-36` platform.

```powershell
cd mobile
npm install
$env:JAVA_HOME = "<JDK 21 folder>"
$env:ANDROID_HOME = "$env:LOCALAPPDATA\Android\Sdk"
npm run android:debug
```

The APK is written to `mobile/android/app/build/outputs/apk/debug/app-debug.apk`. Copy it
to the phone and install it (you have to allow "install unknown apps").

### Signed APK (release)

1. Create a key **once** and keep it outside the repository (if you lose it, the
   installed app can no longer be updated):
   `keytool -genkey -v -keystore dissonance.keystore -alias dissonance -keyalg RSA -keysize 2048 -validity 10000`
2. Sign the `app-release-unsigned.apk` produced by `npm run android:release` with
   `apksigner` (Android SDK `build-tools`), or configure `signingConfigs` in
   `mobile/android/app/build.gradle`, reading the password from environment variables.

`*.keystore` and `*.jks` are in `.gitignore`.

## iPhone (iOS)

The Xcode project is already in `mobile/ios/`, but **it only builds on a Mac** with Xcode.

```bash
cd mobile
npm install
npx cap sync ios
npx cap open ios
```

In Xcode, choose your team (Apple Developer, US$ 99/year to install outside the 7-day
test mode) and run on the device. There is no CI workflow for this, so as not to spend
GitHub Actions minutes.

## Sign in with Google

Google blocks sign-in inside a WebView. In the app, the "Sign in with Google" button opens
the system browser and comes back through the link `dissonance://auth?code=…&state=…`:

1. The app generates a PKCE pair (`verifier`/`challenge`) and a `state`, and opens
   `/auth/desktop/google?mobile=1&state=…&code_challenge=…`.
2. After Google, the server redirects to `dissonance://auth` (a fixed target, never taken
   from the request) with a single-use code.
3. The app sends `POST /auth/desktop/session` with the code and the `verifier`, and the
   session cookie stays in the WebView itself.

Code: `frontend/src/lib/mobileLogin.ts` and `AuthController.native_request`.

## Push notifications (Android)

The web `Notification` does not exist in the WebView and the socket drops when the app is
closed, so messages arrive through Firebase Cloud Messaging (FCM) push.

1. On sign-in, the app asks for the permission, gets the device's FCM token and registers
   it with `POST /api/me/push-token`. On sign-out, it removes it with
   `DELETE /api/me/push-token`.
2. When a direct or channel message arrives, the server (`Dissonance.Push`) sends the
   push to whoever is **not using the app** and is not in "do not disturb". Channels that
   are muted or in "only mentions" (focus mode, also for a whole server) and servers with
   "Notify on my phone" off are already filtered out before that.
   Whoever has the app open keeps receiving through the socket.
   - The app tells the server when it goes to the background (`set_active` on the
     `presence:global` channel). The socket can stay open for a while in the background,
     and without this notice the user would look "online" and would not get the push.
   - The app creates the `messages_v2` notification channel with high importance (banner
     and sound, like Discord). The server sends the push on that channel; without it
     Android uses a discreet default channel.
3. Tapping the notification opens the conversation (`/app/dm/:id` or
   `/app/servers/:id/channels/:id`).
4. Nobody is notified when someone joins a voice channel: the channel list already shows
   who is in each room.

### Sounds

- **Notification on the phone:** the channel uses its own sound, `dissonance_notify`
  (`mobile/android/app/src/main/res/raw/dissonance_notify.wav`, three rising notes). To
  generate it again: `python3 mobile/scripts/make-notification-sound.py`.
- **Inside the app** (synthesized in the browser, `frontend/src/lib/soundEffects.ts`),
  different sounds for: live started, live ended, camera on and camera off. They play
  for whoever does the action, even if the system or the browser ends the share.
- Android **does not let you change the sound of a channel that already exists**. So
  changing the sound requires: a new channel id (`MESSAGES_CHANNEL_ID` in
  `pushNotifications.ts` and `@channel_id` in `push/fcm.ex`), a higher `versionCode` in
  `mobile/android/app/build.gradle` and `SOUND_MIN_BUILD` equal to it. The app only
  creates the channel with sound if the installed APK has
  `versionCode >= SOUND_MIN_BUILD`; an old APK (build 1) keeps the default sound until it
  is reinstalled.

### Voice call in the background (build 3+)

With the app in the background or the screen off, Android mutes the microphone and may
freeze the app. While there is a voice call, the app runs a **foreground service**
(`VoiceCallService`, microphone type) with a persistent "In a voice call" notification;
tapping it returns to the app. The site notifies the service through a local plugin
(`VoiceCallPlugin`, called from `frontend/src/lib/voiceBackground.ts`) when the call
connects and when it ends.

- Requires the microphone permission to be already granted; without it the call works, just without the service.
- Uses a partial `WAKE_LOCK` (CPU on with the screen off), with a 12 h safety cap.
- An old APK (build 1 or 2) does not have the plugin: the call continues, but without this protection.
- Devices with aggressive battery saving (some Xiaomi, Samsung, Huawei) may require
  removing Dissonance from the battery restrictions in the Android settings.

**Build 4:** the service also holds a `WifiLock` (Wi-Fi does not sleep with the screen off) and
stops by itself if the app is closed with "clear all". `MainActivity` asks Android to
keep the WebView at high priority and stops the service if the page reloads.

**Automatic reconnection (site, also applies to an old APK):** if the call drops by itself
(network, switch from Wi-Fi to 4G, suspension), the app tries to come back for up to 10 min (2 min on
the web), at growing intervals, and the Phoenix socket keeps reconnecting even in the background
(otherwise the server removes you from the room). Intentional drops (leaving, kicked, joined on
another device, room closed) are not reconnected. Coming back creates a new session: camera and
live have to be turned on again. Code: `frontend/src/lib/voiceResilience.ts`, `useVoice.ts`.

**Build 5:** on the first call, the app asks Android for the battery optimization exemption
(system dialog, only once per install; `REQUEST_IGNORE_BATTERY_OPTIMIZATIONS`).
This is what keeps the call alive on Xiaomi, Huawei and Samsung with aggressive saving. On the site,
when the screen comes back, when the network returns or when the app resumes, the Phoenix socket
gets a real ping (`frontend/src/lib/socketHealth.ts`); if the server does not answer within 4 s, the
connection is closed and rebuilt right away, instead of waiting for the heartbeat to time out. The
channels rejoin by themselves and the voice presence is republished (without duplicating: the old
connection is closed before the new one).

#### Background architecture (decision)

The call runs on **LiveKit JS inside the WebView**; the microphone is captured by the WebView
(`getUserMedia`). Capacitor keeps `KeepRunning=true`, so it does **not** call
`pauseTimers()` when minimized. What keeps everything alive is `VoiceCallService` (foreground,
microphone type, persistent notification, `WAKE_LOCK` + `WifiLock`): without it Android mutes the
microphone and freezes the process. The native engine (Android libwebrtc) was **not** adopted: it
would require rewriting capture, session, signaling, data events (soundboard, annotations) and the
video UI, duplicating what LiveKit JS already does, to cover a risk the service already covers. It
stays as plan B only if the tests below fail on real devices.

| Connection | In the background | Drop detection | Recovery |
|---|---|---|---|
| Media (LiveKit/WebRTC) | Alive while the service exists; microphone and received audio keep going | ICE/`RoomEvent.Disconnected`, `online`/`offline` | LiveKit reconnection; otherwise a new session (`voiceResilience.ts`, up to 10 min) |
| Signaling (Phoenix) | Reconnects even when hidden (`keepAliveInBackground`); 30 s heartbeat | Real ping on return/network/resume (`socketHealth.ts`) | `disconnect()` + `connect()`; channels rejoin and republish the voice |

A socket drop does **not** take down the media (they are separate connections), but the presence
leaves the room if the socket stays dead for too long; hence the ping on return.

#### Test plan on a physical device

Run on at least: Android 14/15 (Pixel or equivalent), a Xiaomi/Redmi (MIUI/HyperOS) and a
Samsung (One UI). Two people in the room: the other one checks the audio and the participant list.
Before: install the build 5 APK, grant microphone and notifications, accept the battery exemption.
Repeat each scenario also **declining** the exemption.

| Scenario | Expected result |
|---|---|
| Minimize during a call | Call continues; "In a voice call" notification |
| Lock the screen for 1 / 10 / 30 min | The other person hears normally; still in the list |
| Open another app / switch between apps | Call continues in both directions |
| Return to Dissonance | Interface in sync (mute, participants, who is speaking) |
| Wi-Fi → 4G and airplane mode for 20 s | Comes back by itself, without touching the app; no duplicate participant |
| Leave the call | Notification disappears; `adb shell dumpsys activity services br.net.arida.dissonance` without the service |
| Clear the app from recents | Service stops |

Record for each test: model, Android version, battery, and whether the person left the room
(`adb logcat -s Capacitor/Console chromium` helps). Only consider the task done when the
30 min scenario passes on all three devices.

### Camera on the phone

On the phone the camera comes out **upright** (`frontend/src/lib/cameraCapture.ts`), front
or back, showing everything the sensor sees instead of a cropped landscape frame. How it
is asked for depends on the system: Android is asked for the sensor's shape (1280x720) and
turns the picture upright itself (asking it for 720x1280 made it crop a thin landscape
strip); iPhone and iPad are asked for 720x1280. The participant tile follows the shape of the image (3:4, no cropping). On
computers nothing changes.

In the call, the phone shows the featured video filling the whole screen, with the header and
controls overlaid (one tap on the image shows/hides them). Your camera stays in a thumbnail
(tap to feature it) and the grid button switches between featured and all
participants. The original aspect ratio is preserved.

### Watching a live in full screen (build 4+)

The Capacitor `WebView` blocks the page's `requestFullscreen`, so the "Full screen" button
on the phone uses the native plugin `ScreenModePlugin` (`ScreenMode.enter/exit`): it hides the system
bars and, for lives (wide image), rotates to landscape; the camera stays free to rotate.
Android's Back, the button or the end of the live exit full screen and restore the previous orientation.
In a phone browser it uses the Fullscreen API + Screen Orientation API. With an old APK, full
screen only works inside the page (without rotating or hiding the bars).

### Cast to the TV (build 7+)

Anyone watching someone's live in a call sees the Cast button, like in Chrome (see
[cast.md](cast.md)). The WebView does not have Chrome's Cast SDK, so the app uses the **Android
Cast SDK** through the `CastPlugin` plugin (`Cast.initialize/requestSession/sendScreenCast/…` and the
`state` event). The TV picker is Android's own. The Application ID comes from the server
(`/api/screen-cast/config`) and is saved so the SDK can resume the session if the app reopens
(`CastOptionsProvider`).

- Requires Google Play Services: without it (e.g. Huawei devices), the button does not appear.
- TV and phone on the same network, without client isolation on the Wi-Fi.
- With the app in the background the TV keeps playing (the call service keeps the app alive).
- An old APK (build 6 or lower) does not have the plugin: the button does not appear.

### Coming back from the background

- The WebView background has the app's color (`backgroundColor` in `capacitor.config.ts`), so
  it never shows white while the page loads.
- Android kills the WebView process to free memory when the app stays in the background for a
  while. `MainActivity` handles this (`onRenderProcessGone`) by recreating only the screen,
  instead of the system taking down the whole app.
- The red "Connection lost" notice only appears if the connection stays down for more than 3 s;
  a quick reconnection when coming back from the background no longer flashes.

Setup, only once:

- **App:** download the `google-services.json` of the project's Android app in Firebase
  (package `br.net.arida.dissonance`) and save it in `mobile/android/app/`. The file is in
  `.gitignore`; without it the APK builds, but push does not work.
- **Server:** generate a service account key (Firebase → Project settings →
  Service accounts → Generate new private key) and put the **contents of the JSON** in the
  `FIREBASE_SERVICE_ACCOUNT_JSON` environment variable. Without it no push is sent and the
  rest works normally. This key is secret: it does not go into the repository.
- The **Firebase Cloud Messaging API (V1)** has to be enabled in the project.
- Run the migrations (`push_tokens`).

The message text goes through Google's servers (FCM) to reach the device.

Code: `backend/lib/dissonance/push.ex`, `push/fcm.ex`,
`frontend/src/lib/pushNotifications.ts`.

## Permissions

- Android: `RECORD_AUDIO`, `CAMERA`, `MODIFY_AUDIO_SETTINGS`, `POST_NOTIFICATIONS`
  (`AndroidManifest.xml`).
- iOS: `NSMicrophoneUsageDescription` and `NSCameraUsageDescription` (`Info.plist`).

## Limitations

- **Screen sharing does not work** on the phone (`getDisplayMedia` does not exist in a WebView).
- Voice and camera depend on the system WebView; they were not tested on a real device.
- Push on Android only. On the iPhone it would need APNs (paid Apple Developer account).
- The app needs internet; without a connection it shows `mobile/www/offline.html`.
