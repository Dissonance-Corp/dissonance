'use strict'

// Pure helpers for the screen-share picker. No Electron imports: sources are
// duck-typed (id, name, thumbnail.toDataURL, appIcon.resize), so tests use fakes.
const MAX_NAME = 120

function isScreen(source) {
  return typeof source.id === 'string' && source.id.startsWith('screen:')
}

function imageToDataUrl(image, size) {
  try {
    if (!image || image.isEmpty()) return ''
    return (size ? image.resize(size) : image).toDataURL()
  } catch {
    return ''
  }
}

/** What the picker page gets to see: screens first ("Tela 1", "Tela 2"…), then windows, each with a thumbnail. */
function describeSources(sources) {
  const usable = sources.filter((s) => typeof s.id === 'string')
  const screens = usable.filter(isScreen)
  const windows = usable.filter((s) => !isScreen(s))
  return [
    ...screens.map((s, i) => ({
      id: s.id,
      kind: 'screen',
      name: `Tela ${i + 1}`,
      thumbnail: imageToDataUrl(s.thumbnail),
      icon: '',
    })),
    ...windows.map((s) => ({
      id: s.id,
      kind: 'window',
      name: String(s.name || 'Janela sem título').slice(0, MAX_NAME),
      thumbnail: imageToDataUrl(s.thumbnail),
      icon: imageToDataUrl(s.appIcon, { width: 16, height: 16 }),
    })),
  ]
}

/**
 * Turns the page's choice into the `streams` Electron wants, or null when the
 * choice is not one of the sources we offered. Audio only exists on Windows, only
 * if the page asked for audio and the user ticked the box, and only for a whole
 * screen: Electron has no per-window capture, its `loopback` is the sound of the
 * entire system, so a window or game would also leak every other program's audio.
 */
function resolveChoice(choice, sources, { platform = process.platform, audioRequested = false } = {}) {
  if (!choice || typeof choice.id !== 'string') return null
  const video = sources.find((s) => s.id === choice.id)
  if (!video) return null
  const withAudio = platform === 'win32' && audioRequested && choice.audio === true && isScreen(video)
  return withAudio ? { video, audio: 'loopback' } : { video }
}

/** Wayland shows the system portal's own picker when sources are listed, so ours would be a second one. */
function usesSystemPortal(platform = process.platform, env = process.env) {
  return platform === 'linux' && env.XDG_SESSION_TYPE === 'wayland'
}

module.exports = { MAX_NAME, describeSources, resolveChoice, usesSystemPortal }
