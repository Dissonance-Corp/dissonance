/**
 * How big a file may be to attach to a message. The one place the web app reads these from.
 *
 * They mirror the server's (`Dissonance.UploadLimits`, environment `MAX_IMAGE_UPLOAD_BYTES` and
 * `MAX_UPLOAD_BYTES`), which is what really decides: this only spares the user from sending a
 * file that would be refused. Change both together.
 *
 * - Pictures: 10 MB. The app shrinks and re-encodes them anyway, so a bigger original is not needed.
 * - Any other file: 25 MB, also what the reverse proxy lets through (`client_max_body_size 26m`).
 */
import i18n from '@/i18n'

const MB = 1024 * 1024

export const IMAGE_MAX_BYTES = 10 * MB
export const FILE_MAX_BYTES = 25 * MB

export type UploadKind = 'image' | 'file'

export function uploadKind(file: Pick<File, 'type'>): UploadKind {
  return file.type.startsWith('image/') ? 'image' : 'file'
}

export function uploadLimitBytes(file: Pick<File, 'type'>): number {
  return uploadKind(file) === 'image' ? IMAGE_MAX_BYTES : FILE_MAX_BYTES
}

/** "10 MB", "512 KB": the size as the user reads it. */
export function formatBytes(bytes: number): string {
  if (bytes >= MB) return `${parseFloat((bytes / MB).toFixed(1))} MB`
  if (bytes >= 1024) return `${Math.round(bytes / 1024)} KB`
  return `${bytes} B`
}

export interface RejectedFile {
  file: File
  /** Ready to show: names the file and the limit. */
  message: string
}

function tooBigMessage(kind: UploadKind, name: string, maxBytes: number): string {
  return i18n.t(kind === 'image' ? 'upload.imageTooBig' : 'upload.fileTooBig', { name, max: formatBytes(maxBytes) })
}

/** Splits the chosen files into the ones that fit and the ones over their limit. */
export function checkUploadSizes(files: File[]): { accepted: File[]; rejected: RejectedFile[] } {
  const accepted: File[] = []
  const rejected: RejectedFile[] = []
  for (const file of files) {
    const max = uploadLimitBytes(file)
    if (file.size > max) rejected.push({ file, message: tooBigMessage(uploadKind(file), file.name, max) })
    else accepted.push(file)
  }
  return { accepted, rejected }
}

/**
 * The text for a failed `POST /api/upload`. A 413 says which limit was hit (the server's
 * `maxBytes` and `kind`); anything else is a plain upload failure.
 */
export function uploadFailureMessage(status: number, responseText: string, fileName: string): string {
  if (status === 413) {
    try {
      const body = JSON.parse(responseText) as { maxBytes?: unknown; kind?: unknown }
      const max = typeof body.maxBytes === 'number' ? body.maxBytes : FILE_MAX_BYTES
      return tooBigMessage(body.kind === 'image' ? 'image' : 'file', fileName, max)
    } catch {
      // Not JSON (the reverse proxy refused it before the app saw it): the general limit applies.
      return tooBigMessage('file', fileName, FILE_MAX_BYTES)
    }
  }
  // Per-user upload limit (backend Dissonance.RateLimit).
  if (status === 429) return i18n.t('apiError.rateLimited')
  return i18n.t('apiError.uploadFailed')
}
