import i18n, { dateLocale } from '@/i18n'

/** At most this many names in a reaction's tooltip; the rest are counted. */
export const MAX_NAMED = 15

/**
 * "Ana, Bruno e Carla", or "Ana, Bruno e mais 3" past `MAX_NAMED`, in the UI language.
 * `null` names (people who left) read as "someone".
 */
export function reactorList(names: (string | null)[]): string {
  const shown = names.slice(0, MAX_NAMED).map((n) => n ?? i18n.t('chat.someone'))
  const rest = names.length - shown.length
  if (rest > 0) shown.push(i18n.t('chat.moreReactors', { n: rest }))
  // Intl.ListFormat is in every browser the app supports, but not in this project's
  // TypeScript lib setting; declared here rather than widening it for one call.
  const ListFormat = (Intl as unknown as { ListFormat?: ListFormatCtor }).ListFormat
  try {
    if (ListFormat) return new ListFormat(dateLocale(), { style: 'long', type: 'conjunction' }).format(shown)
  } catch {
    // An unknown locale: fall through.
  }
  return shown.join(', ')
}

type ListFormatCtor = new (locale: string, options: { style: 'long'; type: 'conjunction' }) => { format(items: string[]): string }
