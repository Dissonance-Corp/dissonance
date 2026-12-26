import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import i18n from '@/i18n'
import type { E2ee } from '@/e2ee/client'
import type { BackupStatus } from '@/e2ee/protocol'
import { sawEncrypted, startE2ee, stopE2ee, useE2eeStore } from '@/e2ee/session'
import { useToastStore } from '@/stores/toastStore'
import { BackupPrompts } from '@/components/e2ee/BackupDialogs'
import { BackupSettings } from './BackupSettings'

vi.mock('@/hooks/useAuth', () => ({ useAuth: () => ({ currentUser: { id: 'ana' } }) }))

const KEY = 'ABCD EFGH JKMN PQRS TVWX YZ01 2345 6789 ABCD EFGH JKMN PQRS TV00'

/** The account's backup as the engine would say, and what was asked of it. */
let state: BackupStatus['state'] = 'off'
const asked: string[] = []
const fakeClient = {
  open: async () => ({ deviceId: 'd1' }),
  onUpdates: () => () => {},
  close() {},
  backupStatus: async (): Promise<BackupStatus> => ({ state, records: state === 'on' ? 3 : 0, bytes: state === 'on' ? 2048 : 0, maxBytes: 104857600, pending: 0 }),
  enableBackup: async () => {
    asked.push('enable')
    state = 'on'
    return KEY
  },
  newRecoveryKey: async () => {
    asked.push('newKey')
    return KEY
  },
  disableBackup: async () => {
    asked.push('disable')
    state = 'off'
  },
  openBackup: async (typed: string) => {
    asked.push(`open ${typed}`)
    if (typed.replace(/\s/g, '').toUpperCase() !== KEY.replace(/\s/g, '')) throw Object.assign(new Error('no'), { code: 'WrongRecoveryKey' })
    state = 'on'
    return 3
  },
}

async function start(initial: BackupStatus['state']) {
  state = initial
  startE2ee('ana', () => fakeClient as unknown as E2ee)
  await waitFor(() => expect(useE2eeStore.getState().backup?.state).toBe(initial))
}

const toasts = () => useToastStore.getState().toasts.map((t) => t.title)

beforeEach(async () => {
  asked.length = 0
  localStorage.clear()
  useToastStore.setState({ toasts: [] })
  await i18n.changeLanguage('en')
})

afterEach(() => stopE2ee())

describe('the backup card in the settings', () => {
  it('turns the backup on and shows the recovery key until the person says they saved it', async () => {
    await start('off')
    render(<BackupSettings />)
    expect(screen.getByTestId('backup-settings')).toHaveAttribute('data-state', 'off')
    await userEvent.click(screen.getByTestId('backup-on'))

    expect(await screen.findByTestId('backup-key-text')).toHaveTextContent(KEY)
    const done = screen.getByRole('button', { name: 'Done' })
    expect(done).toBeDisabled()
    await userEvent.click(screen.getByTestId('backup-key-saved'))
    await userEvent.click(done)
    await waitFor(() => expect(screen.queryByTestId('backup-key')).toBeNull())
    await waitFor(() => expect(screen.getByTestId('backup-settings')).toHaveAttribute('data-state', 'on'))
    expect(screen.getByText(/On\. 2(\.0)? KB of 100(\.0)? MB used\./)).toBeInTheDocument()
    expect(asked).toEqual(['enable'])
  })

  it('makes a new recovery key, and turns the backup off after asking', async () => {
    await start('on')
    render(<BackupSettings />)
    await userEvent.click(await screen.findByTestId('backup-new-key'))
    expect(await screen.findByText('The previous key no longer works.')).toBeInTheDocument()
    await userEvent.click(screen.getByTestId('backup-key-saved'))
    await userEvent.click(screen.getByRole('button', { name: 'Done' }))

    await userEvent.click(screen.getByTestId('backup-off'))
    expect(screen.getByTestId('backup-off-confirm')).toBeInTheDocument()
    await userEvent.click(screen.getByTestId('backup-off-yes'))
    await waitFor(() => expect(screen.getByTestId('backup-settings')).toHaveAttribute('data-state', 'off'))
    expect(asked).toEqual(['newKey', 'disable'])
    expect(toasts()).toContain('Backup turned off.')
  })

  it('opens the account backup with the recovery key, and says when the key is wrong', async () => {
    await start('locked')
    render(<BackupSettings />)
    const input = await screen.findByTestId('backup-key-input')
    await userEvent.type(input, 'WRONG KEY')
    await userEvent.click(screen.getByTestId('backup-restore'))
    expect(await screen.findByRole('alert')).toHaveTextContent("This recovery key doesn't open the backup.")

    await userEvent.clear(input)
    await userEvent.type(input, KEY.toLowerCase())
    await userEvent.click(screen.getByTestId('backup-restore'))
    await waitFor(() => expect(screen.getByTestId('backup-settings')).toHaveAttribute('data-state', 'on'))
    expect(toasts()).toContain('Messages restored: 3.')
  })
})

describe('what the app asks by itself', () => {
  it('asks a browser of an account with a backup for the recovery key, once', async () => {
    await start('locked')
    const { unmount } = render(<BackupPrompts />)
    expect(await screen.findByTestId('backup-ask')).toBeInTheDocument()
    await userEvent.click(screen.getByRole('button', { name: 'Not now' }))
    await waitFor(() => expect(screen.queryByTestId('backup-ask')).toBeNull())
    unmount()
    // Another page of the same browser: not again.
    render(<BackupPrompts />)
    await new Promise((resolve) => setTimeout(resolve, 0))
    expect(screen.queryByTestId('backup-ask')).toBeNull()
  })

  it('offers the backup once an encrypted conversation was on screen, and shows the key when accepted', async () => {
    await start('off')
    render(<BackupPrompts />)
    expect(screen.queryByTestId('backup-offer')).toBeNull()
    sawEncrypted()
    await userEvent.click(await screen.findByTestId('backup-offer-on'))
    expect(await screen.findByTestId('backup-key-text')).toHaveTextContent(KEY)
    expect(screen.queryByTestId('backup-offer')).toBeNull()
    expect(localStorage.getItem('dissonance.e2ee.backup.offered:ana')).toBe('1')
  })
})
