import { describe, expect, it } from 'vitest'
import { stickerNameFromFile, stickerOf, stickerToken } from './sticker'

const ID = 'ca71b1e1-768e-4e5a-8a66-8dde81289e38'

describe('stickerOf', () => {
  it('is the id only when the whole message is one sticker', () => {
    expect(stickerOf(stickerToken(ID))).toBe(ID)
    expect(stickerOf(`  ${stickerToken(ID)}
`)).toBe(ID)
    expect(stickerOf(`olha ${stickerToken(ID)}`)).toBeNull()
    expect(stickerOf('<sticker:not-a-uuid>')).toBeNull()
    expect(stickerOf(null)).toBeNull()
  })
})

describe('stickerNameFromFile', () => {
  it('turns separators into spaces and keeps 2 to 30 characters', () => {
    expect(stickerNameFromFile('gato_surpreso-2.png')).toBe('gato surpreso 2')
    expect(stickerNameFromFile('x.gif')).toBe('Figurinha')
    expect(stickerNameFromFile(`${'a'.repeat(40)}.webp`)).toHaveLength(30)
  })
})
