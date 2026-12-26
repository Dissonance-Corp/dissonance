# Voice and Video Channel Architecture (WebRTC + LiveKit)

**English** · [Português (Brasil)](pt-BR/voice-video.md)

This document describes how audio, video, screen sharing and voice controls work in Dissonance.

---

## 1. Architecture Overview

Dissonance uses a hybrid model:
1. **Signaling and Metadata:** Travel over Phoenix Channels (`ChannelChannel` and `UserSocket`) to synchronize the list of members connected to the room, microphone status (muted/unmuted), deafening and permissions.
2. **High-Performance Media (SFU):** Travels directly between the user's browser and the LiveKit server over WebRTC (UDP).

```
   [ User A ] ── WebRTC (Opus/VP8/H.264) ──► [ LiveKit SFU ] ── WebRTC ──► [ User B ]
         │                                                                      ▲
         │                                                                      │
         └──── Phoenix Channels (Presence, Mute, Volume, Actions) ──────────────┘
```

---

## 2. User Audio Controls

In the bottom bar (`UserBar.tsx` and `VoiceControlsBar.tsx`):
- **Mute / Unmute Microphone:** Controls the microphone track locally (`audioTrack.mute() / unmute()`) and emits the event to the other members.
- **Deafen:** Mutes the microphone and suspends the audio received from all other participants.
- **Speaking Indicator (Green Ring):** LiveKit emits `activeSpeakerObserver` events with real-time decibel measurement, triggering the glowing green ring around the avatar of the participant who is speaking.

---

## 3. Screen Sharing and Camera

- The video button starts the capture from `navigator.mediaDevices.getUserMedia({ video: true })` and publishes the video track to LiveKit.
- The screen share button starts `navigator.mediaDevices.getDisplayMedia()` and transmits the stream with adaptive resolution and the audio of the shared screen.

### Stream audio vs. call audio

They are independent LiveKit tracks, never mixed: `microphone` (voice), `screen_share` (video) and `screen_share_audio` (screen sound). Each remote audio track is played only once, in an `<audio>` created in `useVoice` (`TrackSubscribed`).

The sound of Dissonance itself (voices in the call, notifications, interface sounds) **never** goes into `screen_share_audio`:

- **Browser / Electron app:** `getDisplayMedia` asks for `restrictOwnAudio: true` (`SCREEN_AUDIO` in `lib/screenShare.ts`) and `selfBrowserSurface: 'exclude'` (the Dissonance tab isn't offered: its audio is the Voice Chat). If the browser returns a track that reports `restrictOwnAudio: false`, it is discarded and the stream goes out without audio. Browsers don't allow audio from an individual window: only from a tab or, on some systems, from the whole system.
- **Native app (Windows 10 2004+):** WASAPI process loopback. When sharing a **window**, only its process tree (`PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE`); when sharing a **screen**, the whole system **minus** the Dissonance process (`EXCLUDE_TARGET_PROCESS_TREE`). Without a safe scope (a window of Dissonance itself, Linux) the stream goes out without audio.
- **Native app (macOS 14+):** ScreenCaptureKit, on what the person chose in the system's picker (the only way to share there; before macOS 14 the app can't share the screen). A **window** brings the sound of the program it belongs to, a **screen** the whole system, always **minus** the Dissonance process (`excludesCurrentProcessAudio`).
