/**
 * The shared formatting cases (design/markdown/cases.json): the native client runs the
 * same file, so the two renderers can't drift apart.
 */
import { describe, it, expect } from 'vitest'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { hideSpoilers, parseBlocks, spoilerParts, type Block } from './markdown'

type SharedBlock =
  | { text: string }
  | { heading: number; text: string }
  | { quote: string }
  | { list: 'bullet' | 'ordered'; start?: number; items: string[] }
  | { code: string; text: string }

const cases = JSON.parse(readFileSync(resolve(__dirname, '../../../design/markdown/cases.json'), 'utf8')) as {
  blocks: { name: string; input: string; blocks: SharedBlock[] }[]
  spoilers: { name: string; input: string; parts: (string | { spoiler: string })[] }[]
  previews: { name: string; input: string; preview: string }[]
}

/** Our blocks in the shared file's shape. */
function shared(b: Block): SharedBlock {
  switch (b.kind) {
    case 'text':
      return { text: b.text }
    case 'heading':
      return { heading: b.level, text: b.text }
    case 'quote':
      return { quote: b.text }
    case 'list':
      return b.ordered ? { list: 'ordered', start: b.start, items: b.items } : { list: 'bullet', items: b.items }
    case 'code':
      return { code: b.language, text: b.text }
  }
}

describe('shared formatting cases', () => {
  it.each(cases.blocks.map((c) => [c.name, c] as const))('blocks: %s', (_name, c) => {
    expect(parseBlocks(c.input).map(shared)).toEqual(c.blocks)
  })

  it.each(cases.spoilers.map((c) => [c.name, c] as const))('spoilers: %s', (_name, c) => {
    expect(spoilerParts(c.input)).toEqual(c.parts)
  })

  it.each(cases.previews.map((c) => [c.name, c] as const))('previews: %s', (_name, c) => {
    expect(hideSpoilers(c.input)).toBe(c.preview)
  })
})
