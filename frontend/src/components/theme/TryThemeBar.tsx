import { useTranslation } from 'react-i18next'
import { Sparkles } from 'lucide-react'
import { adoptTheme, useThemeTryStore } from '@/stores/themeTryStore'

/** While a gallery theme is tried: its name and author, "Use this theme" and "Go back". */
export function TryThemeBar() {
  const { t } = useTranslation()
  const trying = useThemeTryStore((s) => s.trying)
  const stop = useThemeTryStore((s) => s.stop)
  if (!trying) return null
  return (
    <div
      role="status"
      data-testid="try-theme-bar"
      // Clickable even with a dialog open (dialogs turn the rest of the page off).
      style={{ pointerEvents: 'auto' }}
      className="fixed bottom-[max(1rem,env(safe-area-inset-bottom))] left-1/2 z-[80] flex w-[min(34rem,calc(100vw-2rem))] -translate-x-1/2 flex-wrap items-center gap-3 rounded-2xl border border-border bg-bg-column p-3 shadow-2xl"
    >
      <span className="flex size-9 shrink-0 items-center justify-center rounded-xl bg-brand/15 text-text-brand">
        <Sparkles size={18} />
      </span>
      <div className="min-w-0 flex-1">
        <p className="truncate text-sm font-extrabold text-text-primary">{t('themes.trying', { name: trying.name })}</p>
        {trying.author?.name && <p className="truncate text-xs text-text-muted">{t('themes.by', { name: trying.author.name })}</p>}
      </div>
      <div className="flex gap-2">
        <button type="button" onClick={stop} className="h-9 rounded-lg px-3 text-xs font-semibold text-text-secondary hover:bg-bg-hover cursor-pointer">
          {t('themes.goBack')}
        </button>
        <button type="button" onClick={() => adoptTheme(trying)} className="h-9 rounded-lg bg-brand px-3.5 text-xs font-bold text-white hover:bg-brand-hover cursor-pointer">
          {t('themes.useThis')}
        </button>
      </div>
    </div>
  )
}
