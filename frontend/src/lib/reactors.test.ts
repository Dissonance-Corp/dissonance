import { describe, it, expect } from 'vitest'
import { reactorList, MAX_NAMED } from './reactors'

describe('reactorList', () => {
  it('names everyone, in the UI language', () => {
    expect(reactorList(['Ana'])).toBe('Ana')
    expect(reactorList(['Ana', 'Bruno', 'Carla'])).toBe('Ana, Bruno e Carla')
  })

  it('someone who left reads as "alguém"', () => {
    expect(reactorList(['Ana', null])).toBe('Ana e alguém')
  })

  it('past the limit, counts the rest', () => {
    const names = Array.from({ length: MAX_NAMED + 3 }, (_, i) => `P${i}`)
    expect(reactorList(names).endsWith('e mais 3')).toBe(true)
    expect(reactorList(names)).not.toContain(`P${MAX_NAMED}`)
  })
})
