import { describe, it, expect } from 'vitest'
import { applyDraw, drawPacket, inkOpacity, inkUnder, LIVE_STALE_MS, myInk, parseDraw, stillShown, withoutAuthor, type DrawStroke } from './drawStrokes'

const line = (id: string, author: string, isLaser = false): DrawStroke => ({
  id,
  author,
  isLaser,
  points: [{ x: 0.1, y: 0.5 }, { x: 0.9, y: 0.5 }],
  color: '#FF6B6E',
  width: 3,
  createdAt: 1,
})

describe('drawStrokes', () => {
  it('a stroke is stamped with when it arrived here, not the sender’s clock', () => {
    const out = applyDraw([], { type: 'stroke', stroke: line('s1', 'x') }, 'bruno', 'carla', 'all', 5000)
    expect(out[0].createdAt).toBe(5000)
  })

  it('a stroke belongs to whoever sent it, whatever the message says', () => {
    const forged = { ...line('s1', 'carla'), author: 'carla' }
    const out = applyDraw([], { type: 'stroke', stroke: forged }, 'bruno', 'carla')
    expect(out[0].author).toBe('bruno')
  })

  it('erase removes only the sender’s own strokes', () => {
    const strokes = [line('a', 'ana'), line('b', 'bruno')]
    expect(applyDraw(strokes, { type: 'erase', ids: ['a', 'b'] }, 'bruno', 'carla').map((s) => s.id)).toEqual(['a'])
  })

  it('clear from the person sharing empties the live; from anyone else, only their strokes', () => {
    const strokes = [line('a', 'ana'), line('b', 'bruno')]
    expect(applyDraw(strokes, { type: 'clear' }, 'carla', 'carla')).toEqual([])
    expect(applyDraw(strokes, { type: 'clear' }, 'ana', 'carla').map((s) => s.id)).toEqual(['b'])
  })

  it('leaving the call takes your strokes along', () => {
    expect(withoutAuthor([line('a', 'ana'), line('b', 'bruno')], 'ana').map((s) => s.id)).toEqual(['b'])
  })

  it('my ink is my pen strokes only (laser goes by itself)', () => {
    expect(myInk([line('a', 'ana'), line('l', 'ana', true), line('b', 'bruno')], 'ana').map((s) => s.id)).toEqual(['a'])
  })

  it('the eraser finds my strokes passing near the pointer, between points too', () => {
    const toPx = (p: { x: number; y: number }) => ({ x: p.x * 100, y: p.y * 100 })
    const strokes = [line('a', 'ana'), line('b', 'bruno')]
    // Halfway along the line, far from both of its points.
    expect(inkUnder(strokes, 'ana', { x: 50, y: 55 }, 8, toPx)).toEqual(['a'])
    expect(inkUnder(strokes, 'ana', { x: 50, y: 70 }, 8, toPx)).toEqual([])
  })

  it('packets go out in the web format, without the author, and come back', () => {
    const packet = drawPacket('carla', { type: 'stroke', stroke: line('a', 'ana') })
    const text = new TextDecoder().decode(packet)
    expect(text).toContain('"targetSharerId":"carla"')
    expect(text).not.toContain('author')
    expect(parseDraw(packet)?.message).toMatchObject({ type: 'stroke', stroke: { id: 'a' } })

    expect(parseDraw(drawPacket('carla', { type: 'erase', ids: ['a'] }))).toEqual({ target: 'carla', message: { type: 'erase', ids: ['a'] } })
    expect(parseDraw(drawPacket('carla', { type: 'clear' }))).toEqual({ target: 'carla', message: { type: 'clear' } })
  })

  it('ignores what is not a drawing, or a malformed one', () => {
    const enc = (v: unknown) => new TextEncoder().encode(JSON.stringify(v))
    expect(parseDraw(enc({ other: 1 }))).toBeNull()
    expect(parseDraw(new TextEncoder().encode('nope'))).toBeNull()
    expect(parseDraw(enc({ dissonance_draw: { type: 'stroke', targetSharerId: 'c', stroke: { id: 1 } } }))).toBeNull()
    expect(parseDraw(enc({ dissonance_draw: { type: 'clear' } }))).toBeNull()
  })

  it('who may draw: only the person sharing decides, and what it no longer allows goes', () => {
    const strokes = [line('p', 'ana'), line('l', 'ana', true)]
    expect(applyDraw(strokes, { type: 'policy', policy: 'laser' }, 'carla', 'carla').map((s) => s.id)).toEqual(['l'])
    expect(applyDraw(strokes, { type: 'policy', policy: 'off' }, 'bruno', 'carla')).toEqual(strokes)
    // A pen stroke under "laser only" is dropped on arrival.
    expect(applyDraw([], { type: 'stroke', stroke: line('p', 'x') }, 'ana', 'carla', 'laser')).toEqual([])
    expect(parseDraw(drawPacket('carla', { type: 'policy', policy: 'off' }))).toEqual({ target: 'carla', message: { type: 'policy', policy: 'off', fade: 0 } })
    expect(parseDraw(new TextEncoder().encode(JSON.stringify({ dissonance_draw: { type: 'policy', policy: 'king', targetSharerId: 'c' } })))).toBeNull()
  })

  it('how long pen strokes stay travels with the policy; an older app or a strange value means until erased', () => {
    expect(parseDraw(drawPacket('carla', { type: 'policy', policy: 'all', fade: 30 }))?.message).toEqual({ type: 'policy', policy: 'all', fade: 30 })
    const enc = (v: unknown) => new TextEncoder().encode(JSON.stringify(v))
    expect(parseDraw(enc({ dissonance_draw: { type: 'policy', policy: 'all', targetSharerId: 'c' } }))?.message).toEqual({ type: 'policy', policy: 'all', fade: 0 })
    expect(parseDraw(enc({ dissonance_draw: { type: 'policy', policy: 'all', fade: 7, targetSharerId: 'c' } }))?.message).toEqual({ type: 'policy', policy: 'all', fade: 0 })
  })

  it('pen ink stays without a time, goes after it with one; laser ink always goes after 2 s', () => {
    const pen = { ...line('p', 'ana'), createdAt: 0 }
    const laser = { ...line('l', 'ana', true), createdAt: 0 }
    expect(stillShown([pen, laser], 0, 60_000).map((s) => s.id)).toEqual(['p'])
    expect(stillShown([pen, laser], 10, 1_000).map((s) => s.id)).toEqual(['p', 'l'])
    expect(stillShown([pen, laser], 10, 9_999).map((s) => s.id)).toEqual(['p'])
    expect(stillShown([pen, laser], 10, 10_000)).toEqual([])
    // Nothing went: the same list, so nobody re-renders for nothing.
    const both = [pen, laser]
    expect(stillShown(both, 10, 500)).toBe(both)
  })

  it('pen ink fades out over its last second; laser ink all along', () => {
    const pen = { ...line('p', 'ana'), createdAt: 0 }
    expect(inkOpacity(pen, 0, 999_999)).toBe(1)
    expect(inkOpacity(pen, 10, 8_000)).toBe(1)
    expect(inkOpacity(pen, 10, 9_500)).toBeCloseTo(0.5)
    expect(inkOpacity({ ...line('l', 'ana', true), createdAt: 0 }, 0, 1_000)).toBeCloseTo(0.5)
  })

  it('a stroke shows while it is drawn, in pieces, and the finished one takes its place', () => {
    const piece = (points: { x: number; y: number }[]) => ({ ...line('a', 'x'), points })
    let s = applyDraw([], { type: 'live', stroke: piece([{ x: 0.1, y: 0.1 }, { x: 0.2, y: 0.2 }]), from: 0 }, 'ana', 'carla', 'all', 10)
    s = applyDraw(s, { type: 'live', stroke: piece([{ x: 0.3, y: 0.3 }]), from: 2 }, 'ana', 'carla', 'all', 20)
    expect(s).toHaveLength(1)
    expect(s[0]).toMatchObject({ author: 'ana', live: true, createdAt: 20 })
    expect(s[0].points).toHaveLength(3)
    // The same piece again changes nothing.
    s = applyDraw(s, { type: 'live', stroke: piece([{ x: 0.3, y: 0.3 }]), from: 2 }, 'ana', 'carla', 'all', 30)
    expect(s[0].points).toHaveLength(3)
    // Someone else's stroke of the same id is theirs.
    expect(applyDraw(s, { type: 'live', stroke: piece([{ x: 0.5, y: 0.5 }]), from: 0 }, 'bruno', 'carla')).toHaveLength(2)
    // Finished: it replaces the pieces, and a late piece doesn't bring them back.
    s = applyDraw(s, { type: 'stroke', stroke: piece([{ x: 0.1, y: 0.1 }, { x: 0.4, y: 0.4 }]) }, 'ana', 'carla', 'all', 40)
    expect(s).toHaveLength(1)
    expect(s[0].live).toBeUndefined()
    expect(applyDraw(s, { type: 'live', stroke: piece([{ x: 0.9, y: 0.9 }]), from: 2 }, 'ana', 'carla')).toBe(s)
    // Under "nobody", a piece never shows.
    expect(applyDraw([], { type: 'live', stroke: piece([{ x: 0.1, y: 0.1 }]), from: 0 }, 'ana', 'carla', 'off')).toEqual([])
  })

  it('a stroke whose sender went quiet goes', () => {
    const s = { ...line('a', 'ana'), live: true, createdAt: 0 }
    expect(stillShown([s], 0, LIVE_STALE_MS - 1)).toHaveLength(1)
    expect(stillShown([s], 0, LIVE_STALE_MS)).toHaveLength(0)
  })

  it('pieces travel with where they start, in short numbers, and an older packet still reads', () => {
    const stroke = { ...line('a', 'ana'), live: true, points: [{ x: 0.123456789, y: 0.5 }] }
    const text = new TextDecoder().decode(drawPacket('carla', { type: 'live', stroke, from: 3 }))
    expect(text).toContain('"from":3')
    expect(text).toContain('"x":0.1235')
    expect(text).not.toContain('author')
    expect(text).not.toContain('"live":')
    expect(parseDraw(new TextEncoder().encode(text))).toEqual({ target: 'carla', message: { type: 'live', stroke: { ...stroke, author: undefined, live: undefined, points: [{ x: 0.1235, y: 0.5 }] }, from: 3 } })
    // A piece with no place to go is not a drawing.
    const bad = text.replace('"from":3', '"from":-1')
    expect(parseDraw(new TextEncoder().encode(bad))).toBeNull()
  })
})
