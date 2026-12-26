import { useEffect, useState } from 'react'
import { createPortal } from 'react-dom'
import { getDesktopBridge, type DesktopWindowAction } from '@/lib/gameActivity'
import { useDesktopWindow } from '@/hooks/useDesktopWindow'
import { useTranslation } from 'react-i18next'

/** Height of the bar; the page below it is pushed down by the same amount (index.css). */
export const TITLE_BAR_HEIGHT = 32

const BUTTONS: { action: DesktopWindowAction; label: string; color: string; glyph: string }[] = [
  // Labels are translation keys.
  { action: 'close', label: 'common.close', color: '#ff5f57', glyph: 'M3.2 3.2l5.6 5.6M8.8 3.2L3.2 8.8' },
  { action: 'minimize', label: 'window.minimize', color: '#febc2e', glyph: 'M2.8 6h6.4' },
  { action: 'toggle-maximize', label: 'window.maximize', color: '#28c840', glyph: 'M3 3h6v6H3z' },
]

/**
 * The desktop app's own title bar (Windows): the Dissonance colour with macOS-style red,
 * yellow and green buttons. It renders nothing in a browser or where the native bar is kept.
 *
 * It lives outside <body>, and index.css moves <body> below it with a transform, so every
 * `fixed inset-0` modal fills only the area under the bar instead of covering it. React
 * redirects a portal aimed at <html> into <body> (where the transform would push the bar down
 * too), so the bar gets its own element, appended to <html> by hand.
 */
export function DesktopTitleBar() {
  const { t } = useTranslation()
  const state = useDesktopWindow()
  const visible = Boolean(state && !state.fullscreen)
  const [host, setHost] = useState<HTMLElement | null>(null)

  useEffect(() => {
    if (!visible) return
    const element = document.createElement('div')
    document.documentElement.appendChild(element)
    document.documentElement.classList.add('has-titlebar')
    setHost(element)
    return () => {
      document.documentElement.classList.remove('has-titlebar')
      element.remove()
      setHost(null)
    }
  }, [visible])

  if (!state || !visible || !host) return null
  const bridge = getDesktopBridge()
  const act = (action: DesktopWindowAction) => bridge?.windowAction?.(action)

  return createPortal(
    <div
      className="titlebar titlebar-drag"
      data-focused={state.focused}
      style={{ height: TITLE_BAR_HEIGHT }}
    >
      <div className="titlebar-buttons titlebar-nodrag">
        {BUTTONS.map(({ action, label, color, glyph }) => (
          <button
            key={action}
            type="button"
            className="titlebar-button"
            style={{ ['--dot' as string]: color }}
            aria-label={t(action === 'toggle-maximize' && state.maximized ? 'window.restore' : label)}
            title={t(action === 'toggle-maximize' && state.maximized ? 'window.restore' : label)}
            onClick={() => act(action)}
          >
            <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
              <path d={glyph} />
            </svg>
          </button>
        ))}
      </div>
      <span className="titlebar-title">Dissonance</span>
    </div>,
    host
  )
}
