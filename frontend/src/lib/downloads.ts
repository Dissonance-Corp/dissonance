/**
 * The download buttons of the home page: which system the visitor is on, and the newest native
 * app for it from this server (`GET /api/desktop/releases/native/latest`, the same list the apps'
 * updaters read; docs/self-hosted-runner.md publishes to it).
 */

export type Platform = 'windows' | 'linux' | 'mac' | 'android' | 'ios' | 'other'

export function detectPlatform(userAgent: string = navigator.userAgent): Platform {
  if (/Android/i.test(userAgent)) return 'android'
  if (/iPhone|iPad|iPod/i.test(userAgent)) return 'ios'
  if (/Windows/i.test(userAgent)) return 'windows'
  if (/Macintosh|Mac OS X/i.test(userAgent)) return 'mac'
  if (/Linux|X11|CrOS/i.test(userAgent)) return 'linux'
  return 'other'
}

export interface DownloadFile {
  version: string
  url: string
  size: number
  filename: string
}

/** The files offered, by key: the server's `platform` and `kind`. */
export const FILES = {
  windows: { platform: 'windows-x86_64', kind: 'installer' },
  macArm: { platform: 'macos-aarch64', kind: 'installer' },
  macIntel: { platform: 'macos-x86_64', kind: 'installer' },
  linuxDeb: { platform: 'linux-x86_64', kind: 'package' },
  linuxTar: { platform: 'linux-x86_64', kind: 'archive' },
} as const

export type FileKey = keyof typeof FILES

/** The newest stable file, or null (nothing published, or the server did not answer). */
export async function latestFile(key: FileKey, fetchImpl: typeof fetch = fetch): Promise<DownloadFile | null> {
  const { platform, kind } = FILES[key]
  try {
    const res = await fetchImpl(`/api/desktop/releases/native/latest?platform=${platform}&kind=${kind}&channel=stable`)
    if (!res.ok) return null
    const body = (await res.json()) as Partial<DownloadFile> & { signature?: string | null }
    if (typeof body.url !== 'string' || typeof body.version !== 'string') return null
    // Mac builds from before releases were signed (0.5.0 and older) may still be on the server: too old to offer.
    if (platform.startsWith('macos') && !body.signature) return null
    return { version: body.version, url: body.url, size: Number(body.size) || 0, filename: String(body.filename ?? '') }
  } catch {
    return null
  }
}

/** "28 MB" style, whole megabytes. */
export function megabytes(bytes: number, locale: string): string {
  return `${new Intl.NumberFormat(locale).format(Math.max(1, Math.round(bytes / 1_000_000)))} MB`
}
