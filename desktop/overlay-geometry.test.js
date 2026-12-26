'use strict'

const test = require('node:test')
const assert = require('node:assert/strict')
const {
  parseSourceId,
  findDisplay,
  parseRectLine,
  chooseRect,
  matchAspect,
  resolveOverlayBounds,
  sanitizeStroke,
  sanitizeDrawEvent,
  MAX_POINTS,
} = require('./overlay-geometry')

test('parseSourceId reads window and screen ids and rejects the rest', () => {
  assert.deepEqual(parseSourceId('window:1234:0'), { kind: 'window', hwnd: '1234' })
  assert.deepEqual(parseSourceId('screen:0:0'), { kind: 'screen' })
  for (const bad of ['', 'window:abc:0', 'window:12', 'screen:x', 'other:1:2', null, 5, undefined]) {
    assert.equal(parseSourceId(bad), null, String(bad))
  }
})

test('findDisplay matches by display_id and falls back to the primary', () => {
  const a = { id: 1 }
  const b = { id: 2 }
  assert.equal(findDisplay([a, b], '2', a), b)
  assert.equal(findDisplay([a, b], '', a), a)
  assert.equal(findDisplay([a, b], '9', b), b)
})

test('parseRectLine understands the helper answers', () => {
  assert.deepEqual(parseRectLine('gone'), { state: 'gone' })
  assert.deepEqual(parseRectLine(' iconic \r'), { state: 'iconic' })
  assert.deepEqual(parseRectLine('rect 708,331,1332,692 707,300,1333,693'), {
    state: 'rect',
    client: { x: 708, y: 331, width: 624, height: 361 },
    frame: { x: 707, y: 300, width: 626, height: 393 },
  })
})

test('parseRectLine rejects garbage and empty rectangles', () => {
  for (const bad of ['', 'nope', 'rect 1,2,3', 'rect 0,0,0,0 0,0,0,0', null, undefined]) {
    assert.equal(parseRectLine(bad), null, String(bad))
  }
})

test('chooseRect picks the area whose shape matches the shared video', () => {
  const client = { x: 0, y: 0, width: 624, height: 361 }
  const frame = { x: -7, y: -31, width: 640, height: 400 }
  assert.equal(chooseRect({ client, frame }, 624 / 360), client)
  assert.equal(chooseRect({ client, frame }, 640 / 400), frame)
})

test('chooseRect falls back to what exists', () => {
  const client = { x: 0, y: 0, width: 10, height: 10 }
  const empty = { x: 0, y: 0, width: 0, height: 0 }
  assert.equal(chooseRect({ client, frame: empty }, 1), client)
  assert.equal(chooseRect({ client: empty, frame: client }, 1), client)
  assert.equal(chooseRect({ client, frame: { ...client, width: 20 } }, 0), client)
})

test('matchAspect trims the odd pixel the encoder drops, anchored at the top-left', () => {
  const rect = { x: 708, y: 331, width: 624, height: 361 }
  assert.deepEqual(matchAspect(rect, 624 / 360), { x: 708, y: 331, width: 624, height: 360 })
})

test('matchAspect uses the exact video size when it is within a couple of pixels', () => {
  const rect = { x: 908, y: 181, width: 717, height: 472 }
  assert.deepEqual(matchAspect(rect, 716 / 472, { width: 716, height: 472 }), { x: 908, y: 181, width: 716, height: 472 })
  const far = { x: 0, y: 0, width: 640, height: 400 }
  assert.equal(matchAspect(far, 0, { width: 624, height: 360 }), far)
})

test('matchAspect leaves alone a rectangle that is not what the video shows', () => {
  const rect = { x: 0, y: 0, width: 640, height: 400 }
  assert.equal(matchAspect(rect, 624 / 360), rect)
  assert.equal(matchAspect(rect, 0), rect)
})

const displays = [
  { id: 1, bounds: { x: 0, y: 0, width: 2560, height: 1440 } },
  { id: 2, bounds: { x: 2560, y: 0, width: 1920, height: 1080 } },
]
const base = { aspect: 1, displays, primary: displays[0], toDip: (r) => ({ ...r }) }

test('resolveOverlayBounds covers the display of a shared screen', async () => {
  const result = await resolveOverlayBounds({
    ...base,
    source: { id: 'screen:1:0', displayId: '2' },
    queryWindow: async () => assert.fail('no window to ask about'),
  })
  assert.deepEqual(result, { show: true, bounds: displays[1].bounds })
})

test('resolveOverlayBounds follows a shared window through the helper', async () => {
  let asked
  const result = await resolveOverlayBounds({
    ...base,
    aspect: 624 / 360,
    source: { id: 'window:77:0', displayId: '' },
    queryWindow: async (hwnd) => {
      asked = hwnd
      return 'rect 708,331,1332,692 707,300,1333,693'
    },
    toDip: (r) => ({ x: r.x / 2, y: r.y / 2, width: r.width / 2, height: r.height / 2 }),
  })
  assert.equal(asked, '77')
  assert.deepEqual(result, { show: true, bounds: { x: 354, y: 165.5, width: 312, height: 180 } })
})

test('resolveOverlayBounds hides when there is nothing to draw on', async () => {
  const hidden = { show: false }
  const win = { id: 'window:77:0', displayId: '' }
  assert.deepEqual(await resolveOverlayBounds({ ...base, source: null, queryWindow: async () => '' }), hidden)
  assert.deepEqual(await resolveOverlayBounds({ ...base, source: { id: 'junk' }, queryWindow: async () => '' }), hidden)
  for (const answer of ['iconic', 'gone', 'garbage', null]) {
    assert.deepEqual(await resolveOverlayBounds({ ...base, source: win, queryWindow: async () => answer }), hidden, String(answer))
  }
})

test('sanitizeStroke clamps what it keeps and drops what it should not', () => {
  const stroke = sanitizeStroke({
    id: 'x',
    points: [{ x: -1, y: 2 }, { x: 0.5, y: 0.25 }, { x: 'a', y: 1 }, null],
    color: '#F23F43',
    width: 500,
    isLaser: true,
    evil: 'ignored',
  })
  assert.deepEqual(stroke, {
    points: [{ x: 0, y: 1 }, { x: 0.5, y: 0.25 }],
    color: '#F23F43',
    width: 24,
    isLaser: true,
  })
})

test('sanitizeStroke replaces a bad colour or width and caps the length', () => {
  const stroke = sanitizeStroke({ points: Array.from({ length: MAX_POINTS + 50 }, () => ({ x: 0, y: 0 })), color: 'url(x)', width: 'a' })
  assert.equal(stroke.points.length, MAX_POINTS)
  assert.equal(stroke.color, '#f23f43')
  assert.equal(stroke.width, 3)
  assert.equal(stroke.isLaser, false)
})

test('sanitizeStroke rejects strokes without usable points', () => {
  for (const bad of [null, 'x', {}, { points: [] }, { points: [{ x: NaN, y: 0 }] }, { points: 'abc' }]) {
    assert.equal(sanitizeStroke(bad), null)
  }
})

test('sanitizeDrawEvent accepts only stroke and clear', () => {
  assert.deepEqual(sanitizeDrawEvent({ type: 'clear', extra: 1 }), { type: 'clear' })
  assert.equal(sanitizeDrawEvent({ type: 'stroke', stroke: { points: [] } }), null)
  assert.equal(sanitizeDrawEvent({ type: 'other' }), null)
  assert.equal(sanitizeDrawEvent(null), null)
  assert.equal(sanitizeDrawEvent({ type: 'stroke', stroke: { points: [{ x: 0.1, y: 0.2 }] } }).type, 'stroke')
})

test('a stroke keeps the time it has left on a live with a time, within 5 min', () => {
  const at = (lifeMs) => sanitizeStroke({ points: [{ x: 0.1, y: 0.2 }], lifeMs }).lifeMs
  assert.equal(at(10_000), 10_000)
  assert.equal(at(60 * 60 * 1000), 5 * 60 * 1000)
  assert.equal(at(undefined), undefined)
  assert.equal(at(-1), undefined)
  assert.equal(at('10'), undefined)
})
