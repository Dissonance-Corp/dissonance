import { useEffect, useState } from 'react'
import { Download, X } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { getDesktopBridge } from '@/lib/gameActivity'
import { detectPlatform, latestFile } from '@/lib/downloads'

/** How long a dismissal lasts. The old app gets no more updates, so the notice comes back. */
export const SNOOZE_MS = 7 * 24 * 60 * 60 * 1000

const DISMISSED_KEY = 'dissonance-old-app-notice-dismissed'

/** The front page's list of downloads: every system, and the choice a Mac or a Linux needs. */
export const DOWNLOADS_PAGE = '/#baixar'

function snoozed(): boolean {
  try {
    return Date.now() - Number(localStorage.getItem(DISMISSED_KEY)) < SNOOZE_MS
  } catch {
    return false
  }
}

/**
 * Shown only inside the old Electron desktop app (`desktop/`, retired): that app is a shell
 * around this page, so this is the one place its users can still be told to move to the
 * native app. A regular browser, and the native app (which doesn't load this page), never see it.
 */
export function OldDesktopAppNotice() {
  const { t } = useTranslation()
  const [showing, setShowing] = useState(() => getDesktopBridge() !== null && !snoozed())
  const [installer, setInstaller] = useState<string | null>(null)

  // Windows has a single installer; a Mac (Apple Silicon or Intel) and a Linux (.deb or
  // .tar.gz) have a choice to make, which the downloads page offers.
  useEffect(() => {
    if (!showing || detectPlatform() !== 'windows') return
    let alive = true
    void latestFile('windows').then((file) => alive && setInstaller(file?.url ?? null))
    return () => {
      alive = false
    }
  }, [showing])

  if (!showing) return null

  function dismiss() {
    try {
      localStorage.setItem(DISMISSED_KEY, String(Date.now()))
    } catch {
      // No storage: dismissed until the next load.
    }
    setShowing(false)
  }

  return (
    <div role="status" className="bg-brand text-white px-4 py-1.5 flex items-center justify-between gap-3 text-xs font-semibold z-40 shrink-0 shadow-md">
      <span>{t('oldApp.retired')}</span>
      <div className="flex items-center gap-1 shrink-0">
        {/* A new window: the old app hands it to the system browser, and stays on the app itself. */}
        <a
          href={installer ?? DOWNLOADS_PAGE}
          target="_blank"
          rel="noopener noreferrer"
          className="flex items-center gap-1.5 px-2.5 py-1 bg-black/20 hover:bg-black/30 rounded text-[11px] font-bold transition-colors cursor-pointer"
        >
          <Download size={12} aria-hidden />
          {installer ? t('site.hero.download', { system: 'Windows' }) : t('site.nav.download')}
        </a>
        <button
          type="button"
          onClick={dismiss}
          className="p-1 rounded hover:bg-black/20 cursor-pointer"
          title={t('common.dismiss')}
          aria-label={t('common.dismiss')}
        >
          <X size={14} />
        </button>
      </div>
    </div>
  )
}
