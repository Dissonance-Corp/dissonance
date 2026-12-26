// O Receiver do Cast de tela: a TV entra na sala da call como espectador oculto (somente leitura)
// e reproduz a tela compartilhada, o som dela e a voz de quem está na call. Tudo o que o SDK do Cast
// e o LiveKit entregam chega por `deps`, para os testes rodarem sem TV.
//
// Fluxo: o Sender (navegador de quem assiste) manda por uma mensagem do Cast o launch token
// (uso curto, só nomeia canal e usuário); o Receiver o troca no backend pelo token do LiveKit.

export var NAMESPACE = 'urn:x-cast:com.dissonance.screencast'
/** Sem Sender por tanto tempo, a TV encerra o app (recarregar a página do Sender não deve derrubá-lo). */
export var SENDER_GONE_MS = 5000
/**
 * Fila mínima do jitter buffer (segundos), a mesma no vídeo e em todo áudio para a imagem e o som não
 * se separarem. É só uma dica ao navegador: se o Chromium da TV não a conhece, nada muda.
 */
export var PLAYOUT_DELAY_S = 0.1

var SCREEN = 'screen_share'
var SCREEN_AUDIO = 'screen_share_audio'
var MICROPHONE = 'microphone'

/**
 * @param {object} deps
 * @param {object} deps.cast           O namespace `cast` do SDK.
 * @param {string} deps.apiBase        Origem do backend (config.js; nunca vem do Sender).
 * @param {typeof fetch} deps.fetchImpl
 * @param {object} deps.livekit        O módulo `livekit-client` (window.LivekitClient).
 * @param {HTMLVideoElement} deps.video
 * @param {ReturnType<import('./mixer.js').createMixer>} deps.mixer   Toca o som da tela e a voz da call.
 * @param {ReturnType<import('./ui.js').createUi>} deps.ui
 * @param {typeof setTimeout} [deps.setTimeoutFn]
 * @param {(...args: unknown[]) => void} [deps.log]
 */
export function createScreenReceiver(deps) {
  var cast = deps.cast
  var ui = deps.ui
  var lk = deps.livekit
  var setTimeoutFn = deps.setTimeoutFn || setTimeout
  var log = deps.log || function () {}
  var context = cast.framework.CastReceiverContext.getInstance()

  var room = null
  var starting = false
  var lastToken = null
  var attachedVideo = null
  // Quem está assistindo: a TV não repete o próprio microfone dessa pessoa (ela está na sala, daria eco).
  var viewerIdentity = null
  // De quem é a tela que a TV toca (null = qualquer uma). O resto da live nem é baixado.
  var sharerIdentity = null

  function authorizeUrl() {
    return String(deps.apiBase).replace(/\/+$/, '') + '/api/screen-cast/receiver/authorize'
  }

  /** Troca o launch token pelas credenciais do LiveKit; rejeita sinalização sem TLS. */
  async function authorize(launchToken) {
    var res = await deps.fetchImpl(authorizeUrl(), {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ launch_token: launchToken }),
    })
    if (!res.ok) throw new Error('authorize ' + res.status)
    var grant = await res.json()
    if (!grant || typeof grant.token !== 'string' || typeof grant.url !== 'string') throw new Error('bad grant')
    var url = grant.url.replace(/^https:\/\//, 'wss://')
    if (!/^wss:\/\//.test(url)) throw new Error('insecure livekit url')
    return {
      token: grant.token,
      url: url,
      identity: typeof grant.identity === 'string' ? grant.identity : null,
      sharer: typeof grant.sharer === 'string' && grant.sharer !== '' ? grant.sharer : null,
    }
  }

  /** O que a TV precisa receber: a tela (e o som dela) de quem está sendo assistido, e as vozes. Câmeras, nunca. */
  function wanted(source, participant) {
    if (source === SCREEN || source === SCREEN_AUDIO) {
      return sharerIdentity === null || (participant && participant.identity === sharerIdentity)
    }
    if (source === MICROPHONE) return !(participant && participant.identity === viewerIdentity)
    return false
  }

  /** A sala foi entrada sem receber nada automaticamente: pede aqui só o que a TV vai tocar. */
  function subscribeWanted(publication, participant) {
    var want = wanted(publication.source, participant)
    if (publication.isDesired !== want) publication.setSubscribed(want)
  }

  function lowerPlayoutDelay(track) {
    if (typeof track.setPlayoutDelay !== 'function') return
    try {
      track.setPlayoutDelay(PLAYOUT_DELAY_S)
    } catch (e) {
      log('playout delay failed', e)
    }
  }

  function detachVideo() {
    if (attachedVideo) attachedVideo.detach()
    attachedVideo = null
  }

  function onSubscribed(track, publication, participant) {
    lowerPlayoutDelay(track)
    if (track.source === SCREEN) {
      detachVideo()
      attachedVideo = track
      track.attach(deps.video)
      ui.showPlaying()
    } else if (track.source === SCREEN_AUDIO) {
      deps.mixer.add(track.sid, track)
    } else if (track.source === MICROPHONE) {
      if (participant && participant.identity === viewerIdentity) return
      deps.mixer.add(track.sid, track)
    }
  }

  function onUnsubscribed(track) {
    if (attachedVideo === track) {
      detachVideo()
      ui.showWaitingShare()
    } else {
      deps.mixer.remove(track.sid)
    }
  }

  async function leave() {
    detachVideo()
    deps.mixer.clear()
    var current = room
    room = null
    if (current) {
      try {
        await current.disconnect()
      } catch (e) {
        log('disconnect failed', e)
      }
    }
  }

  async function launch(launchToken) {
    // O mesmo token não entra duas vezes na sala (o launch token é de uso curto, não repetível).
    if (starting || launchToken === lastToken) return
    starting = true
    lastToken = launchToken
    var stage = 'authorize'
    try {
      ui.showLoading('')
      await leave()
      var grant = await authorize(launchToken)

      stage = 'room'
      var next = new lk.Room({ adaptiveStream: false, dynacast: false })
      next.on(lk.RoomEvent.TrackPublished, function (publication, participant) {
        if (room === next) subscribeWanted(publication, participant)
      })
      next.on(lk.RoomEvent.TrackSubscribed, onSubscribed)
      next.on(lk.RoomEvent.TrackUnsubscribed, onUnsubscribed)
      next.on(lk.RoomEvent.Disconnected, function () {
        if (room !== next) return
        room = null
        detachVideo()
        deps.mixer.clear()
        ui.showError('revoked', '')
      })
      room = next
      stage = 'connect'
      viewerIdentity = grant.identity
      sharerIdentity = grant.sharer
      await next.connect(grant.url, grant.token, { autoSubscribe: false })

      // Quem já estava compartilhando antes da TV entrar.
      ui.showWaitingShare()
      next.remoteParticipants.forEach(function (participant) {
        participant.trackPublications.forEach(function (pub) {
          subscribeWanted(pub, participant)
        })
      })
    } catch (e) {
      log('launch failed', stage, e)
      await leave()
      ui.showError('loadFailed', '')
    } finally {
      starting = false
    }
  }

  function onMessage(event) {
    var data = event && event.data
    if (data && data.type === 'launch' && typeof data.launchToken === 'string' && data.launchToken !== '') {
      launch(data.launchToken)
    }
  }

  function start() {
    var options = new cast.framework.CastReceiverOptions()
    // Não há mídia do Cast: o vídeo vem do LiveKit. Sem o player padrão, e sem o timeout de
    // inatividade (que fecharia o app, já que o Cast não vê nada tocando).
    options.skipPlayersLoad = true
    options.disableIdleTimeout = true
    options.customNamespaces = {}
    options.customNamespaces[NAMESPACE] = cast.framework.system.MessageType.JSON

    // O listener entra antes de `start`: o Sender só conecta depois, então nenhum pedido se perde.
    context.addCustomMessageListener(NAMESPACE, onMessage)

    context.addEventListener(cast.framework.system.EventType.SENDER_DISCONNECTED, function () {
      // Sem ninguém controlando, a TV não fica transmitindo sozinha.
      setTimeoutFn(function () {
        if (context.getSenders().length === 0) context.stop()
      }, SENDER_GONE_MS)
    })
    context.addEventListener(cast.framework.system.EventType.SHUTDOWN, function () {
      leave()
    })

    ui.showWaiting()
    context.start(options)
  }

  return { start: start, onMessage: onMessage, launch: launch, leave: leave }
}
