/** Threads. */

/** The name a new thread gets by default: the message's first line, cut at 40 (as the server). */
export function defaultThreadName(content: string | null | undefined, fallback: string): string {
  const first = (content ?? '').split('\n')[0].trim().slice(0, 40)
  return first || fallback
}
