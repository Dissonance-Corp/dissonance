'use strict'

const test = require('node:test')
const assert = require('node:assert/strict')
const { parseDeepLink, findDeepLink } = require('./deep-link')

test('parseDeepLink maps an invite link to the app route', () => {
  assert.equal(parseDeepLink('dissonance://invite/aB3_-xYz'), '/app/invite/aB3_-xYz')
  assert.equal(parseDeepLink('dissonance://invite/aB3_-xYz/'), '/app/invite/aB3_-xYz')
})

test('parseDeepLink opens the app for dissonance://open, and only that exact shape', () => {
  assert.equal(parseDeepLink('dissonance://open'), '/app')
  assert.equal(parseDeepLink('dissonance://open/'), '/app')
  for (const link of [
    'dissonance://open/extra',
    'dissonance://open?token=abc',
    'dissonance://open#token=abc',
    'dissonance://open:1/',
    'dissonance://reset/abc',
    'dissonance://reset?token=abc',
  ]) {
    assert.equal(parseDeepLink(link), null, link)
  }
})

test('parseDeepLink rejects other schemes, hosts and shapes', () => {
  for (const link of [
    'https://invite/abc',
    'dissonance://other/abc',
    'dissonance://invite',
    'dissonance://invite/',
    'dissonance://invite/abc/extra',
    'dissonance://user:pw@invite/abc',
    'dissonance://invite:8080/abc',
    'not a url',
    '',
  ]) {
    assert.equal(parseDeepLink(link), null, link)
  }
})

test('parseDeepLink never lets a code escape the invite route', () => {
  for (const code of ['..%2F..%2Fadmin', '%2e%2e', 'a%2Fb', 'a b', 'a.b', 'a%00b', '<script>', 'a?x=1', 'a#x']) {
    const link = parseDeepLink(`dissonance://invite/${code}`)
    if (link !== null) assert.match(link, /^\/app\/invite\/[A-Za-z0-9_-]+$/, code)
  }
  assert.equal(parseDeepLink('dissonance://invite/a.b'), null)
  assert.equal(parseDeepLink('dissonance://invite/a%2Fb'), null)
  assert.equal(parseDeepLink('dissonance://invite/%2e%2e'), null)
})

test('parseDeepLink bounds the input size', () => {
  assert.equal(parseDeepLink(`dissonance://invite/${'a'.repeat(65)}`), null)
  assert.equal(parseDeepLink(`dissonance://invite/${'a'.repeat(64)}`), `/app/invite/${'a'.repeat(64)}`)
  assert.equal(parseDeepLink(`dissonance://invite/${'a'.repeat(300)}`), null)
})

test('parseDeepLink ignores non-strings', () => {
  for (const value of [undefined, null, 42, {}, []]) assert.equal(parseDeepLink(value), null)
})

test('findDeepLink picks the first valid link from argv', () => {
  const argv = ['C:\\Dissonance.exe', '--hidden', 'dissonance://bad/x', 'dissonance://invite/abc123']
  assert.equal(findDeepLink(argv), '/app/invite/abc123')
  assert.equal(findDeepLink(['C:\\Dissonance.exe']), null)
  assert.equal(findDeepLink(undefined), null)
})
