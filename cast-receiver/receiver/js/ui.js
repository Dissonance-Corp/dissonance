// A tela da TV: discreta. Só aparece por cima do vídeo quando não há tela compartilhada tocando
// (esperando, carregando, erro). Tocando, some e fica só a tela compartilhada. Não é a interface social.

import { messageFor } from './messages.js'

/**
 * @param {Document} doc
 * @param {string} language   navigator.language
 */
export function createUi(doc, language) {
  var overlay = doc.getElementById('overlay')
  var title = doc.getElementById('title')
  var message = doc.getElementById('message')
  var spinner = doc.getElementById('spinner')

  function show(opts) {
    overlay.hidden = false
    overlay.setAttribute('data-mode', opts.mode)
    title.textContent = opts.title || ''
    message.textContent = opts.key ? messageFor(language, opts.key) : ''
    spinner.hidden = !opts.spinner
  }

  return {
    showWaiting: function () {
      show({ mode: 'waiting', key: 'waiting' })
    },
    // Já na sala da call, esperando alguém compartilhar a tela.
    showWaitingShare: function () {
      show({ mode: 'waiting', key: 'waitingShare' })
    },
    showLoading: function (name) {
      show({ mode: 'loading', key: 'loading', title: name, spinner: true })
    },
    showError: function (key, name) {
      show({ mode: 'error', key: key, title: name })
    },
    showPlaying: function () {
      overlay.hidden = true
      overlay.setAttribute('data-mode', 'playing')
    },
  }
}
