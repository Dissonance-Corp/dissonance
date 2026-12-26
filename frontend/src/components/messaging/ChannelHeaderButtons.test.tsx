import { describe, it, expect, vi, beforeEach } from 'vitest'
import { fireEvent, render, screen } from '@testing-library/react'
import { ChannelNotificationsButton, MembersToggleButton } from './ChannelHeaderButtons'
import { formatMuteLeft } from '@/lib/roomTime'
import { useFocusStore } from '@/stores/focusStore'
import { useUIStore } from '@/stores/uiStore'

describe('formatMuteLeft', () => {
  it('is short and rounds up', () => {
    expect(formatMuteLeft(20_000)).toBe('1min')
    expect(formatMuteLeft(14 * 60_000 + 1)).toBe('15min')
    expect(formatMuteLeft(62 * 60_000)).toBe('1h02')
    expect(formatMuteLeft(27 * 3_600_000)).toBe('1d 3h')
  })
})

describe('MembersToggleButton', () => {
  it('shows and hides the member list', () => {
    useUIStore.setState({ isMembersPanelCollapsed: false })
    render(<MembersToggleButton />)

    fireEvent.click(screen.getByRole('button', { name: 'Esconder lista de membros' }))
    expect(useUIStore.getState().isMembersPanelCollapsed).toBe(true)
    expect(screen.getByRole('button', { name: 'Mostrar lista de membros' })).toBeTruthy()
  })
})

describe('ChannelNotificationsButton', () => {
  beforeEach(() => {
    useFocusStore.setState({ muted: {}, mutedUntil: {}, levels: {} })
  })

  it('chooses to hear only @mentions, and the bell shows it', async () => {
    const setLevel = vi.fn(async (channelId: string, level: 'all' | 'mentions' | 'none') => {
      useFocusStore.setState({ levels: { [channelId]: level as 'mentions' } })
      return true
    })
    useFocusStore.setState({ setLevel })
    render(<ChannelNotificationsButton channelId="c1" channelName="geral" />)

    fireEvent.click(screen.getByRole('button', { name: 'Notificações do canal' }))
    expect(screen.getByRole('radio', { name: /Todas as mensagens/ }).getAttribute('aria-checked')).toBe('true')
    fireEvent.click(screen.getByRole('radio', { name: /Só @menções/ }))

    expect(setLevel).toHaveBeenCalledWith('c1', 'mentions')
    expect(await screen.findByRole('button', { name: 'Notificações: só @menções' })).toBeTruthy()
  })

  it('silences the channel for the chosen time', () => {
    const muteFor = vi.fn().mockResolvedValue(true)
    useFocusStore.setState({ muteFor })
    render(<ChannelNotificationsButton channelId="c1" channelName="geral" />)

    fireEvent.click(screen.getByRole('button', { name: 'Notificações do canal' }))
    fireEvent.click(screen.getByRole('button', { name: '1 hora' }))
    expect(muteFor).toHaveBeenCalledWith('c1', 3_600_000)
  })

  it('shows the time left and turns the channel back on', () => {
    const unmute = vi.fn().mockResolvedValue(true)
    useFocusStore.setState({ muted: { c1: 'x' }, mutedUntil: { c1: Date.now() + 62 * 60_000 }, unmute })
    render(<ChannelNotificationsButton channelId="c1" channelName="geral" />)

    const bell = screen.getByRole('button', { name: '#geral silenciado' })
    expect(bell.textContent).toContain('1h02')
    fireEvent.click(bell)
    fireEvent.click(screen.getByRole('button', { name: /Ativar agora/ }))
    expect(unmute).toHaveBeenCalledWith('c1')
  })
})
