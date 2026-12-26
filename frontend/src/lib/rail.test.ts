import { describe, it, expect } from 'vitest'
import { arrange, canStep, move, step, ungroup, updateFolder, type RailItem } from './rail'

const S = (server: string): RailItem => ({ server })
const F = (folder: string, servers: string[], name: string | null = null, color: number | null = null): RailItem => ({
  folder,
  name,
  color,
  servers,
})
const id = () => 'new'

describe('arrange', () => {
  it('drops servers I left, puts new ones on top, and undoes folders of one', () => {
    const items = [S('a'), F('f', ['b', 'gone']), S('gone'), S('a')]
    expect(arrange(items, ['n', 'a', 'b'])).toEqual([S('n'), S('a'), S('b')])
  })

  it('keeps an arranged rail as it is', () => {
    const items = [F('f', ['b', 'a'], 'Jogos', 2), S('c')]
    expect(arrange(items, ['a', 'b', 'c'])).toEqual(items)
  })
})

describe('move', () => {
  const rail = [S('a'), S('b'), F('f', ['c', 'd']), S('e')]

  it('reorders servers at the top level, both ways', () => {
    expect(move(rail, { server: 'a' }, { kind: 'gap', index: 2 })).toEqual([S('b'), S('a'), F('f', ['c', 'd']), S('e')])
    expect(move(rail, { server: 'e' }, { kind: 'gap', index: 0 })).toEqual([S('e'), S('a'), S('b'), F('f', ['c', 'd'])])
  })

  it('a server dropped on another makes a folder of the two, in its place', () => {
    expect(move(rail, { server: 'e' }, { kind: 'merge', server: 'b' }, id)).toEqual([
      S('a'),
      F('new', ['b', 'e']),
      F('f', ['c', 'd']),
    ])
  })

  it('a server dropped on a folder goes in at the end', () => {
    expect(move(rail, { server: 'a' }, { kind: 'into', folder: 'f' })).toEqual([S('b'), F('f', ['c', 'd', 'a']), S('e')])
  })

  it('taking one of two out of a folder undoes it', () => {
    expect(move(rail, { server: 'c' }, { kind: 'gap', index: 0 })).toEqual([S('c'), S('a'), S('b'), S('d'), S('e')])
  })

  it('reorders inside a folder', () => {
    const three = [F('f', ['c', 'd', 'x'])]
    expect(move(three, { server: 'c' }, { kind: 'gap', index: 3, inFolder: 'f' })).toEqual([F('f', ['d', 'x', 'c'])])
    expect(move(three, { server: 'x' }, { kind: 'gap', index: 0, inFolder: 'f' })).toEqual([F('f', ['x', 'c', 'd'])])
  })

  it('moves a whole folder, only between top-level items', () => {
    expect(move(rail, { folder: 'f' }, { kind: 'gap', index: 0 })).toEqual([F('f', ['c', 'd']), S('a'), S('b'), S('e')])
    expect(move(rail, { folder: 'f' }, { kind: 'gap', index: 4 })).toEqual([S('a'), S('b'), S('e'), F('f', ['c', 'd'])])
    expect(move(rail, { folder: 'f' }, { kind: 'into', folder: 'f' })).toBe(rail)
  })

  it('nothing happens for a server dropped on itself', () => {
    expect(move(rail, { server: 'a' }, { kind: 'merge', server: 'a' })).toBe(rail)
  })
})

describe('step (Move up / down)', () => {
  const rail = [S('a'), F('f', ['c', 'd']), S('e')]

  it('moves among top-level neighbours, folders included', () => {
    expect(step(rail, 'a', 1)).toEqual([F('f', ['c', 'd']), S('a'), S('e')])
    expect(step(rail, 'e', -1)).toEqual([S('a'), S('e'), F('f', ['c', 'd'])])
  })

  it('moves inside its folder', () => {
    expect(step(rail, 'd', -1)).toEqual([S('a'), F('f', ['d', 'c']), S('e')])
  })

  it('knows when it cannot move', () => {
    expect(canStep(rail, 'a', -1)).toBe(false)
    expect(canStep(rail, 'e', 1)).toBe(false)
    expect(canStep(rail, 'c', -1)).toBe(false)
    expect(canStep(rail, 'c', 1)).toBe(true)
  })
})

describe('folders', () => {
  it('renames, colors and ungroups in place', () => {
    const rail = [S('a'), F('f', ['c', 'd']), S('e')]
    expect(updateFolder(rail, 'f', { name: 'Jogos', color: 3 })).toEqual([S('a'), F('f', ['c', 'd'], 'Jogos', 3), S('e')])
    expect(ungroup(rail, 'f')).toEqual([S('a'), S('c'), S('d'), S('e')])
  })
})
