import { describe, expect, it } from 'vitest'
import { OPAQUE_TYPE, playsInline, shownType } from './fileTypes'

describe('the type a file of an encrypted message is shown with', () => {
  it('keeps pictures, audio and video the browser only paints or plays', () => {
    for (const type of ['image/png', 'image/jpeg', 'image/gif', 'image/webp', 'video/mp4', 'video/webm', 'audio/mpeg', 'audio/ogg', 'audio/wav']) {
      expect(shownType(type)).toBe(type)
      expect(playsInline(type)).toBe(true)
    }
  })

  it('reads the type without its parameters and in any case', () => {
    expect(shownType('audio/webm;codecs=opus')).toBe('audio/webm')
    expect(shownType(' Image/PNG ; charset=x')).toBe('image/png')
  })

  it('turns anything that can carry a script into an opaque download', () => {
    const scripted = [
      'image/svg+xml',
      'IMAGE/SVG+XML',
      'image/svg+xml;charset=utf-8',
      'text/html',
      'application/xhtml+xml',
      'text/xml',
      'application/xml',
      'application/javascript',
      'application/pdf',
      'text/plain',
    ]
    for (const type of scripted) {
      expect(shownType(type)).toBe(OPAQUE_TYPE)
      expect(playsInline(type)).toBe(false)
    }
  })

  it('does not let a made-up type pass by starting like a picture or a video', () => {
    for (const type of ['image/', 'image/x-anything', 'video/x-html', 'audio/svg+xml', 'image/png/svg+xml', 'image/png,text/html']) {
      expect(shownType(type)).toBe(OPAQUE_TYPE)
    }
  })

  it('treats a missing type as opaque', () => {
    expect(shownType('')).toBe(OPAQUE_TYPE)
    expect(shownType(null)).toBe(OPAQUE_TYPE)
    expect(shownType(undefined)).toBe(OPAQUE_TYPE)
    expect(playsInline(undefined)).toBe(false)
  })
})
