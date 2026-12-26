/**
 * The shared slash command cases (design/commands/cases.json): the native client runs the
 * same file, so the two can't drift apart.
 */
import { describe, it, expect } from 'vitest'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { commandSuggestions, runCommand, type CommandResult } from './commands'

type Shared = null | 'incomplete' | { send: string } | { gif: string } | { poll: string }

const cases = JSON.parse(readFileSync(resolve(__dirname, '../../../design/commands/cases.json'), 'utf8')) as {
  commands: { name: string; input: string; result: Shared }[]
}

/** Our result in the shared file's shape. */
function shared(r: CommandResult | null): Shared {
  if (!r) return null
  switch (r.kind) {
    case 'incomplete':
      return 'incomplete'
    case 'send':
      return { send: r.content }
    case 'gif':
      return { gif: r.search }
    case 'poll':
      return { poll: r.question }
  }
}

describe('shared slash command cases', () => {
  it.each(cases.commands.map((c) => [c.name, c] as const))('%s', (_name, c) => {
    expect(shared(runCommand(c.input))).toEqual(c.result)
  })
})

describe('commandSuggestions', () => {
  it('lists every command for a lone slash', () => {
    expect(commandSuggestions('/')?.length).toBe(7)
  })

  it('filters by the start of the name', () => {
    expect(commandSuggestions('/sp')?.map((c) => c.name)).toEqual(['spoiler'])
    expect(commandSuggestions('/T')?.map((c) => c.name)).toEqual(['tableflip'])
  })

  it('is closed once the name is followed by anything, or the slash is not first', () => {
    expect(commandSuggestions('/shrug ')).toBeNull()
    expect(commandSuggestions('oi /')).toBeNull()
    expect(commandSuggestions('')).toBeNull()
  })
})
