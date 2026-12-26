import { describe, expect, it } from 'vitest'
import { customEmojiUrl, emojiOnlyCount, findEmoji, loadEmojiData, parseCustomEmoji, searchEmoji, splitEmoji, twemojiKey, withSkin } from './emoji'

describe('emoji in text', () => {
  it('splits sequences whole: skin tones, ZWJ, flags, keycaps', () => {
    const parts = splitEmoji('oi 👍🏽 família 👨‍👩‍👧‍👦 🇧🇷 1️⃣ fim')
    expect(parts.filter((p) => typeof p !== 'string').map((p) => (p as { emoji: string }).emoji)).toEqual([
      '👍🏽',
      '👨‍👩‍👧‍👦',
      '🇧🇷',
      '1️⃣',
    ])
    expect(parts.map((p) => (typeof p === 'string' ? p : p.emoji)).join('')).toBe('oi 👍🏽 família 👨‍👩‍👧‍👦 🇧🇷 1️⃣ fim')
  })

  it('leaves plain text, digits and text-style symbols alone', () => {
    expect(splitEmoji('placar 2 a 1 © 2026')).toEqual(['placar 2 a 1 © 2026'])
  })

  it('names files like Twemoji', () => {
    expect(twemojiKey('❤️')).toBe('2764')
    expect(twemojiKey('🏳️‍🌈')).toBe('1f3f3-fe0f-200d-1f308')
    expect(twemojiKey('👍🏽')).toBe('1f44d-1f3fd')
  })

  it('knows emoji-only messages', () => {
    expect(emojiOnlyCount('😂😂 🎉')).toBe(3)
    expect(emojiOnlyCount('kkk 😂')).toBeNull()
    expect(emojiOnlyCount('  ')).toBeNull()
  })
})

describe('emoji data', () => {
  it('searches in Portuguese and English, accents optional', async () => {
    const data = await loadEmojiData()
    expect(data.categories.map((c) => c.id)).toEqual(['people', 'nature', 'food', 'activities', 'travel', 'objects', 'symbols', 'flags'])
    expect(searchEmoji(data, 'kkk').some((e) => e.u === '😂')).toBe(true)
    expect(searchEmoji(data, 'coracao vermelho').some((e) => e.u === '❤️')).toBe(true)
    expect(searchEmoji(data, ':joy:').some((e) => e.u === '😂')).toBe(true)
    expect(searchEmoji(data, 'thumbs').some((e) => e.u === '👍')).toBe(true)
  })

  it('applies and recognizes skin tones', async () => {
    const data = await loadEmojiData()
    const thumbs = findEmoji(data, '👍')!
    expect(withSkin(thumbs, 3)).toBe('👍🏽')
    expect(findEmoji(data, '👍🏿')?.u).toBe('👍')
  })
})

describe('custom emoji', () => {
  const id = '3f2da94c-6087-4c21-8ef3-a7fa0d31eafa'

  it('splits tokens out of text and counts them as emoji', () => {
    const parts = splitEmoji(`oi <:party_parrot:${id}> e <a:dance:${id}>!`)
    expect(parts.filter((p) => typeof p !== 'string')).toEqual([{ emoji: `<:party_parrot:${id}>` }, { emoji: `<a:dance:${id}>` }])
    expect(emojiOnlyCount(`<:party_parrot:${id}> 😂`)).toBe(2)
  })

  it('parses tokens', () => {
    expect(parseCustomEmoji(`<a:dance:${id}>`)).toEqual({ animated: true, name: 'dance', id })
    expect(parseCustomEmoji(':dance:')).toBeNull()
    expect(customEmojiUrl(id)).toBe(`/api/emojis/${id}`)
  })
})
