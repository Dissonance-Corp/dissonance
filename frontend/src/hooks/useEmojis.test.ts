import { describe, expect, it } from 'vitest'
import { emojiNameFromFile } from './useEmojis'

describe('emojiNameFromFile', () => {
  it('makes a valid emoji name from a file name', () => {
    expect(emojiNameFromFile('Party Parrot.gif')).toBe('Party_Parrot')
    expect(emojiNameFromFile('coração-feliz.png')).toBe('coracao_feliz')
    expect(emojiNameFromFile('x.png')).toBe('emoji')
    expect(emojiNameFromFile(`${'a'.repeat(40)}.webp`)).toHaveLength(32)
  })
})
