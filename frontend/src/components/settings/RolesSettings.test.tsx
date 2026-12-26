import { describe, it, expect, vi, beforeEach } from 'vitest'
import { render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import type { RoleWithCount } from '@/hooks/useRoles'
import type { ServerDetail } from '@/hooks/useServers'
import type { RoleAccess } from '@/lib/roleAccess'
import { PERMISSIONS, ROLE_SUGGESTIONS } from '@/lib/permissions'

const createRole = vi.fn()
let roles: RoleWithCount[] = []
vi.mock('@/hooks/useRoles', () => ({
  useRoles: () => ({ data: roles, isLoading: false }),
  useCreateRole: () => ({ mutateAsync: createRole, isPending: false }),
  useUpdateRole: () => ({ mutateAsync: vi.fn(), isPending: false }),
  useDeleteRole: () => ({ mutateAsync: vi.fn(), isPending: false }),
  useReorderRoles: () => ({ mutateAsync: vi.fn(), isPending: false }),
  useSetMemberRole: () => ({ mutateAsync: vi.fn(), isPending: false }),
}))
vi.mock('@/hooks/useAuth', () => ({ useAuth: () => ({ currentUser: { id: 'dono' } }) }))

import { RolesSettings } from './RolesSettings'

const ALL = Object.values(PERMISSIONS).reduce((a, b) => a | b, 0)
const everyone: RoleWithCount = { id: 'r0', name: 'Member', permissions: 32, position: 0, isDefault: true, memberCount: 2 }
const owner: RoleAccess = { isOwner: true, isPlatformAdmin: false, canManageRoles: true, myPermissions: ALL, myTopPosition: -1 }
const server = { id: 's1' } as ServerDetail

function renderRoles(access: RoleAccess = owner) {
  render(<RolesSettings serverId="s1" server={server} access={access} />)
}

describe('RolesSettings · suggestions (R7)', () => {
  beforeEach(() => {
    createRole.mockReset().mockResolvedValue({ id: 'novo' })
    roles = [everyone]
  })

  it('a new server only has @everyone, and Admin and Moderador are offered', () => {
    renderRoles()
    expect(screen.getByText('Nenhum cargo criado ainda.')).toBeInTheDocument()
    const offered = screen.getAllByTestId('role-suggestion')
    expect(offered.map((li) => within(li).getAllByText(/./)[0].textContent)).toEqual(['Admin', 'Moderador'])
  })

  it('creates the suggested role with its permissions, in the viewer language', async () => {
    renderRoles()
    await userEvent.click(screen.getByRole('button', { name: 'Criar o cargo Moderador' }))
    const moderator = ROLE_SUGGESTIONS.find((s) => s.key === 'moderator')!
    expect(createRole).toHaveBeenCalledWith({
      serverId: 's1',
      attrs: { name: 'Moderador', color: moderator.color, hoist: true, permissions: moderator.permissions },
    })
  })

  it('the Admin suggestion never carries "manage server"', () => {
    const admin = ROLE_SUGGESTIONS.find((s) => s.key === 'admin')!
    expect(admin.permissions & PERMISSIONS.manageServer).toBe(0)
    expect(admin.permissions & PERMISSIONS.manageRoles).toBe(PERMISSIONS.manageRoles)
  })

  it('hides a suggestion the server already has, in English or translated', () => {
    roles = [
      { id: 'a', name: 'Admin', permissions: 0, position: 0, isDefault: false, memberCount: 1 },
      { id: 'm', name: 'moderador', permissions: 0, position: 1, isDefault: false, memberCount: 0 },
      everyone,
    ]
    renderRoles()
    expect(screen.queryByTestId('role-suggestion')).not.toBeInTheDocument()
    expect(screen.queryByText('Sugestões')).not.toBeInTheDocument()
  })

  it('only offers what I could grant, and nothing without "manage roles"', () => {
    const moderatorPerms = ROLE_SUGGESTIONS.find((s) => s.key === 'moderator')!.permissions
    renderRoles({ ...owner, isOwner: false, myPermissions: moderatorPerms | PERMISSIONS.manageRoles, myTopPosition: 0 })
    expect(screen.getAllByTestId('role-suggestion')).toHaveLength(1)
    expect(screen.getByText('Moderador')).toBeInTheDocument()
  })

  it('shows nothing to someone who cannot manage roles', () => {
    renderRoles({ ...owner, isOwner: false, canManageRoles: false, myPermissions: 32, myTopPosition: null })
    expect(screen.queryByTestId('role-suggestion')).not.toBeInTheDocument()
  })
})

describe('RolesSettings · @everyone (R8)', () => {
  beforeEach(() => {
    roles = [{ id: 'mod', name: 'Mods', permissions: 0, position: 0, isDefault: false, memberCount: 0 }, everyone]
  })

  async function openPermissions(name: string) {
    await userEvent.click(screen.getByRole('button', { name }))
    const tab = screen.queryByRole('tab', { name: 'Permissões' })
    if (tab) await userEvent.click(tab)
  }

  it('does not offer moderation permissions on @everyone', async () => {
    renderRoles()
    await openPermissions('Permissões padrão @everyone · vale para todos os membros do servidor')
    expect(screen.getByRole('switch', { name: 'Enviar mensagens' })).toBeInTheDocument()
    expect(screen.queryByRole('switch', { name: 'Apagar mensagens' })).not.toBeInTheDocument()
    expect(screen.getByText(/não ficam no @everyone/)).toBeInTheDocument()
  })

  it('still offers them on other roles', async () => {
    renderRoles()
    await openPermissions('Editar Mods')
    expect(screen.getByRole('switch', { name: 'Apagar mensagens' })).toBeInTheDocument()
  })
})
