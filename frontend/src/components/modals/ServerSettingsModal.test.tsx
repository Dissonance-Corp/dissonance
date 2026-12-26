import { describe, it, expect, vi, beforeEach } from 'vitest'
import { render, screen, fireEvent, waitFor, within } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'
import { ServerSettingsModal } from './ServerSettingsModal'

const ALL = 2047
const MANAGE_INVITES = 4

const ROLES = [
  { id: 'owner', name: 'Owner', permissions: ALL, position: 0, isDefault: false, color: '#F1C40F', hoist: true },
  { id: 'admin', name: 'Admin', permissions: ALL - 1, position: 1, isDefault: false, color: '#E74C3C', hoist: true },
  { id: 'mod', name: 'Moderator', permissions: 16 | 32, position: 2, isDefault: false, color: null, hoist: true },
  { id: 'everyone', name: 'Member', permissions: 32 | 128 | 256, position: 3, isDefault: true, color: null, hoist: false },
]

const mocks = vi.hoisted(() => ({
  update: vi.fn(),
  transfer: vi.fn(),
  createRole: vi.fn(),
  updateRole: vi.fn(),
  setMemberRole: vi.fn(),
  removeMember: vi.fn(),
  messagesSearch: vi.fn(),
  currentUserId: 'u1',
  // The hosting plan: null where the instance has none (the default here).
  serverPlan: null as 'free' | 'legacy' | 'paid' | null,
  plan: undefined as unknown,
}))

vi.mock('@/hooks/usePlan', () => ({ usePlan: () => ({ data: mocks.plan, isLoading: false, isError: false }) }))
// The seats section of the Plan page has its own tests: nothing is sold here.
vi.mock('@/hooks/useBilling', () => ({
  useBilling: () => ({ data: null }),
  useStartCheckout: () => ({ isPending: false }),
  useCancelSubscription: () => ({ isPending: false }),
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
      name: 'Depressivos',
      description: null,
      iconUrl: 'https://cdn/icon.png',
      ownerId: 'u1',
      createdAt: '2018-10-05T12:00:00',
      welcomeChannelId: null,
      plan: mocks.serverPlan,
      roles: ROLES,
      categories: [],
      channels: [],
      members: [
        { userId: 'u1', displayName: 'Saulo', avatarUrl: null, role: { id: 'owner', name: 'Owner' }, roleIds: ['owner'], color: '#F1C40F', username: 'saulo', joinedAt: '2018-10-05T12:00:00', accountCreatedAt: '2016-01-01T00:00:00' },
        { userId: 'u2', displayName: 'Paulo', avatarUrl: null, role: { id: 'mod', name: 'Moderator' }, roleIds: ['mod'], color: null, username: 'paulog', joinedAt: '2025-01-01T00:00:00', accountCreatedAt: '2020-01-01T00:00:00' },
        { userId: 'u3', displayName: 'Raul', avatarUrl: null, role: { id: 'admin', name: 'Admin' }, roleIds: ['admin'], color: '#E74C3C', username: 'raul', joinedAt: '2026-10-01T00:00:00', accountCreatedAt: '2018-01-01T00:00:00' },
      ],
    },
  }),
  useInvites: () => ({ data: [{ code: 'abc123', uses: 2, maxUses: null, expiresAt: null, createdBy: 'u1' }] }),
  useDeleteInvite: () => ({ mutate: vi.fn() }),
  useDeleteServer: () => ({ mutateAsync: vi.fn() }),
  useTransferServer: () => ({ mutateAsync: mocks.transfer, isPending: false }),
  useUpdateServer: () => ({ mutateAsync: mocks.update, isPending: false }),
  useChannels: () => ({
    data: [
      {
        id: 'c',
        name: 'General',
        position: 0,
        channels: [
          { id: 'geral', name: 'geral', type: 'text', topic: null, position: 0, categoryId: 'c', isDefault: true },
          { id: 'entrada', name: 'entrada', type: 'text', topic: null, position: 1, categoryId: 'c', isDefault: false },
          { id: 'voz', name: 'Voz', type: 'voice', topic: null, position: 2, categoryId: 'c', isDefault: false },
        ],
      },
    ],
  }),
}))
vi.mock('@/hooks/useRoles', () => ({
  useRoles: () => ({
    isLoading: false,
    data: ROLES.map((r) => ({ ...r, memberCount: r.isDefault ? 3 : 1 })),
  }),
  useCreateRole: () => ({ mutateAsync: mocks.createRole, isPending: false }),
  useUpdateRole: () => ({ mutateAsync: mocks.updateRole, isPending: false }),
  useDeleteRole: () => ({ mutateAsync: vi.fn(), isPending: false }),
  useReorderRoles: () => ({ mutateAsync: vi.fn(), isPending: false }),
  useSetMemberRole: () => ({ mutateAsync: mocks.setMemberRole, isPending: false }),
}))
vi.mock('@/hooks/useAuth', () => ({ useAuth: () => ({ currentUser: { id: mocks.currentUserId } }) }))
vi.mock('@/hooks/useMemberOverview', () => ({
  useMemberOverview: () => ({
    isLoading: false,
    data: {
      messages: 24,
      links: 3,
      media: 1,
      permissions: 32,
      inviteCode: '8f5e8MSc',
      invitedBy: { id: 'u1', displayName: 'Saulo', avatarUrl: null },
    },
  }),
  useRemoveMember: () => ({ mutateAsync: mocks.removeMember, isPending: false }),
  useMemberMessages: (_serverId: string, _userId: string, search: string) => (mocks.messagesSearch(search), {
    isLoading: false,
    isError: false,
    hasNextPage: false,
    data: {
      pages: [
        [
          {
            id: 'm1',
            content: 'valeu guys',
            channelId: 'c1',
            channelName: 'geral',
            editedAt: '2026-09-19T00:39:00Z',
            insertedAt: '2026-09-19T00:38:00Z',
            attachments: [],
          },
        ],
      ],
    },
  }),
}))
vi.mock('@/hooks/useConversations', () => ({
  useCreateConversation: () => ({ mutateAsync: vi.fn(), isPending: false }),
}))
vi.mock('@/hooks/usePresence', () => ({ usePresence: () => ({ isUserOnline: (id: string) => id === 'u2' }) }))

function renderModal(props: { planOnly?: boolean } = {}) {
  return render(
    <MemoryRouter>
      <ServerSettingsModal open onClose={() => {}} serverId="s1" {...props} />
    </MemoryRouter>
  )
}

function openRoles() {
  fireEvent.click(screen.getByRole('button', { name: 'Cargos' }))
}

describe('ServerSettingsModal', () => {
  beforeEach(() => {
    mocks.serverPlan = null
    mocks.plan = undefined
    mocks.update.mockResolvedValue({})
    mocks.transfer.mockReset().mockResolvedValue({})
    mocks.createRole.mockResolvedValue({ id: 'new' })
    mocks.updateRole.mockResolvedValue({})
    mocks.setMemberRole.mockResolvedValue(undefined)
    mocks.currentUserId = 'u1'
  })

  it('opens on the server profile with the saved values and a preview card', () => {
    renderModal()

    expect(screen.getByRole('heading', { name: 'Perfil do servidor' })).toBeTruthy()
    expect((screen.getByLabelText('Nome') as HTMLInputElement).value).toBe('Depressivos')
    expect(screen.getByText('1 online')).toBeTruthy()
    expect(screen.getByText('3 membros')).toBeTruthy()
    expect(screen.getByText(/^Desde .*2018/)).toBeTruthy()
  })

  it('shows the save bar only after a change and saves name, description and icon', async () => {
    renderModal()
    expect(screen.queryByRole('button', { name: 'Salvar alterações' })).toBeNull()

    fireEvent.change(screen.getByLabelText('Nome'), { target: { value: 'Turma' } })
    fireEvent.change(screen.getByLabelText('Descrição'), { target: { value: 'Só os bons' } })
    fireEvent.click(screen.getByRole('button', { name: 'Remover o ícone' }))
    // The name is edited in the title itself; the icon falls back to the new initials.
    expect((screen.getByLabelText('Nome') as HTMLInputElement).value).toBe('Turma')
    expect(screen.getByText('T')).toBeTruthy()

    fireEvent.click(screen.getByRole('button', { name: 'Salvar alterações' }))
    await waitFor(() =>
      expect(mocks.update).toHaveBeenCalledWith({
        serverId: 's1',
        attrs: { name: 'Turma', description: 'Só os bons', icon_url: null },
      })
    )
  })

  it('saves the chosen cover gradient with the profile', async () => {
    renderModal()
    fireEvent.click(screen.getByRole('button', { name: 'Capa de #7667F5 para #35C98A' }))
    fireEvent.click(screen.getByRole('button', { name: 'Salvar alterações' }))
    await waitFor(() =>
      expect(mocks.update).toHaveBeenCalledWith({
        serverId: 's1',
        attrs: { name: 'Depressivos', description: '', icon_url: 'https://cdn/icon.png', banner_from: '#7667F5', banner_to: '#35C98A' },
      })
    )
  })

  describe('hosting plan (docs/hosting-plans.md)', () => {
    const free = {
      plan: 'free',
      seats: 0,
      limits: { members: 20, textChannels: 3, voiceChannels: 3, emojis: 10, stickers: 10, sounds: 10, customCover: false, clips: false },
      usage: { members: 3, textChannels: 2, voiceChannels: 1, emojis: 0, stickers: 0, sounds: 0 },
    }

    it('has no Plan section where the instance has no plans', () => {
      renderModal()
      expect(screen.queryByRole('button', { name: 'Plano' })).not.toBeInTheDocument()
      // And the cover can be chosen.
      expect(screen.getByRole('button', { name: 'Capa de #7667F5 para #35C98A' })).toBeVisible()
    })

    it('shows the plan and its usage in a section every member can open', () => {
      mocks.serverPlan = 'free'
      mocks.plan = free
      renderModal()

      fireEvent.click(screen.getAllByRole('button', { name: /^Plano/ })[0])

      expect(screen.getByRole('heading', { name: 'Plano' })).toBeInTheDocument()
      expect(screen.getByRole('progressbar', { name: 'Membros' })).toHaveAttribute('aria-valuetext', '3 de 20')
    })

    it('is the only section for a member who can change nothing in the settings', () => {
      mocks.serverPlan = 'free'
      mocks.plan = free
      renderModal({ planOnly: true })

      expect(screen.getByRole('heading', { name: 'Plano' })).toBeInTheDocument()
      expect(screen.getByRole('progressbar', { name: 'Membros' })).toBeInTheDocument()
      for (const section of ['Perfil do servidor', 'Membros', 'Cargos', 'Convites']) {
        expect(screen.queryByRole('button', { name: section })).not.toBeInTheDocument()
      }
    })

    it('says the cover is not part of the plan instead of offering its colours', () => {
      mocks.serverPlan = 'free'
      mocks.plan = free
      renderModal()

      expect(screen.getByText('As cores da capa não fazem parte do plano deste servidor')).toBeInTheDocument()
      expect(screen.getByText('Cor da capa').closest('[data-fixed-dark]')).toHaveClass('hidden')
    })

    it('keeps the cover colours on a plan that includes them', () => {
      mocks.serverPlan = 'paid'
      mocks.plan = { plan: 'paid', seats: 5, limits: { members: 5 }, usage: { members: 3 } }
      renderModal()

      expect(screen.queryByText('As cores da capa não fazem parte do plano deste servidor')).not.toBeInTheDocument()
      expect(screen.getByText('Cor da capa').closest('[data-fixed-dark]')).not.toHaveClass('hidden')
    })

    it('explains a save the plan refused', async () => {
      mocks.update.mockRejectedValueOnce(new Error('plan_limit:customCover'))
      renderModal()
      fireEvent.click(screen.getByRole('button', { name: 'Capa de #7667F5 para #35C98A' }))
      fireEvent.click(screen.getByRole('button', { name: 'Salvar alterações' }))

      const { useToastStore } = await import('@/stores/toastStore')
      await waitFor(() =>
        expect(useToastStore.getState().toasts.at(-1)).toMatchObject({
          description: 'Uma capa própria não faz parte do plano deste servidor.',
        })
      )
    })
  })

  it('opens the file picker when the preview icon is clicked', () => {
    renderModal()
    const picker = screen.getByLabelText('Escolher ícone do servidor') as HTMLInputElement
    const click = vi.spyOn(picker, 'click').mockImplementation(() => {})

    // The big icon itself is the way to change it.
    fireEvent.click(screen.getByRole('button', { name: 'Alterar o ícone do servidor' }))

    expect(click).toHaveBeenCalled()
  })

  it('discards changes with Redefinir', () => {
    renderModal()
    fireEvent.change(screen.getByLabelText('Nome'), { target: { value: 'Turma' } })
    fireEvent.click(screen.getByRole('button', { name: 'Redefinir' }))

    expect((screen.getByLabelText('Nome') as HTMLInputElement).value).toBe('Depressivos')
    expect(screen.queryByRole('button', { name: 'Salvar alterações' })).toBeNull()
  })

  it('switches to members and invites from the side menu', () => {
    renderModal()

    fireEvent.click(screen.getByRole('button', { name: 'Membros' }))
    expect(screen.getByText('Paulo')).toBeTruthy()
    expect(screen.getAllByText('Dono').length).toBeGreaterThan(0)

    fireEvent.click(screen.getByRole('button', { name: 'Convites' }))
    expect(screen.getByText('abc123')).toBeTruthy()
  })

  it('offers the danger zone (transfer and delete) only to the owner', () => {
    renderModal()
    fireEvent.click(screen.getByRole('button', { name: 'Zona de perigo' }))
    expect(screen.getByRole('button', { name: 'Excluir Depressivos' })).toBeTruthy()

    // Everyone but the owner can receive the server.
    const candidates = screen.getAllByTestId('transfer-candidate').map((b) => b.textContent)
    expect(candidates).toEqual(['PPaulopaulog', 'RRaulraul']) // initial, name, username
    expect((screen.getByRole('button', { name: 'Escolha o novo dono' }) as HTMLButtonElement).disabled).toBe(true)
  })

  it('asks "Tem certeza?" before transferring, and transfers only on yes', async () => {
    renderModal()
    fireEvent.click(screen.getByRole('button', { name: 'Zona de perigo' }))
    fireEvent.change(screen.getByLabelText('Buscar membro'), { target: { value: 'rau' } })
    fireEvent.click(screen.getByRole('radio', { name: /Raul/ }))

    // Cancel: nothing happens.
    fireEvent.click(screen.getByRole('button', { name: 'Transferir para Raul' }))
    const dialog = screen.getByRole('dialog', { name: 'Tem certeza?' })
    expect(within(dialog).getByText('Transferir Depressivos para Raul? Só Raul vai poder devolver o servidor.')).toBeTruthy()
    fireEvent.click(within(dialog).getByRole('button', { name: 'Cancelar' }))
    expect(screen.queryByRole('dialog', { name: 'Tem certeza?' })).toBeNull()
    expect(mocks.transfer).not.toHaveBeenCalled()

    // Yes: transferred.
    fireEvent.click(screen.getByRole('button', { name: 'Transferir para Raul' }))
    fireEvent.click(screen.getByRole('button', { name: 'Sim, transferir' }))
    await waitFor(() => expect(mocks.transfer).toHaveBeenCalledWith({ serverId: 's1', userId: 'u3' }))
  })

  it('hides deleting the server and the profile from members without those permissions', () => {
    mocks.currentUserId = 'u2'
    renderModal()
    expect(screen.queryByRole('button', { name: 'Zona de perigo' })).toBeNull()
    expect(screen.queryByRole('button', { name: 'Perfil do servidor' })).toBeNull()
    // Opens straight on the roles list, read-only.
    expect(screen.getByRole('heading', { name: 'Cargos' })).toBeTruthy()
    expect(screen.queryByRole('button', { name: 'Criar cargo' })).toBeNull()
  })

  describe('members table', () => {
    const names = () =>
      screen
        .getAllByRole('row')
        .slice(1) // header
        .map((r) => r.querySelector('td p span')?.textContent)

    function openMembers() {
      renderModal()
      fireEvent.click(screen.getByRole('button', { name: 'Membros' }))
    }

    it('lists members newest first, with relative dates and usernames', () => {
      openMembers()

      expect(screen.getByRole('columnheader', { name: /Membro desde/ })).toBeTruthy()
      expect(screen.getByRole('columnheader', { name: /Entrou no Dissonance/ })).toBeTruthy()
      expect(names()).toEqual(['Raul', 'Paulo', 'Saulo'])
      expect(screen.getByText('paulog')).toBeTruthy()
      expect(screen.getAllByText(/^(agora|\d+(min|h|d| mês| meses| ano| anos))$/).length).toBeGreaterThan(0)
      expect(screen.getByText(/^3 membros$/)).toBeTruthy()
    })

    it('sorts by the clicked date column and flips on a second click', () => {
      openMembers()

      fireEvent.click(screen.getByRole('button', { name: 'Ordenar por Entrou no Dissonance' }))
      expect(names()).toEqual(['Paulo', 'Raul', 'Saulo'])

      fireEvent.click(screen.getByRole('button', { name: 'Ordenar por Entrou no Dissonance' }))
      expect(names()).toEqual(['Saulo', 'Raul', 'Paulo'])
    })

    it('filters by name or username', () => {
      openMembers()

      fireEvent.change(screen.getByLabelText('Pesquisar membros'), { target: { value: 'PAULOG' } })
      expect(names()).toEqual(['Paulo'])
      expect(screen.getByText(/^1 membro$/)).toBeTruthy()

      fireEvent.change(screen.getByLabelText('Pesquisar membros'), { target: { value: 'ninguém' } })
      expect(screen.getByText('Nenhum membro encontrado.')).toBeTruthy()
    })

    it('lists and searches the member messages when the messages count is clicked', async () => {
      openMembers()
      const paulo = screen.getByText('Paulo').closest('tr') as HTMLElement
      fireEvent.click(within(paulo).getByRole('button', { name: 'Visualização de moderador de Paulo' }))
      fireEvent.click(screen.getByRole('button', { name: /Mensagens/ }))

      const dialog = screen.getByRole('dialog', { name: 'Mensagens enviadas' })
      expect(within(dialog).getByText('geral')).toBeTruthy()
      expect(within(dialog).getByText('valeu guys')).toBeTruthy()
      expect(within(dialog).getByText('(editado)')).toBeTruthy()

      fireEvent.change(within(dialog).getByLabelText('Buscar nas mensagens'), { target: { value: '  valeu ' } })
      await waitFor(() => expect(mocks.messagesSearch).toHaveBeenLastCalledWith('valeu'))

      fireEvent.click(within(dialog).getByRole('button', { name: 'Voltar' }))
      expect(screen.getByRole('dialog', { name: 'Visualização de moderador' })).toBeTruthy()
    })

    it('kicks a member from the moderator view after confirming', async () => {
      openMembers()
      const paulo = screen.getByText('Paulo').closest('tr') as HTMLElement
      fireEvent.click(within(paulo).getByRole('button', { name: 'Visualização de moderador de Paulo' }))
      fireEvent.click(screen.getByRole('button', { name: 'Expulsar do servidor' }))
      fireEvent.click(screen.getByRole('button', { name: 'Expulsar' }))
      await waitFor(() => expect(mocks.removeMember).toHaveBeenCalledWith({ serverId: 's1', userId: 'u2', ban: false }))
    })

    it('opens the moderator view with activity and the invite used, without permissions', () => {
      openMembers()
      const paulo = screen.getByText('Paulo').closest('tr') as HTMLElement
      fireEvent.click(within(paulo).getByRole('button', { name: 'Visualização de moderador de Paulo' }))

      const dialog = screen.getByRole('dialog', { name: 'Visualização de moderador' })
      expect(within(dialog).getByText('24')).toBeTruthy()
      expect(within(dialog).getByText('8f5e8MSc')).toBeTruthy()
      expect(within(dialog).getByText('Saulo')).toBeTruthy()
      expect(within(dialog).queryByText('Permissões')).toBeNull()
    })

    it('hides the moderator view from members without the permission', () => {
      mocks.currentUserId = 'u2'
      renderModal()
      fireEvent.click(screen.getByRole('button', { name: 'Membros' }))
      expect(screen.queryByRole('button', { name: /Visualização de moderador/ })).toBeNull()
    })
  })

  describe('welcome channel', () => {
    function openPicker() {
      fireEvent.click(screen.getByRole('button', { name: 'Boas-vindas' }))
      const trigger = screen.getByRole('button', { name: 'Canal de boas-vindas' })
      fireEvent.keyDown(trigger, { key: 'ArrowDown' })
      return trigger
    }

    it('shows geral as the default and lists only text channels', async () => {
      renderModal()
      const trigger = openPicker()

      expect(trigger.textContent).toContain('geral')
      const options = await screen.findAllByRole('menuitemradio')
      expect(options.map((o) => o.textContent)).toEqual(['geralPadrão', 'entrada'])
      expect(options[0].getAttribute('aria-checked')).toBe('true')
    })

    it('saves the chosen channel, and stores null when going back to geral', async () => {
      renderModal()
      openPicker()
      fireEvent.click(await screen.findByRole('menuitemradio', { name: 'entrada' }))
      await waitFor(() =>
        expect(mocks.update).toHaveBeenCalledWith({ serverId: 's1', attrs: { welcome_channel_id: 'entrada' } })
      )

      fireEvent.keyDown(screen.getByRole('button', { name: 'Canal de boas-vindas' }), { key: 'ArrowDown' })
      fireEvent.click(await screen.findByRole('menuitemradio', { name: /geral/ }))
      await waitFor(() =>
        expect(mocks.update).toHaveBeenLastCalledWith({ serverId: 's1', attrs: { welcome_channel_id: null } })
      )
    })

    it('is hidden from members who cannot manage channels', () => {
      mocks.currentUserId = 'u2'
      renderModal()
      expect(screen.queryByRole('button', { name: 'Boas-vindas' })).toBeNull()
    })
  })

  describe('roles', () => {
    it('lists the default permissions card and every role with its member count', () => {
      renderModal()
      openRoles()

      expect(screen.getByText('Permissões padrão')).toBeTruthy()
      expect(screen.getByText('Cargos – 3')).toBeTruthy()
      for (const name of ['Owner', 'Admin', 'Moderator']) expect(screen.getByRole('button', { name: `Editar ${name}` })).toBeTruthy()
    })

    it('creates a role and opens its editor', async () => {
      renderModal()
      openRoles()
      fireEvent.click(screen.getByRole('button', { name: 'Criar cargo' }))
      await waitFor(() => expect(mocks.createRole).toHaveBeenCalledWith({ serverId: 's1' }))
    })

    it('lets an admin edit only the roles below theirs', () => {
      mocks.currentUserId = 'u3'
      renderModal()
      openRoles()

      expect(screen.getByRole('button', { name: 'Ver Owner' })).toBeTruthy()
      expect(screen.getByRole('button', { name: 'Ver Admin' })).toBeTruthy()
      expect(screen.getByRole('button', { name: 'Editar Moderator' })).toBeTruthy()
    })

    it('saves permission changes made in the role editor', async () => {
      renderModal()
      openRoles()
      fireEvent.click(screen.getByRole('button', { name: 'Editar Moderator' }))
      fireEvent.click(screen.getByRole('tab', { name: 'Permissões' }))

      const toggle = screen.getByRole('switch', { name: 'Gerenciar convites' })
      expect(toggle.getAttribute('aria-checked')).toBe('false')
      fireEvent.click(toggle)
      fireEvent.click(screen.getByRole('button', { name: 'Salvar alterações' }))

      await waitFor(() =>
        expect(mocks.updateRole).toHaveBeenCalledWith({
          serverId: 's1',
          roleId: 'mod',
          attrs: { permissions: 16 | 32 | MANAGE_INVITES },
        })
      )
    })

    it('does not let anyone turn on a permission they lack', () => {
      mocks.currentUserId = 'u3' // Admin: everything except "Gerenciar servidor"
      renderModal()
      openRoles()
      fireEvent.click(screen.getByRole('button', { name: 'Editar Moderator' }))
      fireEvent.click(screen.getByRole('tab', { name: 'Permissões' }))

      expect((screen.getByRole('switch', { name: 'Gerenciar servidor' }) as HTMLButtonElement).disabled).toBe(true)
      expect((screen.getByRole('switch', { name: 'Gerenciar cargos' }) as HTMLButtonElement).disabled).toBe(false)
    })

    it('opens @everyone on its permissions only', () => {
      renderModal()
      openRoles()
      fireEvent.click(screen.getByText('Permissões padrão'))

      expect(screen.getAllByRole('tab').map((t) => t.textContent)).toEqual(['Permissões'])
      expect(screen.getByRole('switch', { name: 'Enviar mensagens' }).getAttribute('aria-checked')).toBe('true')
    })

    it('gives and takes roles from the members section', async () => {
      renderModal()
      fireEvent.click(screen.getByRole('button', { name: 'Membros' }))

      const paulo = screen.getByText('Paulo').closest('tr') as HTMLElement
      expect(within(paulo).getByText('Moderator')).toBeTruthy()
      fireEvent.click(within(paulo).getByRole('button', { name: 'Gerenciar cargos de Paulo' }))
      fireEvent.click(within(screen.getByRole('dialog', { name: 'Cargos' })).getByRole('checkbox', { name: 'Moderator' }))
      fireEvent.click(within(screen.getByRole('dialog', { name: 'Cargos' })).getByRole('button', { name: 'Concluído' }))
      await waitFor(() =>
        expect(mocks.setMemberRole).toHaveBeenCalledWith({ serverId: 's1', userId: 'u2', roleId: 'mod', add: false })
      )
    })
  })
})
