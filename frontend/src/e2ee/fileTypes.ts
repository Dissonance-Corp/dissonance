/**
 * The type a file of an encrypted message is shown with.
 *
 * That type comes from inside the ciphertext: whoever sent the message chose it, and the
 * server never saw it. The rules the server applies to every other upload (no SVG, no HTML,
 * nothing served as a page of this site: `Dissonance.Storage`, `UploadHeaders`) cannot reach
 * it, so they are applied here.
 *
 * A decrypted file becomes a `blob:` address of the app's own origin. Opened as a page (the
 * picture's "open in new tab"), a blob of a type that can carry scripts (SVG, HTML, XML) runs
 * them as the app, with the person's session and their keys. So only types a browser merely
 * paints or plays keep their name. Anything else is `application/octet-stream`, which a
 * browser never renders: it is offered as a download.
 */

/** Any file the app does not show by itself. */
export const OPAQUE_TYPE = 'application/octet-stream'

// Raster pictures and plain audio/video containers. Not SVG: it is a document.
const SHOWN = new Set([
  'image/jpeg',
  'image/png',
  'image/apng',
  'image/gif',
  'image/webp',
  'image/avif',
  'video/mp4',
  'video/webm',
  'video/ogg',
  'video/quicktime',
  'audio/mpeg',
  'audio/mp4',
  'audio/aac',
  'audio/ogg',
  'audio/webm',
  'audio/wav',
  'audio/wave',
  'audio/x-wav',
  'audio/flac',
  'audio/x-flac',
])

/**
 * `type` as the app will use it: one of the types it shows (without parameters such as
 * `;codecs=…`, in lower case), or `OPAQUE_TYPE` for everything else.
 */
export function shownType(type: string | null | undefined): string {
  const bare = (type ?? '').split(';')[0].trim().toLowerCase()
  return SHOWN.has(bare) ? bare : OPAQUE_TYPE
}

/** Whether a file of this type is opened in the message (a picture, audio or video). */
export function playsInline(type: string | null | undefined): boolean {
  return shownType(type) !== OPAQUE_TYPE
}
