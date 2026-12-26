import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import { MESSAGES, messageFor, pickLanguage } from '../receiver/js/messages.js'

describe('messages', () => {
  it('has the same keys in all 9 languages', () => {
    const langs = Object.keys(MESSAGES)
    assert.equal(langs.length, 9)
    const keys = Object.keys(MESSAGES.en).sort()
    for (const l of langs) assert.deepEqual(Object.keys(MESSAGES[l]).sort(), keys, l)
  })

  it('picks the closest language and falls back to English', () => {
    assert.equal(pickLanguage('pt-BR'), 'pt-BR')
    assert.equal(pickLanguage('pt'), 'pt-BR')
    assert.equal(pickLanguage('zh-Hans'), 'zh-CN')
    assert.equal(pickLanguage('fr'), 'en')
    assert.equal(pickLanguage(undefined), 'en')
    assert.equal(messageFor('de-AT', 'loading'), MESSAGES.de.loading)
  })
})
