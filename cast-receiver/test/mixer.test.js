import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import { createMixer } from '../receiver/js/mixer.js'

function fakeTrack(sid) {
  return {
    sid,
    attached: [],
    detached: [],
    attach(el) {
      this.attached.push(el)
      return el
    },
    detach(el) {
      this.detached.push(el)
      return [el]
    },
  }
}

describe('mixer', () => {
  it('plays each track in its own audio element', () => {
    const made = []
    const mixer = createMixer({ createElement: () => (made.push({}), made[made.length - 1]) })
    const a = fakeTrack('a')
    const b = fakeTrack('b')
    mixer.add('a', a)
    mixer.add('b', b)

    assert.equal(made.length, 2)
    assert.deepEqual(a.attached, [made[0]])
    assert.deepEqual(b.attached, [made[1]])
  })

  it('removes a track by detaching its element, and ignores unknown keys', () => {
    const el = {}
    const mixer = createMixer({ createElement: () => el })
    const a = fakeTrack('a')
    mixer.add('a', a)
    mixer.remove('nope')
    assert.deepEqual(a.detached, [])
    mixer.remove('a')
    assert.deepEqual(a.detached, [el])
    mixer.remove('a')
    assert.equal(a.detached.length, 1)
  })

  it('adding again with the same key replaces the previous track', () => {
    const mixer = createMixer({ createElement: () => ({}) })
    const first = fakeTrack('a')
    const second = fakeTrack('a')
    mixer.add('a', first)
    mixer.add('a', second)
    assert.equal(first.detached.length, 1)
    assert.equal(second.detached.length, 0)
  })

  it('clear detaches everything', () => {
    const mixer = createMixer({ createElement: () => ({}) })
    const a = fakeTrack('a')
    const b = fakeTrack('b')
    mixer.add('a', a)
    mixer.add('b', b)
    mixer.clear()
    assert.equal(a.detached.length, 1)
    assert.equal(b.detached.length, 1)
  })
})
