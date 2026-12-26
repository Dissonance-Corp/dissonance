/**
 * A picture sent as a spoiler: its file name starts with `SPOILER_`. The name travels with
 * every message (channels, conversations, end-to-end encrypted ones and other instances), so
 * nothing else has to be stored. The native app reads the same rule (`spoiler_file.rs`).
 */
export const SPOILER_PREFIX = 'SPOILER_'

/** The server takes names of at most this many characters. */
const MAX_NAME = 255

export function isSpoilerName(name: string | null | undefined): boolean {
  return !!name && name.length > SPOILER_PREFIX.length && name.startsWith(SPOILER_PREFIX)
}

/** The name people see: without the mark. */
export function plainName(name: string): string {
  return isSpoilerName(name) ? name.slice(SPOILER_PREFIX.length) : name
}

/** `name` marked as a spoiler, or not. A long name loses its end, never its extension. */
export function spoilerName(name: string, spoiler: boolean): string {
  const plain = plainName(name)
  if (!spoiler) return plain
  const room = MAX_NAME - SPOILER_PREFIX.length
  if (plain.length <= room) return SPOILER_PREFIX + plain
  const dot = plain.lastIndexOf('.')
  const extension = dot > 0 ? plain.slice(dot).slice(0, 16) : ''
  return SPOILER_PREFIX + plain.slice(0, room - extension.length) + extension
}

/** The same file under the name that says whether it is a spoiler. */
export function markSpoiler(file: File, spoiler: boolean): File {
  const name = spoilerName(file.name, spoiler)
  return name === file.name ? file : new File([file], name, { type: file.type, lastModified: file.lastModified })
}

/** A picture that stays hidden until it is clicked. */
export function isSpoilerImage(attachment: { filename?: string | null; contentType?: string | null }): boolean {
  return !!attachment.contentType?.startsWith('image/') && isSpoilerName(attachment.filename)
}
