'use strict'

// Texts of the startup update window. They come from the web app's catalog
// (frontend/src/i18n/catalog/dialogs.json, keys update.splash.*), shipped next to the
// app as an extra resource, so the three clients say the same thing in every language.
// No Electron imports: the caller passes the file and the locale, so it is unit-testable.
const fs = require('node:fs')

const LANGUAGES = ['pt-BR', 'en', 'es', 'de', 'zh-CN', 'ru', 'ja', 'ko', 'hi']
const KEYS = ['checking', 'downloading', 'installing', 'starting']

/** The catalog language closest to an OS locale ("pt-PT" → pt-BR, "zh-TW" → zh-CN); English otherwise. */
function pickLanguage(locale) {
  const wanted = String(locale || '').replace('_', '-').toLowerCase()
  const exact = LANGUAGES.find((lang) => lang.toLowerCase() === wanted)
  if (exact) return exact
  const base = wanted.split('-')[0]
  return LANGUAGES.find((lang) => lang.split('-')[0].toLowerCase() === base) || 'en'
}

/** { checking, downloading, installing, starting } in the locale's language, or null if the catalog can't be read. */
function loadSplashStrings(file, locale) {
  try {
    const catalog = JSON.parse(fs.readFileSync(file, 'utf8'))
    const lang = pickLanguage(locale)
    const strings = {}
    for (const key of KEYS) {
      const entry = catalog[`update.splash.${key}`]
      const text = entry && (entry[lang] || entry.en)
      if (typeof text !== 'string') return null
      strings[key] = text
    }
    return strings
  } catch {
    return null
  }
}

/** Fills the {name} placeholders of a catalog text. */
function format(template, values = {}) {
  return template.replace(/\{(\w+)\}/g, (match, name) => (name in values ? String(values[name]) : match))
}

module.exports = { LANGUAGES, pickLanguage, loadSplashStrings, format }
