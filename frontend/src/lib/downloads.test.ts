import { describe, expect, it, vi } from 'vitest'
import { detectPlatform, latestFile, megabytes } from './downloads'

describe('detectPlatform', () => {
  it('tells the systems apart', () => {
    expect(detectPlatform('Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/130.0')).toBe('windows')
    expect(detectPlatform('Mozilla/5.0 (X11; Linux x86_64) Firefox/131.0')).toBe('linux')
    expect(detectPlatform('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) Safari/605.1.15')).toBe('mac')
    expect(detectPlatform('Mozilla/5.0 (Linux; Android 14; SM-S911B) Chrome/130.0 Mobile')).toBe('android')
    expect(detectPlatform('Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)')).toBe('ios')
    expect(detectPlatform('curl/8.0')).toBe('other')
  })
})

describe('latestFile', () => {
  it('reads the newest stable file of the platform', async () => {
    const fetchImpl = vi.fn(async () =>
      new Response(JSON.stringify({ version: '0.9.4', url: '/uploads/desktop/native/0.9.4/setup.exe', size: 28_306_374, filename: 'setup.exe' }))
    )
    expect(await latestFile('windows', fetchImpl as unknown as typeof fetch)).toEqual({
      version: '0.9.4',
      url: '/uploads/desktop/native/0.9.4/setup.exe',
      size: 28_306_374,
      filename: 'setup.exe',
    })
    expect(fetchImpl).toHaveBeenCalledWith('/api/desktop/releases/native/latest?platform=windows-x86_64&kind=installer&channel=stable')
  })

  it('leaves out Mac builds from before releases were signed', async () => {
    const build = { version: '0.5.0', url: '/dl/app.dmg', size: 17_310_869, filename: 'app.dmg' }
    const answer = (signature: string | null) => vi.fn(async () => new Response(JSON.stringify({ ...build, signature }))) as unknown as typeof fetch
    expect(await latestFile('macArm', answer(null))).toBeNull()
    expect(await latestFile('macArm', answer('c2ln'))).toEqual(build)
  })

  it('is null when nothing was published or the server is away', async () => {
    const missing = vi.fn(async () => new Response('{"error":"no release"}', { status: 404 }))
    expect(await latestFile('linuxDeb', missing as unknown as typeof fetch)).toBeNull()
    const down = vi.fn(async () => {
      throw new Error('offline')
    })
    expect(await latestFile('linuxTar', down as unknown as typeof fetch)).toBeNull()
  })
})

describe('megabytes', () => {
  it('rounds to whole megabytes', () => {
    expect(megabytes(28_306_374, 'pt-BR')).toBe('28 MB')
    expect(megabytes(200_000, 'pt-BR')).toBe('1 MB')
  })
})
