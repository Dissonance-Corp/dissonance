import { describe, it, expect, beforeEach, vi } from 'vitest'
import { render, screen, fireEvent } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'
import { PersonContextMenu } from './PersonContextMenu'
import { useVoiceStore } from '@/stores/voiceStore'
import { useVoiceVolumeStore } from '@/stores/voiceVolumeStore'
import { usePresenceStore } from '@/stores/presenceStore'
import { PERMISSIONS } from '@/lib/permissions'

const state = vi.hoisted(() => ({
  me: 'me',
  friends: [] as { id: string }[],
  everyonePerms: 0,
  raulVoiceMuted: false,
  setVoiceMute: vi.fn(),
  disconnect: vi.fn(),
  move: vi.fn(),
}))

vi.mock('@/hooks/useMemberOverview', () => ({
  useSetVoiceMute: () => ({ mutateAsync: state.setVoiceMute, isPending: false }),
  useDisconnectFromVoice: () => ({ mutateAsync: state.disconnect, isPending: false }),
  useMoveToVoice: () => ({ mutateAsync: state.move, isPending: false }),
}))

vi.mock('@/hooks/useAuth', () => ({ useAuth: () => ({ currentUser: { id: state.me } }) }))
vi.mock('@/hooks/useFriends', () => ({
  useFriends: () => ({ data: state.friends }),
  useSendFriendRequest: () => ({ mutateAsync: vi.fn() }),
}))
vi.mock('@/hooks/useConversations', () => ({ useCreateConversation: () => ({ mutateAsync: vi.fn() }) }))
const blockState = vi.hoisted(() => ({ blocked: false, toggle: vi.fn() }))
vi.mock('@/hooks/useBlocks', () => ({
  useToggleBlock: () => ({ blocked: blockState.blocked, toggle: blockState.toggle, pending: false }),
}))
vi.mock('@/hooks/useServers', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@/hooks/useServers')>()),
  // Like the real hook: nothing without a server id.
  useServerDetail: (serverId: string | null) => ({
    data: serverId && {
      id: 's1',
      name: 'Servidor',
      ownerId: 'owner',
      channels: [
        { id: 'voz', name: 'Voz', type: 'voice' },
        { id: 'jogo', name: 'Jogatina', type: 'voice' },
        { id: 'geral', name: 'geral', type: 'text' },
      ],
      // The server sends a channel both here and inside its category.
      categories: [{ id: 'cat', name: 'Voz', channels: [{ id: 'jogo', name: 'Jogatina', type: 'voice' }] }],
      roles: [
        { id: 'mod', name: 'Mod', isDefault: false, position: 1, permissions: 0 },
        { id: 'everyone', name: '@everyone', isDefault: true, position: 99, permissions: state.everyonePerms },
      ],
      members: [
        // A role above Raul's, so the hierarchy lets me act on him.
        { userId: 'me', displayName: 'Eu', avatarUrl: null, role: null, roleIds: ['mod'] },
        { userId: 'raul', displayName: 'Raul', avatarUrl: null, role: null, roleIds: [], voiceMuted: state.raulVoiceMuted },
      ],
    },
  }),
}))

function openMenuOn(userId: string, serverId: string | null = 's1') {
  render(
    <MemoryRouter>
      <PersonContextMenu userId={userId} displayName="Raul" serverId={serverId}>
        <div>linha</div>
      </PersonContextMenu>
    </MemoryRouter>
  )
  fireEvent.contextMenu(screen.getByText('linha'))
}

beforeEach(() => {
  state.me = 'me'
  state.friends = []
  state.everyonePerms = 0
  state.raulVoiceMuted = false
  state.setVoiceMute.mockReset().mockResolvedValue(undefined)
  state.disconnect.mockReset().mockResolvedValue(undefined)
  usePresenceStore.setState({ onlineUsers: {} })
  useVoiceStore.setState({ participants: [] })
  useVoiceVolumeStore.setState({ volumes: {}, silenced: {} })
})

describe('PersonContextMenu', () => {
  it('offers profile, message and friend request to a regular member, without moderation', () => {
    openMenuOn('raul')

    expect(screen.getByRole('menuitem', { name: 'Ver perfil' })).toBeTruthy()
    expect(screen.getByRole('menuitem', { name: 'Mandar mensagem' })).toBeTruthy()
    expect(screen.getByRole('menuitem', { name: 'Adicionar amigo' })).toBeTruthy()
    expect(screen.queryByRole('menuitem', { name: 'Moderação' })).toBeNull()
    // Not in my call: no volume.
    expect(screen.queryByRole('slider')).toBeNull()
  })

  it('hides "Adicionar amigo" for friends and messaging for myself', () => {
    state.friends = [{ id: 'raul' }]
    openMenuOn('raul')
    expect(screen.queryByRole('menuitem', { name: 'Adicionar amigo' })).toBeNull()
  })

  it('offers to block someone else (or unblock), never myself', () => {
    blockState.toggle.mockReset()
    openMenuOn('raul')
    fireEvent.click(screen.getByRole('menuitem', { name: 'Bloquear' }))
    expect(blockState.toggle).toHaveBeenCalled()
  })

  it('says Desbloquear for someone already blocked', () => {
    blockState.blocked = true
    openMenuOn('raul')
    expect(screen.getByRole('menuitem', { name: 'Desbloquear' })).toBeTruthy()
    blockState.blocked = false
  })

  it('shows only profile and copy ID on myself', () => {
    openMenuOn('me')
    expect(screen.getByRole('menuitem', { name: 'Ver perfil' })).toBeTruthy()
    expect(screen.queryByRole('menuitem', { name: 'Mandar mensagem' })).toBeNull()
    expect(screen.queryByRole('menuitem', { name: 'Adicionar amigo' })).toBeNull()
    expect(screen.queryByRole('menuitem', { name: 'Bloquear' })).toBeNull()
  })

  it('gives whoever can manage members a "Moderação" submenu', () => {
    state.everyonePerms = PERMISSIONS.manageMembers
    openMenuOn('raul')
    expect(screen.getByRole('menuitem', { name: 'Moderação' })).toBeTruthy()
  })

  it('without a server there is no moderation, even for the owner', () => {
    state.me = 'owner'
    openMenuOn('raul', null)
    expect(screen.queryByRole('menuitem', { name: 'Moderação' })).toBeNull()
  })

  it('silences for everyone and disconnects from the call with the voice permissions only', async () => {
    state.everyonePerms = PERMISSIONS.muteMembers | PERMISSIONS.moveMembers
    usePresenceStore.setState({ onlineUsers: { raul: { voiceChannelId: 'voz' } as never } })
    openMenuOn('raul')
    fireEvent.click(screen.getByRole('menuitem', { name: 'Moderação' }))

    expect(await screen.findByRole('menuitem', { name: 'Desconectar da call' })).toBeTruthy()
    // Kick and ban need "Gerenciar membros".
    expect(screen.queryByRole('menuitem', { name: 'Expulsar' })).toBeNull()

    fireEvent.click(screen.getByRole('menuitem', { name: 'Silenciar para todos' }))
    expect(state.setVoiceMute).toHaveBeenCalledWith({ serverId: 's1', userId: 'raul', muted: true })
  })

  it('moves someone to another room of the server ("Mover para")', async () => {
    state.everyonePerms = PERMISSIONS.moveMembers
    usePresenceStore.setState({ onlineUsers: { raul: { voiceChannelId: 'voz' } as never } })
    openMenuOn('raul')
    fireEvent.click(screen.getByRole('menuitem', { name: 'Moderação' }))
    fireEvent.click(await screen.findByRole('menuitem', { name: 'Mover para' }))

    // Only the other voice rooms: not the one they are in, no text channels.
    expect(await screen.findAllByRole('menuitem', { name: 'Jogatina' })).toHaveLength(1)
    expect(screen.queryByRole('menuitem', { name: 'Voz' })).toBeNull()
    expect(screen.queryByRole('menuitem', { name: 'geral' })).toBeNull()

    fireEvent.click(screen.getByRole('menuitem', { name: 'Jogatina' }))
    expect(state.move).toHaveBeenCalledWith({ serverId: 's1', userId: 'raul', channelId: 'jogo' })
  })

  it('offers to lift the silence, and no disconnect while they are not in a call', async () => {
    state.everyonePerms = PERMISSIONS.muteMembers | PERMISSIONS.moveMembers
    state.raulVoiceMuted = true
    openMenuOn('raul')
    fireEvent.click(screen.getByRole('menuitem', { name: 'Moderação' }))

    expect(await screen.findByRole('menuitem', { name: 'Tirar silêncio' })).toBeTruthy()
    expect(screen.queryByRole('menuitem', { name: 'Desconectar da call' })).toBeNull()
    expect(screen.queryByRole('menuitem', { name: 'Mover para' })).toBeNull()
  })

  it('in my call: my volume for the person and "Silenciar para mim", kept per person', () => {
    useVoiceStore.setState({ isConnected: true, participants: [{ identity: 'raul', isLocal: false } as never] })
    openMenuOn('raul')

    expect(screen.getByRole('slider', { name: 'Volume de Raul para mim' })).toBeTruthy()
    fireEvent.click(screen.getByRole('menuitem', { name: 'Silenciar para mim' }))
    expect(useVoiceVolumeStore.getState().silenced.raul).toBe(true)
    // The menu stays open, now offering to undo it.
    expect(screen.getByRole('menuitem', { name: 'Voltar a ouvir' })).toBeTruthy()
  })
})
