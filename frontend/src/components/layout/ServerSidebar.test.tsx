import { describe, it, expect, beforeEach, vi } from 'vitest'
import { render, screen } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'
import ServerSidebar from './ServerSidebar'
import { useMessagingStore } from '@/stores/messagingStore'
import { useVoiceStore } from '@/stores/voiceStore'
import type { UserPresenceInfo } from '@/stores/presenceStore'
import { useRailStore } from '@/stores/railStore'
import { fireEvent } from '@testing-library/react'

const state = vi.hoisted(() => ({
  online: {} as Record<string, unknown>,
  rail: null as unknown[] | null,
  save: (() => {}) as (items: unknown[]) => void,
  connections: [] as { domain: string; name: string | null; web: string }[],
  instance: { billing: false, trialDays: null } as { billing: boolean; trialDays: number | null },
  create: vi.fn(),
  conversations: [] as unknown[],
}))

vi.mock('@/hooks/useConversations', () => ({
  useConversations: () => ({ data: state.conversations }),
  useCreateConversation: () => ({ mutateAsync: vi.fn() }),
}))

vi.mock('@/hooks/useServers', () => ({
  useServers: () => ({
    data: [
      { id: 's1', name: 'Alpha', description: null, iconUrl: null, ownerId: 'o' },
      // A platform admin inside without being seen.
      { id: 's2', name: 'Beta', description: null, iconUrl: null, ownerId: 'o', hidden: true },
    ],
  }),
  useCreateServer: () => ({ mutateAsync: state.create, isPending: false }),
  useJoinServer: () => ({ mutateAsync: vi.fn(), isPending: false }),
}))
// What the instance offers (a trial for new servers, where hosting is charged).
vi.mock('@/hooks/useInstance', () => ({ useInstance: () => ({ data: state.instance }) }))
// The rail as the server keeps it; by default the servers in their order.
vi.mock('@/hooks/useRail', () => ({
  useRail: () => ({ items: state.rail ?? [{ server: 's1' }, { server: 's2' }], save: (items: unknown[]) => state.save(items) }),
}))
vi.mock('@/hooks/useAuth', () => ({ useAuth: () => ({ currentUser: { id: 'me' } }) }))
vi.mock('@/hooks/useFriends', () => ({ usePendingRequests: () => ({ data: { incoming: [] } }) }))
vi.mock('@/hooks/useFederation', () => ({
  useFederationConnections: () => ({ data: state.connections }),
  foreignInvite: () => null,
}))
vi.mock('@/hooks/useServerActivity', () => ({
  useServerActivity: () => ({
    data: {
      voiceChannels: [{ channelId: 'voice-1', serverId: 's1' }],
      unread: [],
    },
  }),
}))
vi.mock('@/hooks/usePresence', () => ({
  usePresence: () => ({ onlineUsers: state.online as Record<string, UserPresenceInfo>, getUserStatus: () => 'online' }),
  getStatusColor: () => 'green',
}))

function renderSidebar(selected: string | null = null) {
  return render(
    <MemoryRouter>
      <ServerSidebar selectedServerId={selected} />
    </MemoryRouter>
  )
}

describe('ServerSidebar direct messages', () => {
  const dm = (id: string, minute: number) => ({
    id,
    kind: 'direct',
    lastReceivedAt: `2026-11-24T10:0${minute}:00`,
    recipient: { id: `u-${id}`, displayName: `Pessoa ${id}`, avatarUrl: null, status: null },
  })

  it('shows the last four people who wrote, with their unread count, and opens the conversation', () => {
    state.conversations = [dm('a', 1), dm('b', 5), dm('c', 3), dm('d', 4), dm('e', 2)]
    useMessagingStore.setState({ unread: { b: 2 }, channelToServer: {} })
    renderSidebar()

    const tiles = screen.getAllByTestId('rail-dm')
    expect(tiles.map((b) => b.getAttribute('aria-label'))).toEqual(['Pessoa b', 'Pessoa d', 'Pessoa c', 'Pessoa e'])
    expect(tiles[0].contains(screen.getByTestId('rail-dm-unread'))).toBe(true)
    expect(screen.getByTestId('rail-dm-unread').textContent).toBe('2')

    fireEvent.click(tiles[1])
    expect(tiles[1].getAttribute('aria-current')).toBe('page')
    state.conversations = []
  })

  it('shows nothing there while nobody wrote', () => {
    renderSidebar()
    expect(screen.queryByTestId('rail-dms')).toBeNull()
  })
})

describe('ServerSidebar activity indicators', () => {
  beforeEach(() => {
    state.online = {}
    state.rail = null
    localStorage.removeItem('dissonance-rail-open-folders')
    useRailStore.setState({ open: {} })
    useMessagingStore.setState({ unread: {}, channelToServer: {} })
    useVoiceStore.setState({
      isConnected: false,
      isConnecting: false,
      activeServerId: null,
      isScreenSharing: false,
      isMuted: false,
      isDeafened: false,
    })
  })

  it('marks the server of our call with the green pill instead of the speaker badge', () => {
    state.online = { me: { userId: 'me', status: 'online', voiceChannelId: 'voice-1' } }
    useVoiceStore.setState({ isConnected: true, activeServerId: 's1' })
    renderSidebar('s1')

    expect(screen.getAllByTestId('server-my-call-indicator')).toHaveLength(1)
    expect(screen.queryByTestId('server-voice-indicator')).toBeNull()
    expect(screen.getByRole('button', { name: 'Alpha' }).contains(screen.getByTestId('server-call-indicator'))).toBe(true)
    expect(screen.getByRole('button', { name: 'Alpha' }).className).not.toContain('ring-2')
  })

  it('turns the pill red and shows the live badge while we share our screen', () => {
    useVoiceStore.setState({ isConnected: true, activeServerId: 's1', isScreenSharing: true })
    renderSidebar('s2')

    expect(screen.getByTestId('server-my-call-indicator').getAttribute('data-state')).toBe('live')
    // The AO VIVO tag replaces the square...
    expect(screen.queryByTestId('server-call-indicator')).toBeNull()
    const tag = screen.getByTestId('server-live-tag')
    expect(tag.textContent).toBe('AO VIVO')
    expect(screen.getByRole('button', { name: 'Alpha' }).contains(tag)).toBe(true)
    expect(screen.getByRole('button', { name: 'Alpha' }).title).toContain('você está ao vivo')
  })

  it('moves the unread count to a free top corner while live', () => {
    useMessagingStore.setState({ unread: { 'text-1': 5 }, channelToServer: { 'text-1': 's1' } })
    useVoiceStore.setState({ isConnected: true, activeServerId: 's1', isScreenSharing: true })
    const { unmount } = renderSidebar()
    expect(screen.getByTestId('server-unread-badge').className).toContain('-top-1 -right-1')
    unmount()

    useVoiceStore.setState({ isMuted: true })
    renderSidebar()
    expect(screen.getByTestId('server-unread-badge').className).toContain('-top-1 -left-1')
  })

  it('keeps the muted mic square next to the AO VIVO tag', () => {
    useVoiceStore.setState({ isConnected: true, activeServerId: 's1', isScreenSharing: true, isMuted: true })
    renderSidebar()

    expect(screen.getByTestId('server-live-tag')).toBeTruthy()
    const square = screen.getByTestId('server-call-indicator')
    expect(square.getAttribute('data-audio')).toBe('muted')
    expect(square.getAttribute('aria-label')).toBe('Você está ao vivo, microfone desligado')
  })

  it('pulses in dark grey while connecting or reconnecting, even if we are live', () => {
    useVoiceStore.setState({ isConnected: false, isConnecting: true, activeServerId: 's1' })
    const { unmount } = renderSidebar()

    expect(screen.getByTestId('server-my-call-indicator').getAttribute('data-state')).toBe('connecting')
    expect(screen.getByTestId('server-call-indicator').getAttribute('aria-label')).toBe('Conectando à sala de voz')
    unmount()

    useVoiceStore.setState({ isConnected: true, isConnecting: true, isScreenSharing: true })
    renderSidebar()
    expect(screen.getByTestId('server-call-indicator').getAttribute('data-state')).toBe('connecting')
  })

  it('shows the crossed mic, or the crossed headphones, on the square', () => {
    useVoiceStore.setState({ isConnected: true, activeServerId: 's1', isMuted: true })
    const { unmount } = renderSidebar()

    let square = screen.getByTestId('server-call-indicator')
    expect(square.getAttribute('data-audio')).toBe('muted')
    expect(square.getAttribute('aria-label')).toBe('Você está nesta sala de voz, microfone desligado')
    expect(square.className).toContain('bg-success')
    unmount()

    useVoiceStore.setState({ isDeafened: true })
    renderSidebar()
    square = screen.getByTestId('server-call-indicator')
    expect(square.getAttribute('data-audio')).toBe('deafened')
    expect(square.getAttribute('aria-label')).toBe('Você está nesta sala de voz, áudio desligado')
    expect(square.className).toContain('bg-success')
    // The pill keeps saying we are in the call.
    expect(screen.getByTestId('server-my-call-indicator').getAttribute('data-state')).toBe('voice')
  })

  it('shows nothing of our own when we are not in a call', () => {
    renderSidebar()

    expect(screen.queryByTestId('server-my-call-indicator')).toBeNull()
    expect(screen.queryByTestId('server-call-indicator')).toBeNull()
  })

  it('marks the servers I am in hidden (platform admin) with the eye', () => {
    renderSidebar()
    const eyes = screen.getAllByTestId('server-hidden-indicator')
    expect(eyes).toHaveLength(1)
    expect(screen.getByRole('button', { name: 'Beta' }).contains(eyes[0])).toBe(true)
  })

  it('shows no indicator when nobody is in a voice channel', () => {
    renderSidebar()
    expect(screen.queryByTestId('server-voice-indicator')).toBeNull()
  })

  it('shows the speaker icon only on the server that has someone in voice', () => {
    state.online = { u1: { userId: 'u1', status: 'online', voiceChannelId: 'voice-1' } }
    renderSidebar()

    const icons = screen.getAllByTestId('server-voice-indicator')
    expect(icons).toHaveLength(1)
    expect(screen.getByRole('button', { name: 'Alpha' }).contains(icons[0])).toBe(true)
    expect(screen.getByRole('button', { name: 'Beta' }).contains(icons[0])).toBe(false)
  })

  it('shows the unread badge of text channels on the right server', () => {
    useMessagingStore.setState({
      unread: { 'text-1': 3, 'text-2': 2 },
      channelToServer: { 'text-1': 's2', 'text-2': 's2' },
    })
    renderSidebar()

    expect(screen.getByRole('button', { name: 'Beta' }).textContent).toContain('5')
    expect(screen.getByRole('button', { name: 'Alpha' }).textContent).not.toMatch(/\d/)
  })

  it('keeps the badge visible on the server that is open (other channels still unread)', () => {
    useMessagingStore.setState({ unread: { 'text-1': 2 }, channelToServer: { 'text-1': 's2' } })
    renderSidebar('s2')

    expect(screen.getByRole('button', { name: 'Beta' }).textContent).toContain('2')
  })

  it('caps the badge at 99+', () => {
    useMessagingStore.setState({ unread: { 'text-1': 150 }, channelToServer: { 'text-1': 's1' } })
    renderSidebar()

    expect(screen.getByRole('button', { name: 'Alpha' }).textContent).toContain('99+')
  })
})

describe('ServerSidebar folders', () => {
  beforeEach(() => {
    state.online = {}
    state.rail = [{ folder: 'f1', name: 'Jogos', color: 2, servers: ['s1', 's2'] }]
    state.save = () => {}
    useRailStore.setState({ open: {} })
    useMessagingStore.setState({ unread: { c1: 2, c2: 3 }, channelToServer: { c1: 's1', c2: 's2' } })
  })

  it('a closed folder shows its servers in a grid and the sum of their unread', () => {
    renderSidebar()
    const folder = screen.getByRole('button', { name: 'Jogos' })
    expect(folder).toHaveAttribute('aria-expanded', 'false')
    expect(screen.getByTestId('rail-folder-grid').children).toHaveLength(2)
    expect(screen.getByTestId('rail-folder-unread').textContent).toBe('5')
    expect(screen.queryByRole('button', { name: 'Alpha' })).toBeNull()
  })

  it('opening it shows its servers, and it stays open on this device', () => {
    renderSidebar()
    fireEvent.click(screen.getByRole('button', { name: 'Jogos' }))
    expect(screen.getByRole('button', { name: 'Jogos' })).toHaveAttribute('aria-expanded', 'true')
    expect(screen.getByRole('button', { name: 'Alpha' })).toBeTruthy()
    expect(screen.getByRole('button', { name: 'Beta' })).toBeTruthy()
    expect(JSON.parse(localStorage.getItem('dissonance-rail-open-folders') ?? '[]')).toEqual(['f1'])
  })

  it('an unnamed folder is named after its servers', () => {
    state.rail = [{ folder: 'f1', name: null, color: null, servers: ['s1', 's2'] }]
    renderSidebar()
    expect(screen.getByRole('button', { name: 'Alpha, Beta' })).toBeTruthy()
  })

  it('dropping a server on another makes a folder of the two', () => {
    state.rail = [{ server: 's1' }, { server: 's2' }]
    const saved: unknown[][] = []
    state.save = (items) => saved.push(items)
    renderSidebar()
    const [alpha, beta] = screen.getAllByTestId('rail-server')
    const data = { setData: () => {}, effectAllowed: '', dropEffect: '' }
    beta.getBoundingClientRect = () => ({ top: 0, height: 48, bottom: 48, left: 0, right: 72, width: 72, x: 0, y: 0, toJSON: () => ({}) })
    fireEvent.dragStart(alpha, { dataTransfer: data })
    fireEvent.dragOver(beta, { dataTransfer: data, clientY: 24 })
    fireEvent.drop(beta, { dataTransfer: data, clientY: 24 })
    expect(saved).toHaveLength(1)
    expect(saved[0]).toEqual([{ folder: expect.any(String), name: null, color: null, servers: ['s2', 's1'] }])
  })
})

describe('ServerSidebar and other instances (docs/federation.md 7.4)', () => {
  beforeEach(() => {
    state.rail = null
    state.connections = []
    sessionStorage.clear()
  })

  it('lists the instances I visit, each opening through my home in a new tab', () => {
    state.connections = [{ domain: 'b.example', name: 'Casa B', web: 'https://b.example' }]
    renderSidebar()
    const link = screen.getByTestId('rail-other-instance')
    expect(link.getAttribute('href')).toBe('/app/federation/go?to=b.example')
    expect(link.getAttribute('target')).toBe('_blank')
    expect(link.getAttribute('rel')).toContain('noopener')
    expect(screen.getByTestId('rail-menu')).toBeTruthy()
  })

  it('in a guest tab: a way back home instead of the menu (DMs, calendar)', () => {
    sessionStorage.setItem(
      'dissonance.guest',
      JSON.stringify({ token: 't', expiresAt: '2030-01-01T00:00:00Z', userId: 'u', homeDomain: 'a.example', homeWeb: 'https://a.example' }),
    )
    renderSidebar()
    expect(screen.getByTestId('rail-guest-home').getAttribute('href')).toBe('https://a.example/app')
    expect(screen.queryByTestId('rail-menu')).toBeNull()
    sessionStorage.clear()
  })
})

describe('creating a server (docs/hosting-plans.md, the trial)', () => {
  beforeEach(() => {
    state.instance = { billing: false, trialDays: null }
    state.create.mockReset().mockResolvedValue({ id: 'new' })
  })

  function openCreate() {
    render(
      <MemoryRouter>
        <ServerSidebar selectedServerId={null} />
      </MemoryRouter>
    )
    fireEvent.click(screen.getByRole('button', { name: 'Adicionar um servidor' }))
    fireEvent.click(screen.getByText('Criar meu Servidor'))
    fireEvent.change(screen.getByPlaceholderText('Servidor Incrível'), { target: { value: 'Casa' } })
  }

  it('offers no trial where the instance has none, and sends nothing about it', async () => {
    openCreate()

    expect(screen.queryByRole('checkbox')).not.toBeInTheDocument()
    fireEvent.click(screen.getByRole('button', { name: 'Criar Servidor' }))
    await vi.waitFor(() => expect(state.create).toHaveBeenCalledWith({ name: 'Casa' }))
  })

  it('offers the trial ticked where the instance has one', async () => {
    state.instance = { billing: true, trialDays: 3 }
    openCreate()

    expect(screen.getByRole('checkbox', { name: /Começar com 3 dias de teste do plano pago/ })).toBeChecked()
    expect(screen.getByText('Nada é cobrado. Quando o teste acaba, o servidor fica no plano gratuito.')).toBeInTheDocument()

    fireEvent.click(screen.getByRole('button', { name: 'Criar Servidor' }))
    await vi.waitFor(() => expect(state.create).toHaveBeenCalledWith({ name: 'Casa', trial: true }))
  })

  it('lets the owner start on the free plan instead', async () => {
    state.instance = { billing: true, trialDays: 3 }
    openCreate()

    fireEvent.click(screen.getByRole('checkbox'))
    fireEvent.click(screen.getByRole('button', { name: 'Criar Servidor' }))
    await vi.waitFor(() => expect(state.create).toHaveBeenCalledWith({ name: 'Casa', trial: false }))
  })
})
