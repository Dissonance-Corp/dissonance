'use strict'

const test = require('node:test')
const assert = require('node:assert/strict')
const crypto = require('node:crypto')
const { createPkce, buildAuthUrl, parseCallback } = require('./native-login')

test('createPkce: the challenge is the S256 of the verifier and both fit the server rules', () => {
  const { verifier, state, challenge } = createPkce()
  assert.match(verifier, /^[A-Za-z0-9_-]{43}$/)
  assert.match(state, /^[A-Za-z0-9_-]{8,128}$/) // NativeAuth.valid_state?
  assert.match(challenge, /^[A-Za-z0-9_-]{43}$/) // NativeAuth.valid_challenge?
  assert.equal(challenge, crypto.createHash('sha256').update(verifier).digest('base64url'))
})

test('createPkce: every call is different', () => {
  const a = createPkce()
  const b = createPkce()
  assert.notEqual(a.verifier, b.verifier)
  assert.notEqual(a.state, b.state)
})

test('buildAuthUrl points at the server start endpoint with port, state and challenge', () => {
  const url = new URL(buildAuthUrl('https://www.dissonance.com.br', { port: 53123, state: 'st_ate-1234', challenge: 'c'.repeat(43) }))
  assert.equal(url.origin, 'https://www.dissonance.com.br')
  assert.equal(url.pathname, '/auth/desktop/google')
  assert.equal(url.searchParams.get('port'), '53123')
  assert.equal(url.searchParams.get('state'), 'st_ate-1234')
  assert.equal(url.searchParams.get('code_challenge'), 'c'.repeat(43))
})

test('parseCallback accepts the code when the state matches', () => {
  assert.deepEqual(parseCallback('/callback?code=abc_DEF-1&state=st-1', 'st-1'), { ok: true, code: 'abc_DEF-1' })
})

test('parseCallback rejects a wrong, missing or differently sized state', () => {
  for (const url of ['/callback?code=abc&state=other', '/callback?code=abc', '/callback?code=abc&state=', '/callback?code=abc&state=st-12']) {
    assert.deepEqual(parseCallback(url, 'st-1'), { ok: false, reason: 'state' }, url)
  }
})

test('parseCallback ignores every other path (favicon, probes)', () => {
  for (const url of ['/', '/favicon.ico', '/callback/extra', '/CALLBACK', '//evil.com/callback?code=a&state=st-1']) {
    assert.deepEqual(parseCallback(url, 'st-1'), { ok: false, reason: 'not-found' }, url)
  }
})

test('parseCallback reports a server/Google error only after the state is verified', () => {
  assert.deepEqual(parseCallback('/callback?error=access_denied&state=st-1', 'st-1'), { ok: false, reason: 'denied' })
  assert.deepEqual(parseCallback('/callback?error=x&state=forged', 'st-1'), { ok: false, reason: 'state' })
})

test('parseCallback needs a sane code', () => {
  assert.deepEqual(parseCallback('/callback?state=st-1', 'st-1'), { ok: false, reason: 'no-code' })
  assert.deepEqual(parseCallback(`/callback?code=${'a'.repeat(300)}&state=st-1`, 'st-1'), { ok: false, reason: 'no-code' })
})
