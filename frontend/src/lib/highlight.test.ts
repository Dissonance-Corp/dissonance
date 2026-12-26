/** The shared highlighting cases (design/markdown/highlight.json): native runs them too. */
import { describe, it, expect } from 'vitest'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { highlight } from './highlight'

const { cases } = JSON.parse(readFileSync(resolve(__dirname, '../../../design/markdown/highlight.json'), 'utf8')) as {
  cases: { name: string; lang: string; input: string; tokens: [string, string][] }[]
}

describe('shared highlighting cases', () => {
  it.each(cases.map((c) => [c.name, c] as const))('%s', (_name, c) => {
    expect(highlight(c.input, c.lang)).toEqual(c.tokens)
  })
})
