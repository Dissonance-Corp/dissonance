import { describe, it, expect, vi, beforeEach } from 'vitest'
import {
  FILE_MAX_BYTES,
  IMAGE_MAX_BYTES,
  checkUploadSizes,
  formatBytes,
  uploadFailureMessage,
  uploadKind,
} from './uploadLimits'

const MB = 1024 * 1024

/** A File of a given size without allocating it. */
function fake(name: string, type: string, size: number): File {
  const f = new File(['x'], name, { type })
  Object.defineProperty(f, 'size', { value: size })
  return f
}

describe('uploadLimits', () => {
  it('has the documented defaults: 10 MB for pictures, 25 MB for the rest', () => {
    expect(IMAGE_MAX_BYTES).toBe(10 * MB)
    expect(FILE_MAX_BYTES).toBe(25 * MB)
  })

  it('tells pictures from other files', () => {
    expect(uploadKind(fake('a.png', 'image/png', 1))).toBe('image')
    expect(uploadKind(fake('a.gif', 'image/gif', 1))).toBe('image')
    expect(uploadKind(fake('a.pdf', 'application/pdf', 1))).toBe('file')
    expect(uploadKind(fake('a', '', 1))).toBe('file')
  })

  it('formats sizes the way the user reads them', () => {
    expect(formatBytes(10 * MB)).toBe('10 MB')
    expect(formatBytes(1.5 * MB)).toBe('1.5 MB')
    expect(formatBytes(512 * 1024)).toBe('512 KB')
    expect(formatBytes(100)).toBe('100 B')
  })

  describe('checkUploadSizes', () => {
    beforeEach(() => vi.spyOn(console, 'info').mockImplementation(() => {}))

    it('accepts a picture and a file within their limits', () => {
      const files = [fake('a.png', 'image/png', IMAGE_MAX_BYTES), fake('a.pdf', 'application/pdf', FILE_MAX_BYTES)]
      const { accepted, rejected } = checkUploadSizes(files)
      expect(accepted).toEqual(files)
      expect(rejected).toEqual([])
    })

    it('refuses a picture over 10 MB, and says the limit', () => {
      const { accepted, rejected } = checkUploadSizes([fake('foto.png', 'image/png', IMAGE_MAX_BYTES + 1)])
      expect(accepted).toEqual([])
      expect(rejected).toHaveLength(1)
      expect(rejected[0].message).toContain('foto.png')
      expect(rejected[0].message).toContain('10 MB')
    })

    it('refuses a file over 25 MB, and says the limit', () => {
      const { rejected } = checkUploadSizes([fake('video.zip', 'application/zip', FILE_MAX_BYTES + 1)])
      expect(rejected[0].message).toContain('video.zip')
      expect(rejected[0].message).toContain('25 MB')
    })

    it('a file between 10 and 25 MB is fine as a file but not as a picture', () => {
      const size = 15 * MB
      expect(checkUploadSizes([fake('a.zip', 'application/zip', size)]).accepted).toHaveLength(1)
      expect(checkUploadSizes([fake('a.jpg', 'image/jpeg', size)]).rejected).toHaveLength(1)
    })

    it('keeps the good ones when only some are over the limit', () => {
      const ok = fake('ok.pdf', 'application/pdf', MB)
      const big = fake('big.png', 'image/png', 11 * MB)
      const { accepted, rejected } = checkUploadSizes([ok, big])
      expect(accepted).toEqual([ok])
      expect(rejected.map((r) => r.file)).toEqual([big])
    })
  })

  describe('uploadFailureMessage', () => {
    it("uses the limit the server reports on a 413", () => {
      const body = JSON.stringify({ error: 'File exceeds maximum upload size', maxBytes: 5 * MB, kind: 'image' })
      const msg = uploadFailureMessage(413, body, 'foto.png')
      expect(msg).toContain('foto.png')
      expect(msg).toContain('5 MB')
    })

    it('falls back to the general limit when the 413 is not from the app (the proxy)', () => {
      const msg = uploadFailureMessage(413, '<html>413 Request Entity Too Large</html>', 'a.zip')
      expect(msg).toContain('25 MB')
    })

    it('is a plain failure for other statuses', () => {
      expect(uploadFailureMessage(500, '', 'a.zip')).not.toContain('MB')
    })
  })
})
