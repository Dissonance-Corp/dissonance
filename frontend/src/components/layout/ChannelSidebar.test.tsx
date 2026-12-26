import { describe, it, expect, vi, beforeEach } from 'vitest'
import { render, screen, within, fireEvent, act, waitFor } from '@testing-library/react'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import ChannelSidebar from './ChannelSidebar'
import { useVoiceStore } from '@/stores/voiceStore'

const channel = (id: string, name: string, type: 'text' | 'voice' | 'polls', isDefault = false) => ({
  id,
  name,
  type,
  topic: null,
  position: 0,
  categoryId: 'c1',
  isDefault,
})

const ALL_CHANNELS = [
  channel('t1', 'musica', 'text'),
  channel('g', 'geral', 'text', true),
  channel('v1', 'aaa', 'voice'),
]

const state = vi.hoisted(() => ({
  updateChannel: (() => Promise.resolve({})) as (args: unknown) => Promise<unknown>,
  channels: [] as unknown[],
  ownerId: 'u1',
  myPermissions: 0,
  online: {} as Record<string, unknown>,
  members: [] as unknown[],
  move: (() => Promise.resolve()) as (args: unknown) => Promise<unknown>,
  /** The server's hosting plan (null: the instance has none). */
  plan: null as string | null,
}))

vi.mock('@/hooks/useMemberOverview', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@/hooks/useMemberOverview')>()),
  moveMemberToVoice: (args: unknown) => state.move(args),
}))

// Assisted moderation's queries (its own tests cover them): nothing waiting.
vi.mock('@/hooks/useAutoMod', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@/hooks/useAutoMod')>()),
  useAutoModSettings: () => ({ data: undefined }),
}))

vi.mock('@/hooks/useServers', async (importOriginal) => ({
  memberPermissions: (await importOriginal<typeof import('@/hooks/useServers')>()).memberPermissions,
  useServerDetail: () => ({
    data: {
      id: 's1',
      name: 'Casa',
      ownerId: state.ownerId,
      plan: state.plan,
      roles: [{ id: 'r1', name: 'Membro', permissions: state.myPermissions, position: 0, isDefault: true }],
      members: [{ userId: 'u1', displayName: 'Eu', avatarUrl: null, role: { id: 'r1', name: 'Membro' } }, ...state.members],
    },
  }),
  useChannels: () => ({
    data: [{ id: 'c1', name: 'General', position: 0, channels: state.channels }],
  }),
  useCreateChannel: () => ({ mutateAsync: vi.fn(), isPending: false }),
  useDeleteChannel: () => ({ mutateAsync: vi.fn(), isPending: false }),
  useUpdateChannel: () => ({ mutateAsync: (args: unknown) => state.updateChannel(args), isPending: false }),
  useCreateInvite: () => ({ mutateAsync: vi.fn(), isPending: false }),
  useLeaveServer: () => ({ mutateAsync: vi.fn(), isPending: false }),
}))
vi.mock('@/hooks/useAuth', () => ({
  useAuth: () => ({ currentUser: { id: 'u1' }, isLoading: false }),
}))
vi.mock('@/hooks/useVoice', () => ({ useVoice: () => ({ joinVoice: vi.fn() }) }))
vi.mock('@/hooks/usePresence', () => ({ usePresence: () => ({ onlineUsers: state.online }) }))
// The settings themselves have their own tests: here, only how they were asked to open.
vi.mock('@/components/modals/ServerSettingsModal', () => ({
  ServerSettingsModal: ({ initialTab, planOnly }: { initialTab?: string; planOnly?: boolean }) => (
    <div data-testid="server-settings" data-tab={initialTab ?? ''} data-plan-only={String(!!planOnly)} />
  ),
}))
vi.mock('@/components/modals/InviteModal', () => ({ InviteModal: () => null }))

function renderSidebar() {
  return render(
    <MemoryRouter initialEntries={['/app/servers/s1']}>
      <Routes>
        <Route path="/app/servers/:serverId" element={<ChannelSidebar serverId="s1" />} />
      </Routes>
    </MemoryRouter>
  )
}

describe('ChannelSidebar', () => {
  beforeEach(() => {
    state.channels = ALL_CHANNELS
    state.ownerId = 'u1'
    state.myPermissions = 0
    state.online = {}
    state.members = []
    state.plan = null
    useVoiceStore.setState({
      activeChannelId: null,
      isConnected: false,
      isConnecting: false,
      participants: [],
    })
  })

  describe('people in a voice room', () => {
    const inRoom = (id: string, name: string, since: number) => ({
      userId: id,
      displayName: name,
      status: 'online',
      voiceChannelId: 'v1',
      voiceJoinedAt: since,
    })
    const voiceRow = () => screen.getByText('aaa').closest('[role="button"]')!.parentElement as HTMLElement

    beforeEach(() => {
      state.online = {
        a: inRoom('a', 'Ana', 1),
        b: inRoom('b', 'Beto', 2),
        c: inRoom('c', 'Carla', 3),
      }
    })

    it('lists them for someone outside the room', () => {
      renderSidebar()
      for (const name of ['Ana', 'Beto', 'Carla']) expect(within(voiceRow()).getByText(name)).toBeTruthy()
    })

    it('keeps them listed while I am connecting and LiveKit has nobody yet', () => {
      renderSidebar()
      act(() => {
        useVoiceStore.setState({ activeChannelId: 'v1', isConnecting: true, isConnected: false, participants: [] })
      })
      for (const name of ['Ana', 'Beto', 'Carla']) expect(within(voiceRow()).getByText(name)).toBeTruthy()
    })

    it('keeps them listed when LiveKit connects knowing only me', () => {
      state.online = { ...state.online, u1: inRoom('u1', 'Eu', 4) }
      renderSidebar()
      act(() => {
        useVoiceStore.setState({
          activeChannelId: 'v1',
          isConnecting: false,
          isConnected: true,
          participants: [
            {
              identity: 'u1',
              name: 'Eu',
              isLocal: true,
              isSpeaking: false,
              isMuted: false,
              isDeafened: false,
              isVideoEnabled: false,
              isScreenSharing: false,
            },
          ],
        })
      })
      for (const name of ['Ana', 'Beto', 'Carla', 'Eu']) expect(within(voiceRow()).getByText(name)).toBeTruthy()
    })

    it('keeps them listed through an automatic re-join (LiveKit emptied)', () => {
      renderSidebar()
      act(() => {
        useVoiceStore.setState({ activeChannelId: 'v1', isConnected: true, participants: [] })
      })
      act(() => {
        useVoiceStore.setState({ isConnected: false, isConnecting: true, participants: [] })
      })
      for (const name of ['Ana', 'Beto', 'Carla']) expect(within(voiceRow()).getByText(name)).toBeTruthy()
    })

    it('lists each person once even when LiveKit and presence both know them', () => {
      renderSidebar()
      act(() => {
        useVoiceStore.setState({
          activeChannelId: 'v1',
          isConnected: true,
          participants: ['a', 'b', 'c'].map((id) => ({
            identity: id,
            name: id,
            isLocal: false,
            isSpeaking: false,
            isMuted: false,
            isDeafened: false,
            isVideoEnabled: false,
            isScreenSharing: false,
          })),
        })
      })
      expect(within(voiceRow()).getAllByText(/^(Ana|Beto|Carla)$/)).toHaveLength(3)
    })

    it('removes only the person who left', () => {
      const { rerender } = renderSidebar()
      const { b: _b, ...rest } = state.online as Record<string, unknown>
      void _b
      state.online = rest
      rerender(
        <MemoryRouter initialEntries={['/app/servers/s1']}>
          <Routes>
            <Route path="/app/servers/:serverId" element={<ChannelSidebar serverId="s1" />} />
          </Routes>
        </MemoryRouter>
      )
      expect(within(voiceRow()).queryByText('Beto')).toBeNull()
      expect(within(voiceRow()).getByText('Ana')).toBeTruthy()
      expect(within(voiceRow()).getByText('Carla')).toBeTruthy()
    })

    it('switching voice channels isolates participants between rooms without bleeding or flicker during transition', () => {
      state.channels = [
        channel('t1', 'musica', 'text'),
        channel('g', 'geral', 'text', true),
        channel('v1', 'aaa', 'voice'),
        channel('v2', 'jogos', 'voice'),
      ]
      state.online = {
        a: inRoom('a', 'Ana', 1),
        b: inRoom('b', 'Beto', 2),
        c: inRoom('c', 'Carla', 3),
        d: { userId: 'd', displayName: 'Daniel', status: 'online', voiceChannelId: 'v2', voiceJoinedAt: 4 },
        e: { userId: 'e', displayName: 'Elena', status: 'online', voiceChannelId: 'v2', voiceJoinedAt: 5 },
      }

      // User was connected in v1 with LiveKit participants
      useVoiceStore.setState({
        activeChannelId: 'v1',
        isConnected: true,
        isConnecting: false,
        participants: ['a', 'b', 'c', 'u1'].map((id) => ({
          identity: id,
          name: id,
          isLocal: id === 'u1',
          isSpeaking: false,
          isMuted: false,
          isDeafened: false,
          isVideoEnabled: false,
          isScreenSharing: false,
        })),
      })

      renderSidebar()

      const v1Row = () => screen.getByText('aaa').closest('[role="button"]')!.parentElement as HTMLElement
      const v2Row = () => screen.getByText('jogos').closest('[role="button"]')!.parentElement as HTMLElement

      // Before transition: v1 has Ana, Beto, Carla, Eu; v2 has Daniel, Elena
      expect(within(v1Row()).getByText('Ana')).toBeTruthy()
      expect(within(v1Row()).getByText('Beto')).toBeTruthy()
      expect(within(v1Row()).getByText('Carla')).toBeTruthy()
      expect(within(v2Row()).getByText('Daniel')).toBeTruthy()
      expect(within(v2Row()).getByText('Elena')).toBeTruthy()
      expect(within(v2Row()).queryByText('Beto')).toBeNull()
      expect(within(v2Row()).queryByText('Carla')).toBeNull()

      // User initiates switch to v2: setConnecting is called
      act(() => {
        useVoiceStore.getState().setConnecting('v2', 's1', 'jogos')
      })

      // During transition: v2 must NOT show Ana, Beto or Carla
      expect(within(v1Row()).getByText('Ana')).toBeTruthy()
      expect(within(v1Row()).getByText('Beto')).toBeTruthy()
      expect(within(v1Row()).getByText('Carla')).toBeTruthy()
      expect(within(v2Row()).getByText('Daniel')).toBeTruthy()
      expect(within(v2Row()).getByText('Elena')).toBeTruthy()
      expect(within(v2Row()).queryByText('Ana')).toBeNull()
      expect(within(v2Row()).queryByText('Beto')).toBeNull()
      expect(within(v2Row()).queryByText('Carla')).toBeNull()

      // Connection to v2 succeeds
      act(() => {
        useVoiceStore.getState().setConnected()
        useVoiceStore.setState({
          participants: ['d', 'e', 'u1'].map((id) => ({
            identity: id,
            name: id,
            isLocal: id === 'u1',
            isSpeaking: false,
            isMuted: false,
            isDeafened: false,
            isVideoEnabled: false,
            isScreenSharing: false,
          })),
        })
      })

      expect(within(v1Row()).getByText('Ana')).toBeTruthy()
      expect(within(v1Row()).getByText('Beto')).toBeTruthy()
      expect(within(v1Row()).getByText('Carla')).toBeTruthy()
      expect(within(v2Row()).getByText('Daniel')).toBeTruthy()
      expect(within(v2Row()).getByText('Elena')).toBeTruthy()
      expect(within(v2Row()).queryByText('Beto')).toBeNull()
      expect(within(v2Row()).queryByText('Carla')).toBeNull()
    })
  })

  describe('the plan of the server in its menu (docs/hosting-plans.md)', () => {
    const openServerMenu = () => fireEvent.keyDown(screen.getByRole('button', { name: /^Casa/ }), { key: 'Enter' })
    const menuItems = () => screen.getAllByRole('menuitem').map((el) => el.textContent)

    it('is there for a member who can change nothing in the settings, and opens only the Plan', async () => {
      state.ownerId = 'someone-else'
      state.plan = 'free'
      renderSidebar()

      openServerMenu()
      expect(menuItems()).toContain('Plano')
      expect(menuItems()).not.toContain('Configurações do servidor')

      fireEvent.click(screen.getByRole('menuitem', { name: 'Plano' }))
      const settings = await screen.findByTestId('server-settings')
      expect(settings).toHaveAttribute('data-tab', 'plan')
      expect(settings).toHaveAttribute('data-plan-only', 'true')
    })

    it('opens the Plan among the other sections for whoever can open the settings', async () => {
      state.plan = 'paid'
      renderSidebar()

      openServerMenu()
      fireEvent.click(screen.getByRole('menuitem', { name: 'Plano' }))
      const settings = await screen.findByTestId('server-settings')
      expect(settings).toHaveAttribute('data-tab', 'plan')
      expect(settings).toHaveAttribute('data-plan-only', 'false')
    })

    it('is not there where the instance has no plans', () => {
      renderSidebar()

      openServerMenu()
      expect(menuItems()).not.toContain('Plano')
    })
  })

  it('lets a member whose role can manage channels create them', () => {
    state.ownerId = 'someone-else'
    state.myPermissions = 0b10
    renderSidebar()

    expect(screen.getByRole('button', { name: 'Criar canal de texto' })).toBeTruthy()
  })

  it('hides channel creation from members without that permission', () => {
    state.ownerId = 'someone-else'
    renderSidebar()

    expect(screen.queryByRole('button', { name: 'Criar canal de texto' })).toBeNull()
  })

  it('keeps the voice count visible, after the row actions', () => {
    state.online = { u2: { userId: 'u2', status: 'online', voiceChannelId: 'v1' } }
    renderSidebar()

    const voiceRow = screen.getByText('aaa').closest('[role="button"]') as HTMLElement
    const invite = within(voiceRow).getByTitle('Opções do canal')
    const count = within(voiceRow).getByText('1')
    expect(invite.compareDocumentPosition(count) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
    expect(count.className).not.toMatch(/group-hover:(invisible|hidden)/)
  })

  it('shows a long channel name in full: it wraps instead of ending in "..."', () => {
    const long = 'planejamento-das-raids-de-sexta-feira-a-noite-com-todo-o-guild'
    state.channels = [...ALL_CHANNELS, channel('t2', long, 'text')]
    renderSidebar()

    const name = screen.getByText(long)
    expect(name.textContent).toBe(long)
    expect(name.getAttribute('title')).toBe(long)
    expect(name.className).not.toMatch(/\btruncate\b|text-ellipsis/)
    expect(name.className).toMatch(/break-words/)
    // The row grows with the name, so the "..." menu button keeps its place beside it.
    const row = name.closest('[role="button"]') as HTMLElement
    expect(row.className).not.toMatch(/\bh-\d/)
  })

  it('pins geral above the sections and hides the category header', () => {
    renderSidebar()

    const names = screen.getAllByText(/^(geral|musica|aaa|Canais de texto|Canais de voz)$/).map((el) => el.textContent)
    expect(names).toEqual(['geral', 'Canais de texto', 'musica', 'Canais de voz', 'aaa'])
    expect(screen.queryByText('General')).toBeNull()
  })

  it('never offers to delete geral, but does for other channels', () => {
    renderSidebar()

    fireEvent.contextMenu(screen.getByText('geral'))
    expect(screen.getByRole('menuitem', { name: 'Editar canal' })).toBeTruthy()
    expect(screen.queryByRole('menuitem', { name: 'Excluir canal' })).toBeNull()
    fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Escape' })

    fireEvent.contextMenu(screen.getByText('musica'))
    expect(screen.getByRole('menuitem', { name: 'Excluir canal' })).toBeTruthy()
  })

  it('opens the same channel menu from the "⋯" button', () => {
    renderSidebar()

    const musicaRow = screen.getByText('musica').closest('[role="button"]') as HTMLElement
    fireEvent.keyDown(within(musicaRow).getByTitle('Opções do canal'), { key: 'Enter' })
    const items = screen.getAllByRole('menuitem').map((el) => el.textContent)
    expect(items).toEqual(['Editar canal', 'Convidar pessoas', 'Silenciar canal (modo foco)', 'Copiar link do canal', 'Excluir canal'])
  })

  it('keeps the "⋯" button shown while its menu is open, even without the pointer on the row', () => {
    renderSidebar()

    const musicaRow = screen.getByText('musica').closest('[role="button"]') as HTMLElement
    const button = within(musicaRow).getByTitle('Opções do canal')
    expect(button.parentElement?.className.split(' ')).toContain('hidden')

    fireEvent.keyDown(button, { key: 'Enter' })
    expect(button.parentElement?.className.split(' ')).not.toContain('hidden')
    expect(button.parentElement?.className.split(' ')).toContain('flex')
  })

  it('leaves editing out of the menu for members who cannot manage channels', () => {
    state.ownerId = 'someone-else'
    renderSidebar()

    fireEvent.contextMenu(screen.getByText('aaa'))
    const items = screen.getAllByRole('menuitem').map((el) => el.textContent)
    // A voice channel: its passphrase is for anyone (it stays in this browser).
    expect(items).toEqual(['Convidar pessoas', 'Copiar link do canal', 'Definir senha de criptografia…'])
  })

  it('renames a channel and sets its topic from "Editar canal"', async () => {
    const calls: unknown[] = []
    state.updateChannel = (args) => {
      calls.push(args)
      return Promise.resolve({})
    }
    renderSidebar()

    fireEvent.contextMenu(screen.getByText('aaa'))
    fireEvent.click(screen.getByRole('menuitem', { name: 'Editar canal' }))
    fireEvent.change(screen.getByTestId('edit-channel-name'), { target: { value: '  Sala do jogo ' } })
    fireEvent.change(screen.getByTestId('edit-channel-topic'), { target: { value: 'Só WoW depois das 21h' } })
    fireEvent.click(screen.getByRole('button', { name: 'Salvar' }))

    await waitFor(() => expect(screen.queryByTestId('edit-channel')).toBeNull())
    expect(calls).toEqual([{ serverId: 's1', channelId: 'v1', attrs: { name: 'Sala do jogo', topic: 'Só WoW depois das 21h' } }])
  })

  it('keeps the default channel name locked, but lets its topic change', async () => {
    const calls: unknown[] = []
    state.updateChannel = (args) => {
      calls.push(args)
      return Promise.resolve({})
    }
    renderSidebar()

    fireEvent.contextMenu(screen.getByText('geral'))
    fireEvent.click(screen.getByRole('menuitem', { name: 'Editar canal' }))
    expect((screen.getByTestId('edit-channel-name') as HTMLInputElement).disabled).toBe(true)
    expect(screen.getByText('O canal geral não muda de nome.')).toBeTruthy()
    expect(screen.queryByTestId('edit-channel-delete')).toBeNull()
    expect((screen.getByRole('button', { name: 'Salvar' }) as HTMLButtonElement).disabled).toBe(true)

    fireEvent.change(screen.getByTestId('edit-channel-topic'), { target: { value: 'Avisos' } })
    fireEvent.click(screen.getByRole('button', { name: 'Salvar' }))

    await waitFor(() => expect(calls).toEqual([{ serverId: 's1', channelId: 'g', attrs: { topic: 'Avisos' } }]))
  })

  it('lets the owner create channels from each section', () => {
    renderSidebar()

    expect(screen.getByRole('button', { name: 'Criar canal de texto' })).toBeTruthy()
    expect(screen.getByRole('button', { name: 'Criar canal de voz' })).toBeTruthy()
  })

  it('offers no collapse arrow for a section without channels', () => {
    state.channels = ALL_CHANNELS.filter((ch) => ch.id !== 't1')
    renderSidebar()

    expect(screen.getByRole('button', { name: 'Criar canal de texto' })).toBeTruthy()
    expect(screen.queryByRole('button', { name: 'Recolher canais de texto' })).toBeNull()
    expect(screen.getByRole('button', { name: 'Recolher canais de voz' })).toBeTruthy()
  })

  it('collapses a section with its arrow and keeps the arrow to reopen it', () => {
    renderSidebar()

    fireEvent.click(screen.getByRole('button', { name: 'Recolher canais de texto' }))
    expect(screen.queryByText('musica')).toBeNull()

    fireEvent.click(screen.getByRole('button', { name: 'Mostrar canais de texto' }))
    expect(screen.getByText('musica')).toBeTruthy()
  })

  describe('moving people between rooms by dragging them', () => {
    // jsdom has no DataTransfer; the drag handlers only need these.
    const dataTransfer = { setData: vi.fn(), effectAllowed: '', dropEffect: '' }
    const room = (name: string) => screen.getByText(name).closest('[data-testid="voice-drop-zone"]') as HTMLElement

    beforeEach(() => {
      state.channels = [...ALL_CHANNELS, channel('v2', 'bbb', 'voice')]
      state.members = [{ userId: 'a', displayName: 'Ana', avatarUrl: null, roleIds: [] }]
      state.online = { a: { userId: 'a', displayName: 'Ana', status: 'online', voiceChannelId: 'v1', voiceJoinedAt: 1 } }
      state.move = vi.fn(() => Promise.resolve())
    })

    it('whoever can move members drops someone on another room', async () => {
      renderSidebar()
      const ana = screen.getByTestId('voice-member-drag')
      expect(ana.getAttribute('draggable')).toBe('true')

      fireEvent.dragStart(ana, { dataTransfer })
      fireEvent.dragOver(room('bbb'), { dataTransfer })
      expect(room('bbb').getAttribute('data-drop-target')).toBe('true')
      fireEvent.drop(room('bbb'), { dataTransfer })

      await waitFor(() => expect(state.move).toHaveBeenCalledWith({ serverId: 's1', userId: 'a', channelId: 'v2' }))
      expect(room('bbb').getAttribute('data-drop-target')).toBeNull()
    })

    it('the room they are already in does not take them', () => {
      renderSidebar()
      fireEvent.dragStart(screen.getByTestId('voice-member-drag'), { dataTransfer })
      fireEvent.dragOver(room('aaa'), { dataTransfer })
      expect(room('aaa').getAttribute('data-drop-target')).toBeNull()
      fireEvent.drop(room('aaa'), { dataTransfer })
      expect(state.move).not.toHaveBeenCalled()
    })

    it('without "Mover membros" nobody can be dragged', () => {
      state.ownerId = 'someone-else'
      renderSidebar()
      expect(screen.getByTestId('voice-member-drag').getAttribute('draggable')).toBeNull()
    })
  })
})
