import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { PlainPersonImage } from './PersonImage'
import { isGif } from '@/hooks/useStillImage'

let n = 0
const gif = () => `/uploads/${n++}.gif?e=1&s=abc`

beforeEach(() => {
  vi.stubGlobal('fetch', vi.fn(async () => ({ ok: true, blob: async () => new Blob(['gif']) })))
  vi.stubGlobal('createImageBitmap', vi.fn(async () => ({ width: 640, height: 320, close: () => {} })))
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({ drawImage: vi.fn() } as never)
  vi.spyOn(HTMLCanvasElement.prototype, 'toBlob').mockImplementation(function (done) {
    done(new Blob(['still']))
  })
  URL.createObjectURL = vi.fn(() => 'blob:still')
})
afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

const shown = () => screen.getByRole('img', { name: 'Ana' }).getAttribute('src')

describe('a moving photo', () => {
  it('stands still, and plays while the person talks or the mouse is over it', async () => {
    const src = gif()
    const { rerender } = render(<PlainPersonImage src={src} alt="Ana" />)
    await waitFor(() => expect(shown()).toBe('blob:still'))

    rerender(<PlainPersonImage src={src} alt="Ana" playing />)
    expect(shown()).toBe(src)
    rerender(<PlainPersonImage src={src} alt="Ana" />)
    expect(shown()).toBe('blob:still')

    fireEvent.pointerEnter(screen.getByRole('img'))
    expect(shown()).toBe(src)
    fireEvent.pointerLeave(screen.getByRole('img'))
    expect(shown()).toBe('blob:still')
  })

  it('is made still once, however many show it', async () => {
    const src = gif()
    render(<PlainPersonImage src={src} alt="Ana" />)
    render(<PlainPersonImage src={src} alt="Bruno" />)
    await waitFor(() => expect(shown()).toBe('blob:still'))
    expect(fetch).toHaveBeenCalledTimes(1)
  })

  it('always plays where it is the subject', () => {
    const src = gif()
    render(<PlainPersonImage src={src} alt="Ana" always />)
    expect(shown()).toBe(src)
    expect(fetch).not.toHaveBeenCalled()
  })

  it('plays when it can not be made still', async () => {
    vi.stubGlobal('fetch', vi.fn().mockRejectedValue(new Error('other site')))
    const src = gif()
    render(<PlainPersonImage src={src} alt="Ana" />)
    await waitFor(() => expect(shown()).toBe(src))
  })

  it('leaves other pictures alone', () => {
    render(<PlainPersonImage src="/uploads/a.webp" alt="Ana" />)
    expect(shown()).toBe('/uploads/a.webp')
    expect(fetch).not.toHaveBeenCalled()
    expect([isGif('/a.GIF'), isGif('/a.gif?e=1'), isGif('/a.gif.png'), isGif('/x?f=a.webp')]).toEqual([true, true, false, false])
  })
})
