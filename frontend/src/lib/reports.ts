/** Reporting someone else's direct message to the Dissonance team (`POST /api/dm/:id/report`). */

export type ReportResult = { ok: true } | { ok: false; status: number }

/** The text this app read of an encrypted message of the copy (docs/e2ee.md section 9). */
export type ReportText = { id: string; content: string }

export async function reportDmMessage(
  conversationId: string,
  messageId: string,
  reason: string,
  texts: ReportText[] = []
): Promise<ReportResult> {
  try {
    const res = await fetch(`/api/dm/${conversationId}/report`, {
      method: 'POST',
      credentials: 'include',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ messageId, reason: reason.trim(), ...(texts.length ? { texts } : {}) }),
    })
    return res.ok ? { ok: true } : { ok: false, status: res.status }
  } catch {
    return { ok: false, status: 0 }
  }
}

/**
 * What the server copies is the reported message and up to 49 before it; of those, the
 * encrypted ones it has no text for are sent as this app read them.
 */
export function encryptedTexts(messages: { id: string; content?: string | null; encrypted?: boolean }[], messageId: string): ReportText[] {
  const at = messages.findIndex((m) => m.id === messageId)
  if (at < 0) return []
  return messages
    .slice(Math.max(0, at - 49), at + 1)
    .filter((m) => m.encrypted && m.content)
    .map((m) => ({ id: m.id, content: m.content as string }))
}

/** The longest reason the server keeps. */
export const REPORT_REASON_MAX = 1000
