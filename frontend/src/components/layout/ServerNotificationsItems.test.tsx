import { beforeEach, describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import * as ContextMenu from '@radix-ui/react-context-menu'
import { ServerNotificationsItems } from './ServerNotificationsItems'
import { defaultServerNotifications } from '@/lib/focus'
import { useFocusStore } from '@/stores/focusStore'

const muteServerFor = vi.fn().mockResolvedValue(true)
const unmuteServer = vi.fn().mockResolvedValue(true)
const updateServer = vi.fn().mockResolvedValue(true)

beforeEach(() => {
  vi.clearAllMocks()
  useFocusStore.setState({ servers: {}, muteServerFor, unmuteServer, updateServer })
})

function open() {
  render(
    <ContextMenu.Root>
      <ContextMenu.Trigger>servidor</ContextMenu.Trigger>
      <ContextMenu.Portal>
        <ContextMenu.Content>
          <ServerNotificationsItems serverId="s1" />
        </ContextMenu.Content>
      </ContextMenu.Portal>
    </ContextMenu.Root>,
  )
  fireEvent.contextMenu(screen.getByText('servidor'))
}

async function openSubmenu(name: RegExp) {
  const trigger = screen.getByRole('menuitem', { name })
  trigger.focus()
  await userEvent.keyboard('{ArrowRight}')
}

describe('ServerNotificationsItems', () => {
  it('silences the server for the chosen time', async () => {
    open()
    await openSubmenu(/Silenciar servidor/)
    fireEvent.click(await screen.findByRole('menuitem', { name: 'Por 15 minutos' }))
    expect(muteServerFor).toHaveBeenCalledWith('s1', 900_000)
  })

  it('a silenced server says for how long, and is turned back on', () => {
    const mutedUntil = new Date(Date.now() + 3 * 3_600_000).toISOString()
    useFocusStore.setState({ servers: { s1: { ...defaultServerNotifications('s1'), muted: true, mutedUntil } } })
    open()
    fireEvent.click(screen.getByRole('menuitem', { name: /Reativar servidor.*Silenciado por mais/ }))
    expect(unmuteServer).toHaveBeenCalledWith('s1')
  })

  it('chooses what it notifies of, keeping the menu open', async () => {
    useFocusStore.setState({ servers: { s1: { ...defaultServerNotifications('s1'), level: 'mentions' } } })
    open()
    await openSubmenu(/Config\. de notificação.*Só @menções/)
    expect((await screen.findByRole('menuitemradio', { name: 'Só @menções' })).getAttribute('aria-checked')).toBe('true')

    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Nada' }))
    expect(updateServer).toHaveBeenLastCalledWith('s1', { level: 'none' })
    fireEvent.click(screen.getByRole('menuitemcheckbox', { name: 'Silenciar @everyone e @here' }))
    expect(updateServer).toHaveBeenLastCalledWith('s1', { suppressEveryone: true })
    fireEvent.click(screen.getByRole('menuitemcheckbox', { name: 'Silenciar novos eventos' }))
    expect(updateServer).toHaveBeenLastCalledWith('s1', { muteEvents: true })

    const phone = screen.getByRole('menuitemcheckbox', { name: 'Notificar no celular' })
    expect(phone.getAttribute('aria-checked')).toBe('true')
    fireEvent.click(phone)
    expect(updateServer).toHaveBeenLastCalledWith('s1', { mobilePush: false })
  })
})
