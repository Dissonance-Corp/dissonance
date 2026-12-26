/**
 * Two-factor sign-in (backend Dissonance.Accounts.TwoFactor): the settings calls
 * and the rules for what a person types — six digits from the authenticator app, or a
 * backup code (`xxxx-xxxx`).
 */

import { apiFetch } from '@/hooks/useServers'

export interface TwoFactorStatus {
  enabled: boolean
  backupCodesLeft: number
}

export interface TwoFactorSetup {
  /** Base32, for typing into the app by hand. */
  secret: string
  uri: string
  /** PNG data URL of the QR code. */
  qr: string
}

const post = <T>(path: string, body: object) =>
  apiFetch<T>(path, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) })

export const fetchTwoFactor = () => apiFetch<TwoFactorStatus>('/api/me/2fa')
export const startSetup = (password?: string) => post<TwoFactorSetup>('/api/me/2fa/setup', password ? { password } : {})
export const enableTwoFactor = (code: string) => post<{ backupCodes: string[] }>('/api/me/2fa/enable', { code })
export const disableTwoFactor = (code: string) => post<{ status: string }>('/api/me/2fa/disable', { code })
export const newBackupCodes = (code: string) => post<{ backupCodes: string[] }>('/api/me/2fa/backup-codes', { code })

/** What can be typed: digits, or a backup code's letters, digits and dash (lower case). */
export function cleanCode(input: string, allowBackup: boolean): string {
  if (!allowBackup) return input.replace(/\D/g, '').slice(0, 6)
  return input
    .toLowerCase()
    .replace(/[^a-z0-9-]/g, '')
    .slice(0, 9)
}

/** Six digits, or a whole backup code (the dash optional). */
export function codeComplete(code: string, allowBackup: boolean): boolean {
  if (/^\d{6}$/.test(code)) return true
  return allowBackup && /^[a-z0-9]{4}-?[a-z0-9]{4}$/.test(code)
}

/** The secret in groups of four, easier to type. */
export const groupSecret = (secret: string) => secret.replace(/(.{4})(?=.)/g, '$1 ')

/** The backup codes as a text file to keep. */
export function backupCodesFile(codes: string[], account: string): string {
  return [`Dissonance — ${account}`, '', ...codes, ''].join('\n')
}
