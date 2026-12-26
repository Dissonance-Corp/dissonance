/**
 * The app's translations (i18next). The catalogs live in `./catalog/<area>.json`,
 * one file per area of the app, each key with its text in every language
 * (`{"key": {"pt-BR": "…", "en": "…", …}}`). The native desktop app reads
 * the same files. Placeholders are `{name}`. A missing text falls back to
 * English, then to Portuguese (the app's original language), so a
 * half-translated screen still reads.
 *
 * The language is the user's choice in Configurações → Idioma, kept in this
 * browser; "system" (the default) follows the browser's language.
 */

import i18n from 'i18next'
import { initReactI18next } from 'react-i18next'
import { resolveChoice, storedChoice, STORAGE_KEY, type LanguageChoice } from './languages'

type Texts = Record<string, string>

// One file per language, made from the catalogs at build time (`i18nBundles.ts`): the app
// loads the language in use and English (the fallback), not all nine (~800 KB).
const LOADERS: Record<string, () => Promise<{ default: Texts }>> = {
  'pt-BR': () => import('virtual:i18n/pt-BR'),
  en: () => import('virtual:i18n/en'),
  es: () => import('virtual:i18n/es'),
  de: () => import('virtual:i18n/de'),
  'zh-CN': () => import('virtual:i18n/zh-CN'),
  ru: () => import('virtual:i18n/ru'),
  ja: () => import('virtual:i18n/ja'),
  ko: () => import('virtual:i18n/ko'),
  hi: () => import('virtual:i18n/hi'),
}

const loading = new Map<string, Promise<void>>()

/** Makes a language's texts available (once); unknown codes do nothing. */
export function loadLanguage(code: string): Promise<void> {
  const load = LOADERS[code]
  if (!load) return Promise.resolve()
  let pending = loading.get(code)
  if (!pending) {
    pending = load().then((m) => {
      i18n.addResourceBundle(code, 'translation', m.default, true, true)
    })
    loading.set(code, pending)
  }
  return pending
}

const first = resolveChoice(storedChoice())

void i18n.use(initReactI18next).init({
  resources: {},
  lng: first,
  fallbackLng: { 'pt-BR': ['en'], default: ['en', 'pt-BR'] },
  // Keys are flat ("settings.tabs.voice"), placeholders single-braced.
  keySeparator: false,
  nsSeparator: false,
  interpolation: { escapeValue: false, prefix: '{', suffix: '}' }, // React escapes already
  returnNull: false,
  // The texts arrive with `loadLanguage`; until then there is nothing to wait for.
  partialBundledLanguages: true,
})

/** Resolves once the first language (and its fallback) is in: the app renders after it. */
export const i18nReady: Promise<void> = Promise.all([loadLanguage(first), loadLanguage(first === 'en' ? 'pt-BR' : 'en')]).then(() => {
  // Re-render anything that rendered keys before the texts arrived.
  void i18n.changeLanguage(first)
})

function syncDocument(lng: string) {
  if (typeof document !== 'undefined') document.documentElement.lang = lng
}
syncDocument(i18n.language)
i18n.on('languageChanged', syncDocument)

/** Saves the choice on this device and switches the app to it. */
export function chooseLanguage(choice: LanguageChoice) {
  try {
    localStorage.setItem(STORAGE_KEY, choice)
  } catch {
    // Private mode: it still applies for this session.
  }
  const lng = resolveChoice(choice)
  void loadLanguage(lng).then(() => i18n.changeLanguage(lng))
}

/** The locale for dates and numbers (`toLocaleDateString`…): the UI's language. */
export function dateLocale() {
  return i18n.language
}

export default i18n
