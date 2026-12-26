import { describe, expect, it } from 'vitest'
import { isSpoilerImage, isSpoilerName, markSpoiler, plainName, spoilerName } from './spoilerFile'

describe('spoilerFile', () => {
  it('marks and unmarks a name, once', () => {
    expect(spoilerName('foto.png', true)).toBe('SPOILER_foto.png')
    expect(spoilerName('SPOILER_foto.png', true)).toBe('SPOILER_foto.png')
    expect(spoilerName('SPOILER_foto.png', false)).toBe('foto.png')
    expect(spoilerName('foto.png', false)).toBe('foto.png')
  })

  it('reads the mark only at the start of a name that has something after it', () => {
    expect(isSpoilerName('SPOILER_a.png')).toBe(true)
    expect(isSpoilerName('SPOILER_')).toBe(false)
    expect(isSpoilerName('spoiler_a.png')).toBe(false)
    expect(isSpoilerName('a_SPOILER_.png')).toBe(false)
    expect(isSpoilerName(null)).toBe(false)
    expect(plainName('SPOILER_a.png')).toBe('a.png')
    expect(plainName('SPOILER_')).toBe('SPOILER_')
  })

  it('keeps a long name within what the server takes, with its extension', () => {
    const name = spoilerName(`${'a'.repeat(251)}.png`, true)
    expect(name).toHaveLength(255)
    expect(name.endsWith('a.png')).toBe(true)
    expect(isSpoilerName(name)).toBe(true)
  })

  it('renames the file and keeps the rest of it', () => {
    const file = new File(['abc'], 'foto.png', { type: 'image/png', lastModified: 5 })
    const marked = markSpoiler(file, true)
    expect(marked).toMatchObject({ name: 'SPOILER_foto.png', type: 'image/png', size: 3, lastModified: 5 })
    expect(markSpoiler(file, false)).toBe(file)
  })

  it('only pictures are hidden', () => {
    expect(isSpoilerImage({ filename: 'SPOILER_a.webp', contentType: 'image/webp' })).toBe(true)
    expect(isSpoilerImage({ filename: 'SPOILER_a.pdf', contentType: 'application/pdf' })).toBe(false)
    expect(isSpoilerImage({ filename: 'a.webp', contentType: 'image/webp' })).toBe(false)
  })
})
