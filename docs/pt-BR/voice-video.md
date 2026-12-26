# Arquitetura de Canais de Voz e Vídeo (WebRTC + LiveKit)

[English](../voice-video.md) · **Português (Brasil)**

Este documento descreve como o áudio, vídeo, compartilhamento de tela e controles de voz funcionam no Dissonance.

---

## 1. Visão Geral da Arquitetura

O Dissonance adota um modelo híbrido:
1. **Sinalização e Metadados:** Trafegam via Phoenix Channels (`ChannelChannel` e `UserSocket`) para sincronizar a lista de membros conectados na sala, status de microfone (mutado/desmutado), ensurdecimento e permissões.
2. **Mídia de Alta Performance (SFU):** Trafega diretamente entre o navegador do usuário e o servidor LiveKit via WebRTC (UDP).

```
   [ Usuário A ] ── WebRTC (Opus/VP8/H.264) ──► [ LiveKit SFU ] ── WebRTC ──► [ Usuário B ]
         │                                                                            ▲
         │                                                                            │
         └──── Phoenix Channels (Presença, Mute, Volume, Ações) ──────────────────────┘
```

---

## 2. Controles de Áudio do Usuário

Na barra inferior (`UserBar.tsx` e `VoiceControlsBar.tsx`):
- **Mutar / Desmutar Microfone:** Controla localmente a track de microfone (`audioTrack.mute() / unmute()`) e emite o evento para os demais membros.
- **Ensurdecer (Deafen):** Muta o microfone e suspende o áudio recebido de todos os outros participantes.
- **Indicador de Fala (Green Ring):** O LiveKit emite eventos de `activeSpeakerObserver` com medição de decibéis em tempo real, acionando o anel verde luminoso ao redor do avatar do participante que está falando.

---

## 3. Compartilhamento de Tela e Câmera

- O botão de vídeo ativa a captura de `navigator.mediaDevices.getUserMedia({ video: true })` e publica a faixa de vídeo para o LiveKit.
- O botão de compartilhamento de tela ativa `navigator.mediaDevices.getDisplayMedia()` e transmite o stream com resolução adaptativa e o áudio da tela compartilhada.

### Áudio da transmissão x áudio da chamada

São trilhas LiveKit independentes, nunca misturadas: `microphone` (voz), `screen_share` (vídeo) e `screen_share_audio` (som da tela). Cada trilha de áudio remota é tocada uma única vez, em um `<audio>` criado em `useVoice` (`TrackSubscribed`).

O som do próprio Dissonance (vozes da call, notificações, sons de interface) **nunca** entra no `screen_share_audio`:

- **Navegador / app Electron:** `getDisplayMedia` pede `restrictOwnAudio: true` (`SCREEN_AUDIO` em `lib/screenShare.ts`) e `selfBrowserSurface: 'exclude'` (a aba do Dissonance não é oferecida: o áudio dela é o Voice Chat). Se o navegador devolver uma trilha que reporta `restrictOwnAudio: false`, ela é descartada e a transmissão sai sem áudio. Navegadores não permitem áudio de uma janela individual: só de aba ou, em alguns sistemas, do sistema inteiro.
- **App nativo (Windows 10 2004+):** WASAPI process loopback. Ao compartilhar uma **janela**, só a árvore de processos dela (`PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE`); ao compartilhar uma **tela**, o sistema inteiro **menos** o processo do Dissonance (`EXCLUDE_TARGET_PROCESS_TREE`). Sem escopo seguro (janela do próprio Dissonance, Linux) a transmissão sai sem áudio.
- **App nativo (macOS 14+):** ScreenCaptureKit, no que a pessoa escolheu no seletor do sistema (lá, o único jeito de compartilhar; antes do macOS 14 o app não compartilha a tela). Uma **janela** traz o som do programa a que ela pertence, uma **tela** o do sistema inteiro, sempre **menos** o processo do Dissonance (`excludesCurrentProcessAudio`).
