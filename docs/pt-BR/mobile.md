# App Android e iPhone (WebView)

[English](../mobile.md) · **Português (Brasil)**

A pasta `mobile/` tem os projetos nativos (Capacitor) que abrem o site hospedado
(`https://www.dissonance.com.br/app/`) dentro de um WebView. O app não tem cópia do
front-end: toda atualização do site vale na hora, sem publicar o app de novo.

Para apontar para outro servidor, defina `DISSONANCE_URL` antes de `npx cap sync`.

## Gerar o APK (Android)

Precisa de JDK 21 e do Android SDK com a plataforma `android-36`.

```powershell
cd mobile
npm install
$env:JAVA_HOME = "<pasta do JDK 21>"
$env:ANDROID_HOME = "$env:LOCALAPPDATA\Android\Sdk"
npm run android:debug
```

O APK sai em `mobile/android/app/build/outputs/apk/debug/app-debug.apk`. Copie para o
celular e instale (é preciso permitir "instalar apps desconhecidos").

### APK assinado (release)

1. Crie uma chave **uma vez** e guarde fora do repositório (se perder, não dá para
   atualizar o app já instalado):
   `keytool -genkey -v -keystore dissonance.keystore -alias dissonance -keyalg RSA -keysize 2048 -validity 10000`
2. Assine o `app-release-unsigned.apk` gerado por `npm run android:release` com
   `apksigner` (Android SDK `build-tools`) ou configure `signingConfigs` em
   `mobile/android/app/build.gradle` lendo a senha de variáveis de ambiente.

`*.keystore` e `*.jks` estão no `.gitignore`.

## iPhone (iOS)

O projeto Xcode já está em `mobile/ios/`, mas **só compila em um Mac** com Xcode.

```bash
cd mobile
npm install
npx cap sync ios
npx cap open ios
```

No Xcode, escolha o seu time (Apple Developer, US$ 99/ano para instalar fora do modo de
teste de 7 dias) e rode no aparelho. Não há workflow de CI para isso, para não gastar
minutos do GitHub Actions.

## Login com Google

O Google bloqueia login dentro de WebView. No app, o botão "Entrar com Google" abre o
navegador do sistema e volta pelo link `dissonance://auth?code=…&state=…`:

1. O app gera um PKCE (`verifier`/`challenge`) e um `state` e abre
   `/auth/desktop/google?mobile=1&state=…&code_challenge=…`.
2. Depois do Google, o servidor redireciona para `dissonance://auth` (destino fixo, nunca
   vindo da requisição) com um código de uso único.
3. O app faz `POST /auth/desktop/session` com o código e o `verifier`, e o cookie de
   sessão fica no próprio WebView.

Código: `frontend/src/lib/mobileLogin.ts` e `AuthController.native_request`.

## Notificações push (Android)

O `Notification` da web não existe no WebView e o socket cai com o app fechado, então as
mensagens chegam por push do Firebase Cloud Messaging (FCM).

1. Ao entrar, o app pede a permissão, pega o token FCM do aparelho e o registra em
   `POST /api/me/push-token`. Ao sair da conta, remove em `DELETE /api/me/push-token`.
2. Quando chega uma mensagem direta ou de canal, o servidor (`Dissonance.Push`) envia o
   push para quem **não está com o app em uso** e não está em "não perturbar". Canais
   silenciados ou em "só menções" (modo foco, também do servidor inteiro) e servidores com
   "Notificar no celular" desligado já são filtrados antes. Quem está com o app
   aberto continua recebendo pelo socket.
   - O app avisa o servidor quando vai para segundo plano (`set_active` no canal
     `presence:global`). O socket pode ficar aberto por um tempo em segundo plano, e sem
     esse aviso o usuário pareceria "online" e não receberia o push.
   - O app cria o canal de notificação `messages_v2` com importância alta (banner e som,
     como o Discord). O servidor manda o push nesse canal; sem ele o Android usa um canal
     padrão discreto.
3. Tocar na notificação abre a conversa (`/app/dm/:id` ou `/app/servers/:id/channels/:id`).
4. Ninguém é avisado quando alguém entra num canal de voz: a lista de canais já mostra
   quem está em cada sala.

### Sons

- **Notificação no celular:** o canal usa o som próprio `dissonance_notify`
  (`mobile/android/app/src/main/res/raw/dissonance_notify.wav`, três notas subindo). Para
  gerar de novo: `python3 mobile/scripts/make-notification-sound.py`.
- **Dentro do app** (sintetizados no navegador, `frontend/src/lib/soundEffects.ts`), sons
  diferentes para: live começou, live terminou, câmera ligada e câmera desligada. Tocam
  para quem faz a ação, mesmo se o sistema ou o navegador encerrar o compartilhamento.
- O Android **não deixa trocar o som de um canal que já existe**. Por isso, mudar o som
  exige: novo id de canal (`MESSAGES_CHANNEL_ID` em `pushNotifications.ts` e `@channel_id`
  em `push/fcm.ex`), `versionCode` maior em `mobile/android/app/build.gradle` e
  `SOUND_MIN_BUILD` igual a ele. O app só cria o canal com som se o APK instalado tem
  `versionCode >= SOUND_MIN_BUILD`; APK antigo (build 1) continua com o som padrão até ser
  reinstalado.

### Chamada de voz em segundo plano (build 3+)

Com o app em segundo plano ou a tela apagada, o Android silencia o microfone e pode
congelar o app. Enquanto há uma chamada de voz, o app roda um **serviço em primeiro plano**
(`VoiceCallService`, tipo microfone) com uma notificação fixa "Em chamada de voz"; tocar nela
volta ao app. O site avisa o serviço por um plugin local (`VoiceCallPlugin`, chamado de
`frontend/src/lib/voiceBackground.ts`) quando a chamada conecta e termina.

- Precisa da permissão de microfone já concedida; sem ela a chamada funciona, só sem o serviço.
- Usa um `WAKE_LOCK` parcial (CPU ligada com a tela apagada), com teto de 12 h de segurança.
- APK antigo (build 1 ou 2) não tem o plugin: a chamada continua, mas sem esta proteção.
- Aparelhos com economia de bateria agressiva (alguns Xiaomi, Samsung, Huawei) podem exigir
  tirar o Dissonance das restrições de bateria nas configurações do Android.

**Build 4:** o serviço também segura um `WifiLock` (o Wi-Fi não dorme com a tela apagada) e
encerra sozinho se o app for fechado pelo "limpar tudo". O `MainActivity` pede ao Android que
mantenha o WebView com prioridade alta e encerra o serviço se a página recarregar.

**Reconexão automática (site, vale para APK antigo também):** se a chamada cair sozinha
(rede, troca de Wi-Fi para 4G, suspensão), o app tenta voltar por até 10 min (2 min na web), com
intervalos crescentes, e o socket do Phoenix continua reconectando mesmo em segundo plano
(senão o servidor tira você da sala). Quedas intencionais (sair, expulso, entrou em outro
aparelho, sala encerrada) não são reconectadas. Voltar cria uma sessão nova: câmera e live
precisam ser ligadas de novo. Código: `frontend/src/lib/voiceResilience.ts`, `useVoice.ts`.

**Build 5:** na primeira chamada, o app pede ao Android a isenção de otimização de bateria
(diálogo do sistema, uma única vez por instalação; `REQUEST_IGNORE_BATTERY_OPTIMIZATIONS`).
É o que segura a chamada em Xiaomi, Huawei e Samsung com economia agressiva. No site, ao voltar
para a tela, quando a rede voltar ou o app retomar, o socket do Phoenix recebe um ping de verdade
(`frontend/src/lib/socketHealth.ts`); se o servidor não responde em 4 s, a conexão é fechada e
refeita na hora, em vez de esperar o heartbeat estourar. Os canais reentram sozinhos e a
presença de voz é republicada (sem duplicar: a conexão velha é fechada antes da nova).

#### Arquitetura em segundo plano (decisão)

A chamada roda no **LiveKit JS dentro do WebView**; o microfone é capturado pelo WebView
(`getUserMedia`). O Capacitor mantém `KeepRunning=true`, então ele **não** chama
`pauseTimers()` ao minimizar. O que mantém tudo vivo é o `VoiceCallService` (primeiro plano,
tipo microfone, notificação fixa, `WAKE_LOCK` + `WifiLock`): sem ele o Android silencia o
microfone e congela o processo. O motor nativo (libwebrtc Android) **não** foi adotado: exigiria
reescrever captura, sessão, sinalização, eventos de dados (soundboard, anotações) e a UI de
vídeo, duplicando o que o LiveKit JS já faz, para cobrir um risco que o serviço já cobre. Fica
como plano B só se os testes abaixo falharem em aparelhos reais.

| Conexão | Em segundo plano | Detecção de queda | Recuperação |
|---|---|---|---|
| Mídia (LiveKit/WebRTC) | Viva enquanto o serviço existir; microfone e áudio recebido seguem | ICE/`RoomEvent.Disconnected`, `online`/`offline` | Reconexão do LiveKit; senão nova sessão (`voiceResilience.ts`, até 10 min) |
| Sinalização (Phoenix) | Reconecta mesmo oculto (`keepAliveInBackground`); heartbeat 30 s | Ping real ao voltar/rede/retomar (`socketHealth.ts`) | `disconnect()` + `connect()`; canais reentram e republicam a voz |

A queda do socket **não** derruba a mídia (são conexões separadas), mas a presença sai da sala
se o socket ficar morto por muito tempo; por isso o ping ao voltar.

#### Plano de testes em aparelho físico

Rodar em pelo menos: Android 14/15 (Pixel ou equivalente), um Xiaomi/Redmi (MIUI/HyperOS) e um
Samsung (One UI). Duas pessoas na sala: a outra confere o áudio e a lista de participantes.
Antes: instalar o APK build 5, conceder microfone e notificações, aceitar a isenção de bateria.
Repetir cada cenário também **recusando** a isenção.

| Cenário | Resultado esperado |
|---|---|
| Minimizar durante chamada | Chamada continua; notificação "Em chamada de voz" |
| Bloquear tela por 1 / 10 / 30 min | A outra pessoa ouve normalmente; continua na lista |
| Abrir outro app / alternar entre apps | Chamada continua nos dois sentidos |
| Retornar ao Dissonance | Interface sincronizada (mudo, participantes, quem fala) |
| Wi-Fi → 4G e modo avião 20 s | Volta sozinha, sem tocar no app; sem participante duplicado |
| Sair da chamada | Notificação some; `adb shell dumpsys activity services br.net.arida.dissonance` sem o serviço |
| Limpar o app dos recentes | Serviço encerra |

Registrar por teste: modelo, versão do Android, bateria, e se a pessoa saiu da sala
(`adb logcat -s Capacitor/Console chromium` ajuda). Só considerar a tarefa concluída quando o
cenário de 30 min passar nos três aparelhos.

### Câmera no celular

No celular a câmera sai **em pé** (`frontend/src/lib/cameraCapture.ts`), frontal ou
traseira, mostrando tudo o que o sensor vê em vez de um quadro paisagem recortado. O pedido
depende do sistema: ao Android pede-se o formato do sensor (1280x720), e ele mesmo gira a
imagem para a posição do celular (pedir 720x1280 fazia ele recortar uma faixa horizontal
fina); ao iPhone e ao iPad pede-se 720x1280. O quadro do participante acompanha o formato da imagem (3:4, sem cortar). Em
computadores nada muda.

Na chamada, o celular mostra o vídeo em destaque ocupando a tela inteira, com cabeçalho e
controles sobrepostos (um toque na imagem mostra/esconde). Sua câmera fica numa miniatura
(toque para ver em destaque) e o botão de grade alterna entre destaque e todos os
participantes. A proporção original é preservada.

### Assistir live em tela cheia (build 4+)

O `WebView` do Capacitor bloqueia o `requestFullscreen` da página, então o botão "Tela Cheia"
no celular usa o plugin nativo `ScreenModePlugin` (`ScreenMode.enter/exit`): esconde as barras
do sistema e, para lives (imagem larga), gira para paisagem; câmera continua livre para girar.
Voltar do Android, o botão ou o fim da live saem da tela cheia e restauram a orientação anterior.
Em navegador de celular usa a Fullscreen API + Screen Orientation API. Com APK antigo, a tela
cheia funciona só dentro da página (sem girar nem esconder as barras).

### Cast para a TV (build 7+)

Quem assiste à live de alguém numa call vê o botão de Cast, como no Chrome (ver
[cast.md](cast.md)). O WebView não tem o SDK de Cast do Chrome, então o app usa o **Cast SDK do
Android** pelo plugin `CastPlugin` (`Cast.initialize/requestSession/sendScreenCast/…` e o evento
`state`). O seletor de TVs é o do próprio Android. O Application ID vem do servidor
(`/api/screen-cast/config`) e fica salvo para o SDK retomar a sessão se o app reabrir
(`CastOptionsProvider`).

- Precisa do Google Play Services: sem ele (ex.: aparelhos Huawei), o botão não aparece.
- TV e celular na mesma rede, sem isolamento de clientes no Wi-Fi.
- Com o app em segundo plano a TV continua tocando (o serviço da chamada mantém o app vivo).
- APK antigo (build 6 ou menos) não tem o plugin: o botão não aparece.

### Voltar do segundo plano

- O fundo do WebView tem a cor do app (`backgroundColor` em `capacitor.config.ts`), então
  nunca aparece branco enquanto a página carrega.
- O Android encerra o processo do WebView para liberar memória quando o app fica um tempo em
  segundo plano. O `MainActivity` trata isso (`onRenderProcessGone`) recriando só a tela, em
  vez de o sistema derrubar o app inteiro.
- O aviso vermelho "Conexão perdida" só aparece se a conexão ficar fora por mais de 3 s; uma
  reconexão rápida ao voltar do segundo plano não pisca mais.

Configuração, uma vez só:

- **App:** baixe o `google-services.json` do app Android do projeto no Firebase
  (pacote `br.net.arida.dissonance`) e salve em `mobile/android/app/`. O arquivo está no
  `.gitignore`; sem ele o APK compila, mas o push não funciona.
- **Servidor:** gere uma chave de service account (Firebase → Configurações do projeto →
  Contas de serviço → Gerar nova chave privada) e coloque o **conteúdo do JSON** na
  variável de ambiente `FIREBASE_SERVICE_ACCOUNT_JSON`. Sem ela nenhum push é enviado e o
  resto funciona normal. Essa chave é secreta: não vai para o repositório.
- A API **Firebase Cloud Messaging API (V1)** precisa estar ativada no projeto.
- Rode as migrations (`push_tokens`).

O texto da mensagem passa pelos servidores do Google (FCM) para chegar ao aparelho.

Código: `backend/lib/dissonance/push.ex`, `push/fcm.ex`,
`frontend/src/lib/pushNotifications.ts`.

## Permissões

- Android: `RECORD_AUDIO`, `CAMERA`, `MODIFY_AUDIO_SETTINGS`, `POST_NOTIFICATIONS`
  (`AndroidManifest.xml`).
- iOS: `NSMicrophoneUsageDescription` e `NSCameraUsageDescription` (`Info.plist`).

## Limitações

- **Compartilhar tela não funciona** no celular (`getDisplayMedia` não existe em WebView).
- Voz e câmera dependem do WebView do sistema; não foram testadas em aparelho real.
- Push só no Android. No iPhone seria preciso APNs (conta Apple Developer paga).
- O app precisa de internet; sem conexão mostra `mobile/www/offline.html`.
