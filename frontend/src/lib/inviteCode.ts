/** Length of an account invite code without its dashes ("K7QH-M3XP-9TWD"). */
const CODE_LENGTH = 12
const GROUP = 4

/**
 * The input mask of the invite-code field: upper case, letters and digits only, in
 * groups of four joined by dashes, at most 12 characters. Pasting "k7qh m3xp 9twd" or
 * "K7QH-M3XP-9TWD" both end up as "K7QH-M3XP-9TWD". The dash appears only once a fifth
 * character is typed, so backspace never gets stuck on it.
 */
export function formatInviteCode(raw: string): string {
  const chars = raw.toUpperCase().replace(/[^A-Z0-9]/g, '').slice(0, CODE_LENGTH)
  const groups: string[] = []
  for (let i = 0; i < chars.length; i += GROUP) groups.push(chars.slice(i, i + GROUP))
  return groups.join('-')
}

/**
 * The code in a chat server's invite link (".../app/invite/aBcD_123"), or '' when `text` isn't
 * one. Unlike an account invite's, its case matters.
 */
export function serverInviteCode(text: string): string {
  return /\/app\/invite\/([\w-]{6,20})\/?$/.exec(text.trim())?.[1] ?? ''
}
