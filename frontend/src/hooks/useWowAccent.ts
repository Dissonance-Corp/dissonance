import { useEffect, useState } from 'react'
import wowBadgeUrl from '@/images/wow_badge.png'
import { accentFromImage } from '@/lib/iconAccent'

// Until the icon's colour is read (and if it has none): the blue of the icon itself.
const FALLBACK_ACCENT = '#4FB3D9'
let accentCache: string | null = null

/** The colour of the WoW badge, read once and kept. Tints the character cards. */
export function useWowAccent(): string {
  const [accent, setAccent] = useState(accentCache ?? FALLBACK_ACCENT)
  useEffect(() => {
    if (accentCache) return
    let cancelled = false
    void accentFromImage(wowBadgeUrl).then((color) => {
      if (color) accentCache = color
      if (!cancelled && color) setAccent(color)
    })
    return () => {
      cancelled = true
    }
  }, [])
  return accent
}
