/**
 * Message attachments in the private folder (`/uploads/a/…`) are served only with a signed link
 * that expires (`?e=<unix seconds>&s=<signature>`, backend `Dissonance.AttachmentLinks`): 24 to
 * 48 hours. Messages bring fresh links whenever a chat is opened or the socket reconnects; this
 * covers the rest (a chat left open for days, older pages loaded by scrolling up):
 *
 *   - a link about to expire, or one the server refused (the element's `error`), is renewed
 *     through `POST /api/attachments/links`;
 *   - requests are batched, and each link is asked about once, so a file the person can no
 *     longer see doesn't loop;
 *   - the fresh link is shared by path: every place showing that file updates together.
 *
 * Anything else (public uploads, outside addresses) passes through untouched.
 */
import { useCallback, useEffect } from 'react'
import { create } from 'zustand'

const PRIVATE_PATH = /^\/uploads\/a\/[A-Za-z0-9][A-Za-z0-9._-]*$/
/** Renew a link this long before it expires (ms). */
const RENEW_BEFORE_MS = 10 * 60 * 1000
const BATCH_MS = 50
const MAX_PER_REQUEST = 100

/** The path of `url` (relative or absolute), without its query string or fragment. */
export function pathOf(url: string): string {
  const bare = url.split(/[?#]/, 1)[0]
  const m = /^https?:\/\/[^/]+(\/.*)$/.exec(bare)
  return m ? m[1] : bare
}

export function isPrivateUpload(url: string | null | undefined): url is string {
  return typeof url === 'string' && PRIVATE_PATH.test(pathOf(url))
}

/** When a signed link expires (ms since the epoch), or null when it carries no expiry. */
export function expiresAt(url: string): number | null {
  const query = url.split('?')[1]
  if (!query) return null
  const e = Number(new URLSearchParams(query.split('#')[0]).get('e'))
  return Number.isFinite(e) && e > 0 ? e * 1000 : null
}

/** The link that lasts longer, so a stale one never replaces a fresh one. */
function newer(a: string, b: string | undefined): string {
  if (!b) return a
  return (expiresAt(b) ?? 0) > (expiresAt(a) ?? 0) ? b : a
}

interface LinksState {
  /** Path → freshest signed link known. */
  links: Record<string, string>
}

export const useAttachmentLinksStore = create<LinksState>(() => ({ links: {} }))

const asked = new Set<string>()
let queue = new Set<string>()
let timer: ReturnType<typeof setTimeout> | null = null

/** Asks the server for a fresh link for `url` (batched, once per link). */
export function requestFreshLink(url: string): void {
  if (!isPrivateUpload(url) || asked.has(url)) return
  asked.add(url)
  queue.add(url)
  if (!timer) timer = setTimeout(() => void flush(), BATCH_MS)
}

async function flush(): Promise<void> {
  const urls = [...queue]
  queue = new Set()
  timer = null

  for (let i = 0; i < urls.length; i += MAX_PER_REQUEST) {
    const chunk = urls.slice(i, i + MAX_PER_REQUEST)
    try {
      const res = await fetch('/api/attachments/links', {
        method: 'POST',
        credentials: 'include',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ urls: chunk }),
      })
      if (!res.ok) continue
      const { links } = (await res.json()) as { links?: Record<string, string> }
      if (!links) continue
      useAttachmentLinksStore.setState((s) => {
        const next = { ...s.links }
        for (const fresh of Object.values(links)) {
          const path = pathOf(fresh)
          next[path] = newer(fresh, next[path])
        }
        return { links: next }
      })
    } catch {
      // Offline or the server is restarting: the element keeps its current link.
    }
  }
}

/**
 * The link to show for an attachment `url`, and the handler for the element's `error` event.
 * For anything but a private attachment it is `url` itself and the handler does nothing.
 */
export function useAttachmentUrl(url: string): { src: string; onError: () => void } {
  const isPrivate = isPrivateUpload(url)
  const known = useAttachmentLinksStore((s) => (isPrivate ? s.links[pathOf(url)] : undefined))
  const src = isPrivate ? newer(url, known) : url

  useEffect(() => {
    if (!isPrivate) return
    const expires = expiresAt(src)
    if (expires === null) return
    const renewIn = expires - RENEW_BEFORE_MS - Date.now()
    if (renewIn <= 0) {
      requestFreshLink(src)
      return
    }
    // Timers over ~24.8 days overflow; links never live that long, but stay safe.
    const id = setTimeout(() => requestFreshLink(src), Math.min(renewIn, 2 ** 31 - 1))
    return () => clearTimeout(id)
  }, [isPrivate, src])

  const onError = useCallback(() => {
    if (isPrivate) requestFreshLink(src)
  }, [isPrivate, src])

  return { src, onError }
}

/** Tests only: forgets what was asked and the links known. */
export function resetAttachmentLinksForTests(): void {
  asked.clear()
  queue = new Set()
  if (timer) clearTimeout(timer)
  timer = null
  useAttachmentLinksStore.setState({ links: {} })
}
