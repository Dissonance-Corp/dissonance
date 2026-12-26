/**
 * The app's languages, each shown in its own name. "system" follows the
 * browser's language (the first supported one in `navigator.languages`).
 */

export const LANGUAGES = [
  { code: 'pt-BR', name: 'Português (Brasil)', english: 'Portuguese' },
  { code: 'en', name: 'English', english: 'English' },
  { code: 'es', name: 'Español', english: 'Spanish' },
  { code: 'de', name: 'Deutsch', english: 'German' },
  { code: 'zh-CN', name: '中文（简体）', english: 'Chinese (Simplified)' },
  { code: 'ru', name: 'Русский', english: 'Russian' },
  { code: 'ja', name: '日本語', english: 'Japanese' },
  { code: 'ko', name: '한국어', english: 'Korean' },
  { code: 'hi', name: 'हिन्दी', english: 'Hindi' },
] as const

export type LanguageCode = (typeof LANGUAGES)[number]['code']
export type LanguageChoice = LanguageCode | 'system'

export const STORAGE_KEY = 'dissonance-language'

/** The supported language closest to a BCP 47 tag ("pt-PT" → pt-BR, "zh-TW" → zh-CN), or null. */
export function matchLanguage(tag: string | null | undefined): LanguageCode | null {
  if (!tag) return null
  const lower = tag.toLowerCase()
  const exact = LANGUAGES.find((l) => l.code.toLowerCase() === lower)
  if (exact) return exact.code
  const base = lower.split('-')[0]
  const byBase = LANGUAGES.find((l) => l.code.toLowerCase().split('-')[0] === base)
  return byBase?.code ?? null
}

/** The language "system" means here: the first supported in the browser's list, else English. */
export function systemLanguage(tags: readonly string[] = typeof navigator === 'undefined' ? [] : navigator.languages ?? [navigator.language]): LanguageCode {
  for (const tag of tags) {
    const m = matchLanguage(tag)
    if (m) return m
  }
  return 'en'
}

export function storedChoice(): LanguageChoice {
  try {
    const v = localStorage.getItem(STORAGE_KEY)
    if (v === 'system') return 'system'
    return matchLanguage(v) ?? 'system'
  } catch {
    return 'system'
  }
}

export function resolveChoice(choice: LanguageChoice): LanguageCode {
  return choice === 'system' ? systemLanguage() : choice
}
