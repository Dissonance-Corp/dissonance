/**
 * Configurações → Idioma: the app's language on this device. "System
 * language" (the default) follows the browser's; each language is listed in
 * its own name, with the English name under it.
 */

import { useState } from 'react'
import { Check, Languages } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { chooseLanguage } from '@/i18n'
import { LANGUAGES, storedChoice, systemLanguage, type LanguageChoice } from '@/i18n/languages'
import { SettingsBody, SettingsHeader, SETTINGS_CARD } from '@/components/settings/SettingsPage'

export function LanguageSettings() {
  const { t } = useTranslation()
  const [choice, setChoice] = useState<LanguageChoice>(storedChoice)
  const system = LANGUAGES.find((l) => l.code === systemLanguage())

  function pick(next: LanguageChoice) {
    setChoice(next)
    chooseLanguage(next)
  }

  const row = (active: boolean) =>
    `flex w-full items-center gap-3 rounded-lg px-3 py-2.5 text-left transition-colors cursor-pointer ${
      active ? 'bg-brand/15 ring-1 ring-inset ring-brand/60' : 'hover:bg-bg-primary'
    }`

  return (
    <>
      <SettingsHeader icon={Languages} color="#B9B1FF" title={t('settings.tabs.language')} subtitle={t('language.subtitle')} />
      <SettingsBody>
        <div className={`p-2 ${SETTINGS_CARD}`} role="radiogroup" aria-label={t('language.cardTitle')}>
          <button type="button" role="radio" aria-checked={choice === 'system'} onClick={() => pick('system')} className={row(choice === 'system')}>
            <span className="min-w-0 flex-1">
              <span className="block text-sm font-bold text-text-primary">{t('language.system')}</span>
              <span className="block text-xs text-text-muted">
                {t('language.systemHint', { device: t('language.deviceBrowser'), name: system?.name ?? 'English' })}
              </span>
            </span>
            {choice === 'system' && <Check size={16} className="shrink-0 text-text-brand" />}
          </button>
          <div className="my-1.5 h-px bg-line" />
          {LANGUAGES.map((l) => (
            <button
              key={l.code}
              type="button"
              role="radio"
              aria-checked={choice === l.code}
              lang={l.code}
              onClick={() => pick(l.code)}
              className={row(choice === l.code)}
            >
              <span className="min-w-0 flex-1">
                <span className="block text-sm font-bold text-text-primary">{l.name}</span>
                <span className="block text-xs text-text-muted">{l.english}</span>
              </span>
              {choice === l.code && <Check size={16} className="shrink-0 text-text-brand" />}
            </button>
          ))}
        </div>
        <p className="mt-3 px-1 text-xs leading-relaxed text-text-muted">{t('language.partial')}</p>
      </SettingsBody>
    </>
  )
}
