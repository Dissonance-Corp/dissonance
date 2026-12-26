import { create } from 'zustand'
import type { CustomTheme } from '@/lib/themesApi'
import { useThemeStore } from '@/stores/themeStore'

/**
 * A gallery theme being tried: on screen everywhere (`themeStore.preview`) with a bar to keep
 * it or go back (`components/theme/TryThemeBar`). Nothing is saved until "Use this theme".
 */
interface TryState {
  trying: CustomTheme | null
  start: (theme: CustomTheme) => void
  stop: () => void
}

export const useThemeTryStore = create<TryState>((set) => ({
  trying: null,
  start: (theme) => {
    set({ trying: theme })
    useThemeStore.getState().setPreview({ base: theme.base, colors: theme.colors, radius: theme.radius, font: theme.font, style: theme.style })
  },
  stop: () => {
    set({ trying: null })
    useThemeStore.getState().setPreview(null)
  },
}))

/** Uses a gallery theme: kept in this browser with the ones I use, and on screen. */
export function adoptTheme(theme: CustomTheme) {
  const store = useThemeStore.getState()
  store.putCustom({ ...theme, mine: theme.mine })
  store.setTheme(`custom:${theme.id}`)
  useThemeTryStore.getState().stop()
}
