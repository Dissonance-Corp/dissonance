import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import i18n from '@/i18n'
import type { E2ee } from '@/e2ee/client'
import { groupedDigits } from '@/e2ee/dm'
import { startE2ee, stopE2ee } from '@/e2ee/session'
import { SafetyNumbers } from './SafetyNumbers'

const DIGITS = '267976662106546594302321019366852231780349824953459677631607'
const person = (id: string, displayName: string) => ({ id, displayName, avatarUrl: null, status: null })

let trust: Record<string, 'unverified' | 'verified' | 'changed'>
const client = {
  open: async () => ({ deviceId: 'd1' }),
  onUpdates: () => () => {},
  close() {},
  check: vi.fn(async () => []),
  safetyNumber: vi.fn(async (_conversation: string, user: string) => {
    if (user === 'carla') throw Object.assign(new Error('no devices'), { code: 'NotInGroup' })
    return { digits: DIGITS, scannable: new Uint8Array(62) }
  }),
  trust: vi.fn(async (_conversation: string, user: string) => trust[user] ?? 'unverified'),
  verify: vi.fn(async (_conversation: string, user: string) => void (trust[user] = 'verified')),
  unverify: vi.fn(async (user: string) => void (trust[user] = 'unverified')),
  // Bruno turned his backup on: his number comes from his account key.
  hasAccountKey: vi.fn(async (user: string) => user === 'bruno'),
}

beforeEach(async () => {
  trust = { bruno: 'unverified' }
  vi.clearAllMocks()
  startE2ee('ana', () => client as unknown as E2ee)
  await i18n.changeLanguage('en')
})

afterEach(() => stopE2ee())

describe('the safety numbers of a conversation', () => {
  it('reads the 60 digits in three lines of four groups', () => {
    expect(groupedDigits(DIGITS)).toEqual([
      '26797  66621  06546  59430',
      '23210  19366  85223  17803',
      '49824  95345  96776  31607',
    ])
  })

  it('shows each other person with their number and whether it was verified, and lets one say it matched', async () => {
    const others = [person('bruno', 'Bruno'), person('carla', 'Carla')]
    render(<SafetyNumbers conversationId="conv" others={others} open onClose={() => {}} />)
    const entries = await screen.findAllByTestId('safety-entry')
    expect(client.check).toHaveBeenCalledWith('conv')

    const bruno = within(entries[0])
    expect(bruno.getByText('Bruno')).toBeInTheDocument()
    expect(bruno.getByTestId('safety-digits')).toHaveAttribute('data-digits', DIGITS)
    expect(bruno.getByTestId('safety-trust')).toHaveTextContent('Not verified')
    expect(bruno.getByTestId('safety-covers')).toHaveTextContent("Covers all of Bruno's devices: it comes from their account key.")
    // Someone whose devices are not in the group yet has no number.
    expect(within(entries[1]).getByText(/No number yet/)).toBeInTheDocument()

    await userEvent.click(bruno.getByRole('button', { name: 'Mark as verified' }))
    await waitFor(() => expect(within(screen.getAllByTestId('safety-entry')[0]).getByTestId('safety-trust')).toHaveTextContent('Verified'))
    expect(client.verify).toHaveBeenCalledWith('conv', 'bruno')

    await userEvent.click(within(screen.getAllByTestId('safety-entry')[0]).getByRole('button', { name: 'Remove verification' }))
    await waitFor(() => expect(client.unverify).toHaveBeenCalledWith('bruno'))
  })

  it('says when the number changed since it was verified', async () => {
    trust = { bruno: 'changed' }
    render(<SafetyNumbers conversationId="conv" others={[person('bruno', 'Bruno')]} open onClose={() => {}} />)
    expect(await screen.findByTestId('safety-trust')).toHaveAttribute('data-trust', 'changed')
    expect(screen.getByTestId('safety-trust')).toHaveTextContent('Changed since you verified')
    expect(screen.getByRole('button', { name: 'Mark as verified' })).toBeInTheDocument()
  })

  it('asks nothing while it is closed', () => {
    render(<SafetyNumbers conversationId="conv" others={[person('bruno', 'Bruno')]} open={false} onClose={() => {}} />)
    expect(screen.queryByTestId('safety-numbers')).toBeNull()
    expect(client.safetyNumber).not.toHaveBeenCalled()
  })
})
