import { describe, expect, it } from 'vitest'
import { matchLanguage, systemLanguage } from './languages'
import i18n from './index'
import { LANGUAGES } from './languages'

describe('matchLanguage', () => {
  it('maps browser tags to the closest supported language', () => {
    expect(matchLanguage('pt-BR')).toBe('pt-BR')
    expect(matchLanguage('pt-PT')).toBe('pt-BR')
    expect(matchLanguage('en-GB')).toBe('en')
    expect(matchLanguage('zh-TW')).toBe('zh-CN')
    expect(matchLanguage('ja-JP')).toBe('ja')
    expect(matchLanguage('fr-FR')).toBeNull()
  })

  it('uses the first supported language in the browser list, else English', () => {
    expect(systemLanguage(['fr-FR', 'de-AT', 'en-US'])).toBe('de')
    expect(systemLanguage(['fr-FR'])).toBe('en')
  })
})

describe('catalogs', () => {
  const files = import.meta.glob<Record<string, Record<string, string>>>('./catalog/*.json', { eager: true, import: 'default' })
  const placeholders = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort()

  // Plural keys (`key_one`, `key_other`…) need the forms each language uses:
  // Chinese, Japanese and Korean have one, Russian four, the rest two. `_zero`
  // is optional (Portuguese uses it for "0 pessoas").
  const PLURAL = /_(zero|one|few|many|other)$/
  const forms = (code: string) =>
    ['zh-CN', 'ja', 'ko'].includes(code) ? ['other'] : code === 'ru' ? ['one', 'few', 'many', 'other'] : ['one', 'other']

  it.each(Object.entries(files))('%s has every language, with the same placeholders', (_file, catalog) => {
    for (const [key, texts] of Object.entries(catalog)) {
      const plural = PLURAL.exec(key)
      const base = plural ? catalog[key.replace(PLURAL, '_other')]?.['pt-BR'] : texts['pt-BR']
      expect(base, `${key} has a Portuguese text`).toBeTruthy()
      for (const { code } of LANGUAGES) {
        if (plural && !forms(code).includes(plural[1])) {
          if (texts[code]) expect(placeholders(texts[code]), `${key} in ${code}`).toEqual(placeholders(base))
          continue
        }
        expect(texts[code], `${key} in ${code}`).toBeTruthy()
        expect(placeholders(texts[code]), `${key} in ${code}`).toEqual(placeholders(base))
      }
    }
  })

  it('plural keys have every form each language needs', () => {
    for (const catalog of Object.values(files)) {
      const bases = new Set(Object.keys(catalog).filter((k) => PLURAL.test(k)).map((k) => k.replace(PLURAL, '')))
      for (const base of bases) {
        for (const { code } of LANGUAGES) {
          for (const form of forms(code)) expect(catalog[`${base}_${form}`]?.[code], `${base}_${form} in ${code}`).toBeTruthy()
        }
      }
    }
  })

  it('picks plural forms by language', async () => {
    const n = (count: number) => i18n.t('serverSettings.membersCount', { count })
    await i18n.changeLanguage('pt-BR')
    expect([n(0), n(1), n(2)]).toEqual(['0 membros', '1 membro', '2 membros'])
    await i18n.changeLanguage('ru')
    expect([n(1), n(3), n(5), n(21)]).toEqual(['1 участник', '3 участника', '5 участников', '21 участник'])
    await i18n.changeLanguage('ja')
    expect(n(3)).toBe('3 人')
    await i18n.changeLanguage('pt-BR')
  })

  it('never defines a key in two files', () => {
    const seen = new Map<string, string>()
    for (const [file, catalog] of Object.entries(files)) {
      for (const key of Object.keys(catalog)) {
        expect(seen.get(key), key).toBeUndefined()
        seen.set(key, file)
      }
    }
  })

  it('fills single-brace placeholders and falls back to English', async () => {
    await i18n.changeLanguage('ja')
    expect(i18n.t('settings.tabs.language')).toBe('言語')
    await i18n.changeLanguage('en')
    expect(i18n.t('language.systemHint', { device: 'system', name: 'English' })).toBe("Follows your system's language — now: English")
    await i18n.changeLanguage('pt-BR')
  })
})
