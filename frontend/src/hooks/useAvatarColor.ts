import { useEffect, useState } from 'react'
import { FALLBACK_TILE_COLOR, getAvatarColor, type Rgb } from '@/lib/avatarColor'

/** Tile colour derived from an avatar's dominant colour. Starts neutral, then updates. */
export function useAvatarColor(url: string | null | undefined): Rgb {
  const [color, setColor] = useState<Rgb>(FALLBACK_TILE_COLOR)

  useEffect(() => {
    let cancelled = false
    setColor(FALLBACK_TILE_COLOR)
    if (!url) return
    getAvatarColor(url).then((c) => {
      if (!cancelled) setColor(c)
    })
    return () => {
      cancelled = true
    }
  }, [url])

  return color
}
