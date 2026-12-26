import { beforeEach, describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { CreateEventModal } from './CreateEventModal'
import { useCalendarStore, type InvitablePerson, type InvitableServer } from '@/stores/calendarStore'
import type { CalendarEvent } from '@/lib/calendar'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, opts?: Record<string, unknown>) =>
      opts ? `${key}|${Object.entries(opts).map(([k, v]) => `${k}=${String(v)}`).join(',')}` : key,
  }),
}))

const people: InvitablePerson[] = [
  { id: 'dani', displayName: 'Dani', username: 'dani', avatarUrl: null, friend: true },
  { id: 'bruno', displayName: 'Bruno', username: 'bruno', avatarUrl: null, friend: false },
]

const created = { id: 'e1', title: 'Jogatina', startsAt: '2099-11-21T23:00:00.000Z' } as CalendarEvent

let create: ReturnType<typeof vi.fn>
let searchPeople: ReturnType<typeof vi.fn>
let invitableServers: ReturnType<typeof vi.fn>

beforeEach(() => {
  create = vi.fn(async () => ({ event: created }))
  searchPeople = vi.fn(async (q: string) => people.filter((p) => p.displayName!.toLowerCase().includes(q.toLowerCase())))
  invitableServers = vi.fn(async (): Promise<InvitableServer[]> => [])
  useCalendarStore.setState({ create, searchPeople, invitableServers } as never)
})

describe('CreateEventModal', () => {
  it('starts on the day picked at 20:00, and sends the invitees picked', async () => {
    const onCreated = vi.fn()
    render(<CreateEventModal open day="2099-11-21" onClose={() => {}} onCreated={onCreated} />)
    expect((screen.getByLabelText('calendar.form.date') as HTMLInputElement).value).toBe('2099-11-21')
    expect((screen.getByLabelText('calendar.form.time') as HTMLInputElement).value).toBe('20:00')

    await userEvent.type(screen.getByLabelText('calendar.form.title'), 'Jogatina')
    await userEvent.type(screen.getByLabelText('calendar.form.description'), 'Na Sala de voz')
    // Friends and server mates, found by name.
    await userEvent.click(await screen.findByRole('option', { name: /Dani/ }))
    await userEvent.type(screen.getByLabelText('calendar.form.search'), 'bru')
    await waitFor(() => expect(screen.queryByRole('option', { name: /Dani/ })).toBeNull())
    await userEvent.click(screen.getByRole('option', { name: /Bruno/ }))
    expect(screen.getByTestId('calendar-invited').textContent).toContain('Dani')

    await userEvent.click(screen.getByRole('button', { name: 'calendar.form.create' }))
    expect(create).toHaveBeenCalledWith({
      title: 'Jogatina',
      startsAt: new Date(2099, 10, 21, 20, 0).toISOString(),
      description: 'Na Sala de voz',
      invitees: ['dani', 'bruno'],
    })
    expect(onCreated).toHaveBeenCalledWith(created)
  })

  it('says what is missing, and what the server refused', async () => {
    render(<CreateEventModal open day="2099-11-21" onClose={() => {}} onCreated={() => {}} />)
    await userEvent.click(screen.getByRole('button', { name: 'calendar.form.create' }))
    expect(screen.getByRole('alert').textContent).toBe('calendar.form.needTitle')
    expect(create).not.toHaveBeenCalled()

    await userEvent.type(screen.getByLabelText('calendar.form.title'), 'Raid')
    fireEvent.change(screen.getByLabelText('calendar.form.date'), { target: { value: '2001-01-01' } })
    await userEvent.click(screen.getByRole('button', { name: 'calendar.form.create' }))
    expect(screen.getByRole('alert').textContent).toBe('calendar.form.needFuture')

    create.mockResolvedValueOnce({ problem: 'not_invitable' })
    fireEvent.change(screen.getByLabelText('calendar.form.date'), { target: { value: '2099-11-22' } })
    await userEvent.click(screen.getByRole('button', { name: 'calendar.form.create' }))
    expect((await screen.findByRole('alert')).textContent).toBe('calendar.form.notInvitable')
  })

  it('invites a whole server I manage, picked once (again: not anymore)', async () => {
    invitableServers.mockResolvedValue([{ id: 's1', name: 'Gaming Night', iconUrl: null, members: 12 }])
    render(<CreateEventModal open day="2099-11-21" onClose={() => {}} onCreated={() => {}} />)
    const server = await screen.findByRole('radio', { name: /Gaming Night/ })
    expect(server.textContent).toContain('calendar.form.serverMembers|n=12')
    await userEvent.click(server)
    expect(server.getAttribute('aria-checked')).toBe('true')
    await userEvent.type(screen.getByLabelText('calendar.form.title'), 'Raid')
    await userEvent.click(screen.getByRole('button', { name: 'calendar.form.create' }))
    expect(create).toHaveBeenLastCalledWith(expect.objectContaining({ title: 'Raid', invitees: [], server: 's1' }))

    await userEvent.click(server)
    expect(server.getAttribute('aria-checked')).toBe('false')
    await userEvent.click(screen.getByRole('button', { name: 'calendar.form.create' }))
    expect(create.mock.lastCall?.[0]).not.toHaveProperty('server')
  })

  it('shows no server section when I manage none', async () => {
    render(<CreateEventModal open day="2099-11-21" onClose={() => {}} onCreated={() => {}} />)
    await waitFor(() => expect(invitableServers).toHaveBeenCalled())
    expect(screen.queryByTestId('calendar-servers')).toBeNull()
  })
})
