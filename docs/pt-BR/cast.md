# Cast da tela compartilhada (Chromecast)

[English](../cast.md) · **Português (Brasil)**

Quem assiste à live de outra pessoa numa call de voz vê o ícone de Cast no palco. Ao clicar, a
tela compartilhada (imagem e som) vai para a TV, junto com a voz de quem está falando na call.

O Cast não guarda nada no banco: não há sessão, preferência nem histórico.

## Como funciona

```
Navegador (Sender)                 Backend                    TV (Receiver)            LiveKit
   │  POST .../screen-cast/launch ─►│                              │                       │
   │◄─ launchToken (120 s) ─────────│                              │                       │
   │  mensagem do Cast {launch} ────────────────────────────────►  │                       │
   │                                │◄─ POST /receiver/authorize ──│                       │
   │                                │── token LiveKit oculto ─────►│                       │
   │                                                               │── entra como espectador ►
   │                                                               │◄─ tela, som e voz ────│
```

- **Sender** (`frontend/src/components/voice/useScreenCast.ts`, `frontend/src/lib/cast/`): o
  seletor de TV é o do próprio sistema. Depois de conectado, pede o *launch token* ao backend e
  o manda ao Receiver pelo namespace `urn:x-cast:com.dissonance.screencast`. Um sender por
  plataforma, atrás da mesma interface (`CastAdapter`); `castSender()` escolhe:

  | Onde | Sender | Seletor de TV |
  | --- | --- | --- |
  | Chrome e parecidos | `webCastSender.ts` (Cast Web Sender SDK) | o do Chrome |
  | App Android | `capacitorCastSender.ts` → plugin `CastPlugin.java` (Cast SDK do Android) | o do Android (`MediaRouteChooserDialog`) |
  | App nativo (desktop) | `dissonance-core/src/cast/`, em Rust, fora do `castSender()` (ver "App nativo") | a lista do próprio app |
  | App Electron | ainda não: o botão não aparece | — |

  O WebView do Android não tem `chrome.cast`, por isso o app usa o SDK nativo. O plugin só
  aceita mandar o launch token, no namespace do Dissonance; o site não manda mais nada à TV.
- **Backend** (`Dissonance.ScreenCast`, `ScreenCastController`): o *launch token* nomeia o canal, o
  usuário e, opcionalmente, de quem é a live (`sharer`) (`Phoenix.Token`, 120 s). Ao trocá-lo, o
  acesso à call é verificado de novo (`Voice.joinable_channel/2`): quem saiu do servidor nesse
  meio-tempo não recebe nada. O `sharer` só diz ao Receiver qual live tocar; não dá acesso a nada.
  O token vale **uma vez** (`ScreenCast.UsedLaunches`, um id aleatório `jti` em ETS até vencer): se
  uma TV falsa na rede o pegar primeiro, a de verdade falha em vez de as duas assistirem. Cada clique
  no Cast pede um token novo.
- **Só ao lado de quem está na call.** O espectador fica oculto para os outros, então nunca está
  lá sozinho: a pessoa precisa estar naquela call (perguntado ao LiveKit, `Voice.in_call?/2`, não à
  presença) tanto para pegar o launch token quanto na hora de trocá-lo. Depois o espectador a
  acompanha (`Dissonance.Voice`, avisado pelo webhook do LiveKit):
  - quando ela sai da call, ele é tirado (depois de 15 s, para uma conexão que caiu e voltou não
    desligar a TV);
  - quando ela é expulsa, banida, castigada, desconectada por um moderador ou suspensa, ele sai
    junto, mesmo que ela não estivesse na call;
  - quando uma mudança de cargos tira dela "conectar" durante a call, ele sai junto;
  - um espectador que chega quando a pessoa dele não está na sala, ou não pode mais estar, é
    tirado.

  Antes, qualquer membro com "conectar" punha um espectador oculto numa call em que não estava, e
  ele continuava lá depois de uma expulsão ou de um banimento.
- **Receiver** (`cast-receiver/`): entra na sala como espectador **oculto e somente leitura**
  (`hidden`, sem publicar, sem dados, 5 min) e toca a tela, o som dela e as vozes. O microfone
  de quem está assistindo não é repetido na TV (daria eco).

## Economia de dados e fluidez

- **Quem transmitiu para de receber a live.** Enquanto a TV toca a live de alguém, o app/navegador
  de quem iniciou o cast deixa de assiná-la (`applySubscriptions` em `useVoice.ts`, estado em
  `stores/screenCastStore.ts`) e mostra no lugar da tela *"Em transmissão: (TV). Para voltar a
  assistir aqui, pare o cast na TV."* (`ScreenCastNotice`). Ao parar o cast (pela TV, pelo menu do
  Chrome ou pelo botão), a live volta sozinha, se a pessoa ainda a estava assistindo. Sair da call
  ou o fim da live também encerram o cast.
- **A TV baixa só o que toca.** O Receiver entra com `autoSubscribe: false` e pede apenas a tela e o
  som de quem está sendo assistido (`sharer`) e as vozes. Câmeras e outras lives nunca são baixadas.
- **Atraso baixo.** O Receiver pede `setPlayoutDelay(0.1)` em todas as faixas (a mesma no vídeo e no
  áudio, para não perder a sincronia labial). É uma dica ao navegador: se o Chromium da TV não a
  conhece, nada muda. `adaptiveStream` e `dynacast` ficam desligados (a TV mostra um vídeo só).
- **Limite honesto:** o atraso e as travadas dependem da rede, do LiveKit e do decodificador da TV.
  Só o aparelho mostra se ficou fluido.

Todos os membros que podem entrar na call podem transmitir para a TV; não há permissão própria.

## Configuração

| Variável | Para quê |
| --- | --- |
| `CAST_APPLICATION_ID` | ID do Custom Receiver (Google Cast SDK Developer Console). Público. |
| `CAST_RECEIVER_URL` | Endereço HTTPS público do Receiver. A origem dele é a única, além de `FRONTEND_URL`, aceita em `/api/screen-cast/receiver/*`. |
| `LIVEKIT_CAST_URL` | Endereço do LiveKit que a TV recebe. Precisa ser `wss://` e alcançável pela TV. Vazio = usa `LIVEKIT_URL`. |

Qualquer uma das duas primeiras vazia = Cast desligado: o botão não aparece.

## API

| Rota | Quem chama | Resposta |
| --- | --- | --- |
| `GET /api/screen-cast/config` | app web (sessão) | `{data: {enabled, applicationId}}` |
| `POST /api/channels/:id/screen-cast/launch` | app web (sessão) | corpo `{sharer?}`; `{data: {launchToken, expiresIn}}`; `403` sem acesso ou fora da call; `503` desligado |
| `POST /api/screen-cast/receiver/authorize` | Receiver (sem sessão) | `{token, url, room, identity, sharer}`; `401` token inválido, vencido ou já usado, ou a pessoa não está mais na call |

O `authorize` tem limite de 30 tentativas por minuto por IP (`AuthRateLimit`).

## App nativo (desktop)

O mesmo fluxo, com o protocolo do Cast (CASTV2) falado pelo próprio app, em `dissonance-core/src/cast/`:

| Módulo | Papel |
| --- | --- |
| `discovery.rs` | mDNS/DNS-SD de `_googlecast._tcp` (crate `mdns-sd`), só durante uma call. Lista só aparelhos com saída de vídeo (`ca` bit 0); caixas de som e grupos ficam de fora |
| `channel.rs` | TLS na porta 8009. O certificado da TV é autoassinado: não há cadeia a verificar, mas a assinatura do handshake é conferida com a chave dele. Só conecta a endereços achados pelo mDNS |
| `proto.rs` | Quadro de 4 bytes (tamanho) + `CastMessage` em protobuf, codificada à mão (7 campos) |
| `session.rs` | `CONNECT` → `LAUNCH` do Application ID → `CONNECT` ao `transportId` do Receiver → `{type: "launch", launchToken}`; `PING`/`PONG` a cada 5 s; `STOP` ao parar |

- O botão de Cast fica na barra da call, ao lado de "Parar de assistir", quando há uma live de outra
  pessoa no palco. Ele abre a lista de TVs da rede. Durante o cast, o palco mostra o aviso
  "Em transmissão" no lugar da live, e o app deixa de recebê-la (`Store::casting_live`).
- O cast acaba ao parar (botão ou aviso), quando a TV fecha o Receiver, ao sair da call e quando
  a live termina. Fechar o app também encerra: a TV fecha o Receiver 5 s depois.
- **Canal com criptografia de ponta a ponta:** o Cast não é oferecido (a TV não tem a chave).
- **Diagnóstico:** `cargo run -p dissonance-core --example cast_probe` lista as TVs da rede e o que
  cada uma está rodando, sem abrir nada nela. TV que não aparece ali também não aparece no menu.
- **Limites:** sem verificação de autenticidade do aparelho (o *deviceauth* do Google); por isso o
  launch token vale uma vez. No Windows, a primeira busca pode pedir liberação no firewall (UDP
  5353). No macOS, o app precisa da permissão de "Rede local".

## Receiver (`cast-receiver/`)

App estático, sem build. Carrega o CAF Receiver SDK do `gstatic.com` e o `livekit-client`
vendorizado em `receiver/vendor/` (Apache-2.0; ver `LICENSE-livekit-client`).

| Módulo | Papel |
| --- | --- |
| `screencast.js` | Liga o SDK do Cast ao LiveKit: troca o token, entra na sala, escolhe o que tocar |
| `mixer.js` | Um `<audio>` por faixa de som (tela e vozes) |
| `ui.js`, `messages.js` | Tela discreta (marca, esperando, carregando, erro) em 9 idiomas |
| `vendor/polyfills.js` | `Object.hasOwn`, `Array.prototype.at`, `queueMicrotask`, `crypto.randomUUID`: o Chromium de algumas TVs é antigo e o `livekit-client` quebra sem eles |

O volume geral é o da própria TV. `API_BASE` (origem do backend) é gravada no `config.js`
**dentro da imagem**; o Receiver nunca a recebe do Sender.

### Publicar

```bash
docker build -f cast-receiver/Dockerfile --build-arg API_BASE=https://SEU-BACKEND -t dissonance-cast-receiver .
docker run -d -p 127.0.0.1:8080:8080 dissonance-cast-receiver   # HTTPS pelo proxy da frente
```

1. Publique em HTTPS, por exemplo `https://cast.dissonance.com.br/receiver/`.
2. No Google Cast SDK Developer Console, registre um **Custom Receiver** com essa URL e anote o
   Application ID (taxa única de US$ 5). Enquanto não publicado, registre a TV como dispositivo
   de teste pelo número de série.
3. No `.env` do backend: `CAST_APPLICATION_ID`, `CAST_RECEIVER_URL` e, se a TV não alcança o
   `LIVEKIT_URL`, `LIVEKIT_CAST_URL`.
4. Para testar localmente, um túnel HTTPS para a porta do Receiver serve de URL. A TV precisa
   alcançar o LiveKit: com um LiveKit local, a mídia passa pela rede da casa (`node_ip` e as
   portas 7881 TCP / 7882 UDP) e a sinalização por um túnel `wss://`.

O `Caddyfile` do Receiver só serve `/receiver/*`, sem CSP de scripts/mídia: uma política estrita
não foi testada num Chromecast e só entra depois de testada.

## Testes

- Backend: `test/dissonance/screen_cast_test.exs`, `test/dissonance_web/controllers/screen_cast_controller_test.exs`.
- Frontend: `webCastSender.test.ts` (SDK falso), `capacitorCastSender.test.ts` (plugin falso), `useScreenCast.test.ts`, `screenCastStore.test.ts`, `ScreenCastNotice.test.tsx`.
- App nativo: `cargo test -p dissonance-core cast::` (protobuf contra bytes de referência, parser
  do mDNS, sessão contra uma TV falsa).
- Receiver: `cd cast-receiver && npm test` (`node --test`, SDK e LiveKit falsos). CI própria em
  `.github/workflows/ci-cast-receiver.yml`.
- **Nada disso substitui o aparelho.** SDKs falsos provam a lógica, não que o Chromecast aceita o
  `livekit-client`, o áudio ou o WebRTC.

### Testado em aparelho

| Item | Resultado |
| --- | --- |
| Aparelho | TV Samsung 55" (Chromium antigo; precisou dos polyfills) |
| Seletor mostra a TV, conecta | Funciona |
| Imagem da tela compartilhada | Funciona |
| Som da tela compartilhada | Funciona |
| Voz de quem está na call | Funciona |

Não testado: queda de Wi-Fi e retorno, token vencido com a TV já dentro, vários espectadores.
**Ainda sem teste no aparelho:** economia de dados (o app parar de receber a live em cast) e o
atraso reduzido (`setPlayoutDelay`).

### Lições do aparelho

- **Volume:** passar o áudio por um `GainNode` (Web Audio) para ficar mais alto que 100% deixou a
  TV muda, mesmo com o analisador vendo sinal. O Receiver usa `<audio>` simples; para mais volume,
  use o da TV (`CastAdapter.setVolume`).
- **Túnel do LiveKit:** o Receiver exige `wss://`; um endereço `https://` é trocado por `wss://`.
