import { config } from './config.js'
import { createMixer } from './mixer.js'
import { createScreenReceiver } from './screencast.js'
import { createUi } from './ui.js'

var ui = createUi(document, navigator.language)

if (!window.cast || !window.cast.framework) {
  // O SDK do Cast não carregou (sem internet na TV, ou fora de um Chromecast): nada a fazer aqui.
  ui.showError('loadFailed', '')
} else if (!config.apiBase || !window.LivekitClient) {
  ui.showError('loadFailed', '')
  console.error('[Dissonance Cast] apiBase não configurado (config.js) ou livekit-client ausente')
} else {
  var mixer = createMixer({
    createElement: function () {
      return document.createElement('audio')
    },
  })

  createScreenReceiver({
    cast: window.cast,
    apiBase: config.apiBase,
    fetchImpl: function (url, init) {
      return window.fetch(url, init)
    },
    livekit: window.LivekitClient,
    video: document.getElementById('screen'),
    mixer: mixer,
    ui: ui,
    log: console.log.bind(console, '[Dissonance Cast]'),
  }).start()
}
