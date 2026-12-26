// O áudio da TV: cada faixa da call (o som da tela compartilhada e a voz de cada pessoa) toca num <audio>
// próprio, no volume normal. O volume geral é o da própria TV (o Sender controla pelo Cast).

/**
 * @param {object} deps
 * @param {() => HTMLAudioElement} deps.createElement   Um <audio> novo (não entra na página).
 */
export function createMixer(deps) {
  var inputs = {}

  function remove(key) {
    var input = inputs[key]
    if (!input) return
    delete inputs[key]
    input.track.detach(input.element)
  }

  /** Põe uma faixa de áudio para tocar. Chamar de novo com a mesma chave a substitui. */
  function add(key, track) {
    remove(key)
    var element = deps.createElement()
    track.attach(element)
    inputs[key] = { track: track, element: element }
  }

  function clear() {
    Object.keys(inputs).forEach(remove)
  }

  return { add: add, remove: remove, clear: clear }
}
