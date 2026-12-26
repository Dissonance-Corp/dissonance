'use strict'

// Pure helpers for the unread-count badge. No Electron imports.
const MAX_UNREAD = 9999

/** The page is untrusted input: anything that is not a finite number becomes 0; the rest is a clamped integer. */
function normalizeUnreadCount(value) {
  if (typeof value !== 'number' || !Number.isFinite(value)) return 0
  return Math.min(MAX_UNREAD, Math.max(0, Math.floor(value)))
}

/** Text for the taskbar overlay / tray tooltip (screen readers read the overlay description). */
function unreadDescription(count) {
  if (count === 0) return 'Dissonance'
  return count === 1 ? 'Dissonance — 1 mensagem não lida' : `Dissonance — ${count} mensagens não lidas`
}

/** A red dot as a raw BGRA bitmap (what NativeImage.createFromBitmap expects), for the Windows taskbar overlay. */
function createDotBitmap(size = 16) {
  const buffer = Buffer.alloc(size * size * 4) // starts fully transparent
  const centre = (size - 1) / 2
  const radius = size / 2 - 1
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      if (Math.hypot(x - centre, y - centre) <= radius) {
        const i = (y * size + x) * 4
        buffer[i] = 0x45 // B
        buffer[i + 1] = 0x42 // G
        buffer[i + 2] = 0xed // R  (#ED4245)
        buffer[i + 3] = 0xff // A
      }
    }
  }
  return buffer
}

module.exports = { MAX_UNREAD, normalizeUnreadCount, unreadDescription, createDotBitmap }
