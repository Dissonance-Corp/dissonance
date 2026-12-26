'use strict'

const test = require('node:test')
const assert = require('node:assert/strict')
const { MAX_UNREAD, normalizeUnreadCount, unreadDescription, createDotBitmap } = require('./badge')

test('normalizeUnreadCount accepts only finite numbers and clamps them', () => {
  assert.equal(normalizeUnreadCount(3), 3)
  assert.equal(normalizeUnreadCount(3.9), 3)
  assert.equal(normalizeUnreadCount(0), 0)
  assert.equal(normalizeUnreadCount(-5), 0)
  assert.equal(normalizeUnreadCount(1e9), MAX_UNREAD)
  assert.equal(normalizeUnreadCount(Infinity), 0)
  assert.equal(normalizeUnreadCount(NaN), 0)
})

test('normalizeUnreadCount treats non-numbers as zero', () => {
  for (const value of ['5', null, undefined, {}, [5], true]) assert.equal(normalizeUnreadCount(value), 0)
})

test('unreadDescription handles zero, one and many', () => {
  assert.equal(unreadDescription(0), 'Dissonance')
  assert.equal(unreadDescription(1), 'Dissonance — 1 mensagem não lida')
  assert.equal(unreadDescription(7), 'Dissonance — 7 mensagens não lidas')
})

test('createDotBitmap is a BGRA red dot with transparent corners', () => {
  const size = 16
  const bitmap = createDotBitmap(size)
  assert.equal(bitmap.length, size * size * 4)
  assert.equal(bitmap[3], 0) // top-left pixel: transparent
  const centre = ((size / 2) * size + size / 2) * 4
  assert.deepEqual([...bitmap.subarray(centre, centre + 4)], [0x45, 0x42, 0xed, 0xff])
})
