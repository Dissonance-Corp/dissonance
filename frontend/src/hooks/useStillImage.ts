import { useEffect, useState } from 'react'

/** Photos are shown small: their still picture needs no more than this (longest side). */
const MAX_SIDE = 256

/** Whether an address is a GIF's (also a signed one: `….gif?e=…`). */
export function isGif(src: string): boolean {
  return /\.gif($|[?#])/i.test(src)
}

/** The still picture of each GIF asked for, ready or being made. */
const stills = new Map<string, string | Promise<string>>()

/** The GIF's first frame, as a picture of its own. The GIF itself when that can't be done. */
async function makeStill(src: string): Promise<string> {
  try {
    const res = await fetch(src, { credentials: 'include' })
    if (!res.ok) return src
    const frame = await createImageBitmap(await res.blob())
    const scale = Math.min(1, MAX_SIDE / Math.max(frame.width, frame.height))
    const canvas = document.createElement('canvas')
    canvas.width = Math.max(1, Math.round(frame.width * scale))
    canvas.height = Math.max(1, Math.round(frame.height * scale))
    canvas.getContext('2d')?.drawImage(frame, 0, 0, canvas.width, canvas.height)
    frame.close()
    const blob = await new Promise<Blob | null>((done) => canvas.toBlob(done, 'image/webp', 0.9))
    return blob ? URL.createObjectURL(blob) : src
  } catch {
    // Another site's picture, or a browser without it: it plays.
    return src
  }
}

/** `src`, or its first frame when it is a GIF (nothing until that is made). */
export function useStillImage(src: string | null | undefined): string | undefined {
  const known = (s: string | null | undefined) => {
    if (!s) return undefined
    if (!isGif(s) || typeof createImageBitmap === 'undefined') return s
    const still = stills.get(s)
    return typeof still === 'string' ? still : undefined
  }
  const [made, setMade] = useState<{ src: string; still: string } | null>(null)
  const still = known(src) ?? (made && made.src === src ? made.still : undefined)

  useEffect(() => {
    if (!src || still) return
    let live = true
    const making = stills.get(src) ?? makeStill(src)
    if (!stills.has(src)) stills.set(src, making)
    void Promise.resolve(making).then((done) => {
      stills.set(src, done)
      if (live) setMade({ src, still: done })
    })
    return () => {
      live = false
    }
  }, [src, still])

  return still
}
