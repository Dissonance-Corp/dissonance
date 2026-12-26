import { apiFetch } from '@/hooks/useServers'
import { uploadFailureMessage } from '@/lib/uploadLimits'

/** "clipe-ana-2026-11-13-2104.webm": who was live and when, safe on every file system. */
export function clipFileName(name: string, at = new Date()): string {
  const who =
    name
      .normalize('NFD')
      .replace(/[̀-ͯ]/g, '')
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-+|-+$/g, '')
      .slice(0, 32) || 'live'
  const pad = (n: number) => String(n).padStart(2, '0')
  const when = `${at.getFullYear()}-${pad(at.getMonth() + 1)}-${pad(at.getDate())}-${pad(at.getHours())}${pad(at.getMinutes())}`
  return `clipe-${who}-${when}.webm`
}

interface UploadedAttachment {
  id: string
  url: string
  filename: string
  size: number
  contentType: string
  width?: number | null
  height?: number | null
}

/** Uploads the clip and posts it in `channelId` as a message with `content`. */
export async function sendClip(channelId: string, clip: Blob, filename: string, content: string): Promise<void> {
  const form = new FormData()
  form.append('file', new File([clip], filename, { type: 'video/webm' }))
  const res = await fetch('/api/upload', { method: 'POST', body: form, credentials: 'include' })
  const text = await res.text()
  if (!res.ok) throw new Error(uploadFailureMessage(res.status, text, filename))
  const { attachment } = JSON.parse(text) as { attachment: UploadedAttachment }
  await apiFetch(`/api/channels/${channelId}/messages`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({
      content,
      attachments: [
        {
          id: attachment.id,
          url: attachment.url,
          filename: attachment.filename,
          size: attachment.size,
          content_type: attachment.contentType,
          width: attachment.width ?? null,
          height: attachment.height ?? null,
          // Kept for a day, then the server deletes it (the server sets the time).
          expires: '1d',
        },
      ],
    }),
  })
}
