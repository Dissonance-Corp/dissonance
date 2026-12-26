// Textos que a TV mostra. O Receiver não é o app web: tem seu próprio mini catálogo, nos mesmos
// 9 idiomas do Dissonance. O idioma vem do navegador da TV; sem correspondência, inglês.

export var MESSAGES = {
  'pt-BR': {
    waiting: 'Aguardando a transmissão',
    waitingShare: 'Aguardando alguém compartilhar a tela',
    loading: 'Carregando…',
    loadFailed: 'Não foi possível reproduzir este conteúdo',
    revoked: 'A transmissão foi encerrada',
  },
  en: {
    waiting: 'Waiting for the cast',
    waitingShare: 'Waiting for someone to share their screen',
    loading: 'Loading…',
    loadFailed: 'This title could not be played',
    revoked: 'The cast was ended',
  },
  es: {
    waiting: 'Esperando la transmisión',
    waitingShare: 'Esperando a que alguien comparta la pantalla',
    loading: 'Cargando…',
    loadFailed: 'No se pudo reproducir este contenido',
    revoked: 'La transmisión terminó',
  },
  de: {
    waiting: 'Warte auf die Übertragung',
    waitingShare: 'Warte darauf, dass jemand den Bildschirm teilt',
    loading: 'Wird geladen …',
    loadFailed: 'Dieser Titel konnte nicht abgespielt werden',
    revoked: 'Die Übertragung wurde beendet',
  },
  'zh-CN': {
    waiting: '正在等待投屏',
    waitingShare: '正在等待有人共享屏幕',
    loading: '正在加载…',
    loadFailed: '无法播放此内容',
    revoked: '投屏已结束',
  },
  ru: {
    waiting: 'Ожидание трансляции',
    waitingShare: 'Ожидание демонстрации экрана',
    loading: 'Загрузка…',
    loadFailed: 'Не удалось воспроизвести этот материал',
    revoked: 'Трансляция завершена',
  },
  ja: {
    waiting: 'キャストを待っています',
    waitingShare: '画面共有を待っています',
    loading: '読み込み中…',
    loadFailed: 'このコンテンツを再生できませんでした',
    revoked: 'キャストが終了しました',
  },
  ko: {
    waiting: '전송을 기다리는 중',
    waitingShare: '화면 공유를 기다리는 중',
    loading: '불러오는 중…',
    loadFailed: '이 콘텐츠를 재생할 수 없습니다',
    revoked: '전송이 종료되었습니다',
  },
  hi: {
    waiting: 'कास्ट की प्रतीक्षा है',
    waitingShare: 'किसी के स्क्रीन साझा करने की प्रतीक्षा है',
    loading: 'लोड हो रहा है…',
    loadFailed: 'यह सामग्री चलाई नहीं जा सकी',
    revoked: 'कास्ट समाप्त हो गया है',
  },
}

/** 'pt' → 'pt-BR', 'zh-Hans' → 'zh-CN'; o que não se conhece cai em inglês. */
export function pickLanguage(tag) {
  var t = String(tag || '').toLowerCase()
  var codes = Object.keys(MESSAGES)
  for (var i = 0; i < codes.length; i++) {
    if (codes[i].toLowerCase() === t) return codes[i]
  }
  var base = t.split('-')[0]
  for (var j = 0; j < codes.length; j++) {
    if (codes[j].toLowerCase().split('-')[0] === base) return codes[j]
  }
  return 'en'
}

export function messageFor(tag, key) {
  var lang = MESSAGES[pickLanguage(tag)]
  return lang[key] || MESSAGES.en[key] || ''
}
