'use strict'

const { Menu, Tray, nativeImage } = require('electron')
const path = require('node:path')

const ICON = path.join(__dirname, 'build', 'icon.png')

/** The tray entry for the update state, or null when updates are not available at all. */
function updateItem(updater) {
  if (!updater || !updater.enabled) return null
  const { status, version, percent } = updater.getState()
  if (status === 'ready') {
    return { label: `Reiniciar para atualizar${version ? ` (${version})` : ''}`, click: () => updater.install() }
  }
  if (status === 'downloading') return { label: `Baixando atualização… ${percent}%`, enabled: false }
  if (status === 'checking') return { label: 'Verificando atualizações…', enabled: false }
  return { label: 'Verificar atualizações', click: () => updater.check() }
}

/**
 * System tray icon. The menu holds the user-facing preferences, so there is no
 * separate settings screen. `actions` are supplied by main.js:
 *   open(), quit(), setStartWithSystem(bool)
 * `updater` (optional) adds the update entry and keeps it in sync with its state.
 * No reload or DevTools entries: those stay behind DISSONANCE_DEBUG.
 */
function createTray({ settings, actions, updater, version }) {
  const size = process.platform === 'darwin' ? 18 : 32
  const tray = new Tray(nativeImage.createFromPath(ICON).resize({ width: size, height: size }))
  tray.setToolTip('Dissonance')

  function toggle(key, after) {
    return (item) => {
      settings.set(key, item.checked)
      if (after) after(item.checked)
    }
  }

  function buildMenu() {
    const items = [
      { label: 'Abrir Dissonance', click: actions.open },
      { type: 'separator' },
      {
        label: 'Silenciar notificações',
        type: 'checkbox',
        checked: settings.get('muteNotifications'),
        click: toggle('muteNotifications'),
      },
      {
        label: 'Fechar para a bandeja',
        type: 'checkbox',
        checked: settings.get('closeToTray'),
        click: toggle('closeToTray'),
      },
    ]
    // Launching at login is only supported on Windows and macOS.
    if (process.platform === 'win32' || process.platform === 'darwin') {
      items.push({
        label: 'Iniciar com o sistema',
        type: 'checkbox',
        checked: settings.get('startWithSystem'),
        click: toggle('startWithSystem', actions.setStartWithSystem),
      })
    }
    // The WoW addon installs itself; this switch lets the user turn it off (Windows, where the game is found).
    if (process.platform === 'win32' && actions.setWowAddon) {
      items.push({
        label: 'Addon do WoW: Forever (mostrar meu personagem)',
        type: 'checkbox',
        checked: settings.get('wowAddonEnabled'),
        click: toggle('wowAddonEnabled', actions.setWowAddon),
      })
    }
    const update = updateItem(updater)
    if (update) items.push({ type: 'separator' }, update)
    items.push({ type: 'separator' })
    if (version) items.push({ label: `Dissonance ${version}`, enabled: false })
    items.push({ label: 'Sair do Dissonance', click: actions.quit })
    return Menu.buildFromTemplate(items)
  }

  tray.setContextMenu(buildMenu())
  if (updater) updater.onChange(() => tray.setContextMenu(buildMenu()))
  tray.on('click', actions.open) // Windows/Linux; macOS opens the menu instead
  return tray
}

module.exports = { createTray }
