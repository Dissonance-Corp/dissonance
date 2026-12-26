/**
 * Stickers (`Dissonance.Stickers` on the backend): per-server images sent
 * on their own as `<sticker:id>` and shown big. The image and its name are
 * public by id, so a sticker shows anywhere, also outside its server.
 */

export interface Sticker {
  id: string
  name: string
  description: string | null
  emoji: string | null
  url: string
  animated: boolean
  serverId: string
  serverName?: string
  token: string
}

const TOKEN = /^\s*<sticker:([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})>\s*$/i

/** The sticker id when the whole message is one sticker, else null. */
export function stickerOf(content: string | null | undefined): string | null {
  return (content && TOKEN.exec(content)?.[1]) || null
}

export const stickerUrl = (id: string) => `/api/stickers/${id}`

export const stickerToken = (id: string) => `<sticker:${id}>`

/** Shown size of a sticker in a message (Discord's 160 px). */
export const STICKER_SIZE = 160

/** A sticker name from a file name: spaces for separators, 2–30 characters. */
export function stickerNameFromFile(file: string): string {
  const base = file.replace(/\.[^.]+$/, '').replace(/[_-]+/g, ' ').replace(/\s+/g, ' ').trim()
  const name = base.slice(0, 30)
  return name.length >= 2 ? name : 'Figurinha'
}
