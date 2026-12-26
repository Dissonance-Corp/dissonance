// Polyfills mínimos para o Chromium antigo de algumas TVs (o Receiver do Chromecast da Samsung não
// tem Object.hasOwn, por exemplo). Carregado ANTES do livekit-client. Só preenche o que falta.
;(function () {
  if (!Object.hasOwn) {
    Object.hasOwn = function (obj, key) {
      return Object.prototype.hasOwnProperty.call(Object(obj), key)
    }
  }

  if (!Array.prototype.at) {
    Object.defineProperty(Array.prototype, 'at', {
      configurable: true,
      writable: true,
      value: function (index) {
        var n = Math.trunc(index) || 0
        if (n < 0) n += this.length
        return n < 0 || n >= this.length ? undefined : this[n]
      },
    })
  }

  if (typeof queueMicrotask !== 'function') {
    window.queueMicrotask = function (fn) {
      Promise.resolve().then(fn)
    }
  }

  if (window.crypto && !window.crypto.randomUUID && window.crypto.getRandomValues) {
    window.crypto.randomUUID = function () {
      var b = window.crypto.getRandomValues(new Uint8Array(16))
      b[6] = (b[6] & 0x0f) | 0x40
      b[8] = (b[8] & 0x3f) | 0x80
      var h = Array.prototype.map
        .call(b, function (x) {
          return ('0' + x.toString(16)).slice(-2)
        })
        .join('')
      return h.slice(0, 8) + '-' + h.slice(8, 12) + '-' + h.slice(12, 16) + '-' + h.slice(16, 20) + '-' + h.slice(20)
    }
  }
})()
