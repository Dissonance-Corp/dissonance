'use strict'

const test = require('node:test')
const assert = require('node:assert/strict')
const path = require('node:path')
const { LANGUAGES, pickLanguage, loadSplashStrings, format } = require('./splash-strings')

const CATALOG = path.join(__dirname, '..', 'frontend', 'src', 'i18n', 'catalog', 'dialogs.json')

test('picks the catalog language closest to the OS locale', () => {
  assert.equal(pickLanguage('pt-BR'), 'pt-BR')
  assert.equal(pickLanguage('pt-PT'), 'pt-BR')
  assert.equal(pickLanguage('en-GB'), 'en')
  assert.equal(pickLanguage('zh-TW'), 'zh-CN')
  assert.equal(pickLanguage('ko'), 'ko')
  assert.equal(pickLanguage('fr-FR'), 'en')
  assert.equal(pickLanguage(''), 'en')
})

test('the catalog has every startup text in every language', () => {
  for (const lang of LANGUAGES) {
    const strings = loadSplashStrings(CATALOG, lang)
    assert.ok(strings, lang)
    assert.match(strings.downloading, /\{percent\}/, lang)
    assert.match(strings.installing, /\{version\}/, lang)
  }
  assert.equal(loadSplashStrings(CATALOG, 'pt-BR').checking, 'Procurando atualizações…')
})

test('a missing catalog gives null (the window then shows no text)', () => {
  assert.equal(loadSplashStrings(path.join(__dirname, 'nope.json'), 'en'), null)
})

test('fills placeholders and leaves unknown ones', () => {
  assert.equal(format('Baixando… {percent}%', { percent: 42 }), 'Baixando… 42%')
  assert.equal(format('{a} {b}', { a: 1 }), '1 {b}')
})
