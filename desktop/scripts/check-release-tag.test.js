'use strict'

const test = require('node:test')
const assert = require('node:assert/strict')
const { checkReleaseTag } = require('./check-release-tag')

test('accepts a tag that matches the package version', () => {
  assert.deepEqual(checkReleaseTag('desktop-v1.2.3', '1.2.3'), { ok: true, version: '1.2.3' })
})

test('accepts the full ref form and pre-release versions', () => {
  assert.equal(checkReleaseTag('refs/tags/desktop-v1.0.0-beta.1', '1.0.0-beta.1').ok, true)
})

test('rejects a tag that differs from the package version, saying how to fix it', () => {
  const result = checkReleaseTag('desktop-v1.2.4', '1.2.3')
  assert.equal(result.ok, false)
  assert.match(result.reason, /1\.2\.4/)
  assert.match(result.reason, /1\.2\.3/)
  assert.match(result.reason, /npm version 1\.2\.4/)
})

test('rejects tags of other products and a missing tag', () => {
  assert.equal(checkReleaseTag('native-v1.2.3', '1.2.3').ok, false)
  assert.equal(checkReleaseTag('v1.2.3', '1.2.3').ok, false)
  assert.equal(checkReleaseTag('', '1.2.3').ok, false)
  assert.equal(checkReleaseTag(undefined, '1.2.3').ok, false)
})

test('rejects versions that are not MAJOR.MINOR.PATCH', () => {
  for (const bad of ['1.2', '1.2.3.4', 'v1.2.3', '01.2.3', '1.2.3+build', '1.2.x', '']) {
    assert.equal(checkReleaseTag(`desktop-v${bad}`, bad).ok, false, `"${bad}" should be rejected`)
  }
})

test('rejects an invalid package version even if the tag is the same', () => {
  assert.equal(checkReleaseTag('desktop-v1.2', '1.2').ok, false)
})
