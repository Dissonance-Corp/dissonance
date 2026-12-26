import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query'
import { apiFetch, type ServerRole } from '@/hooks/useServers'

export interface RoleWithCount extends ServerRole {
  /** Members holding the role; for the default role (@everyone), every member. */
  memberCount: number | null
}

export interface RoleAttrs {
  name?: string
  color?: string | null
  hoist?: boolean
  permissions?: number
}

const json = { 'Content-Type': 'application/json' }

export function useRoles(serverId: string | null, enabled = true) {
  return useQuery<RoleWithCount[]>({
    queryKey: ['roles', serverId],
    queryFn: () => apiFetch(`/api/servers/${serverId}/roles`),
    enabled: !!serverId && enabled,
  })
}

// Role changes also change member colors and permissions, which live in the server detail.
function useInvalidateRoles() {
  const qc = useQueryClient()
  return (serverId: string) => {
    qc.invalidateQueries({ queryKey: ['roles', serverId] })
    qc.invalidateQueries({ queryKey: ['server', serverId] })
    qc.invalidateQueries({ queryKey: ['memberOverview', serverId] })
  }
}

export function useCreateRole() {
  const invalidate = useInvalidateRoles()
  return useMutation({
    mutationFn: ({ serverId, attrs = {} }: { serverId: string; attrs?: RoleAttrs }) =>
      apiFetch<ServerRole>(`/api/servers/${serverId}/roles`, { method: 'POST', headers: json, body: JSON.stringify(attrs) }),
    onSuccess: (_data, { serverId }) => invalidate(serverId),
  })
}

export function useUpdateRole() {
  const invalidate = useInvalidateRoles()
  return useMutation({
    mutationFn: ({ serverId, roleId, attrs }: { serverId: string; roleId: string; attrs: RoleAttrs }) =>
      apiFetch<ServerRole>(`/api/servers/${serverId}/roles/${roleId}`, {
        method: 'PATCH',
        headers: json,
        body: JSON.stringify(attrs),
      }),
    onSuccess: (_data, { serverId }) => invalidate(serverId),
  })
}

export function useDeleteRole() {
  const invalidate = useInvalidateRoles()
  return useMutation({
    mutationFn: ({ serverId, roleId }: { serverId: string; roleId: string }) =>
      apiFetch(`/api/servers/${serverId}/roles/${roleId}`, { method: 'DELETE' }),
    onSuccess: (_data, { serverId }) => invalidate(serverId),
  })
}

export function useReorderRoles() {
  const invalidate = useInvalidateRoles()
  return useMutation({
    /** `roleIds`: every non-default role, top to bottom. */
    mutationFn: ({ serverId, roleIds }: { serverId: string; roleIds: string[] }) =>
      apiFetch(`/api/servers/${serverId}/roles/order`, { method: 'PUT', headers: json, body: JSON.stringify({ roleIds }) }),
    onSuccess: (_data, { serverId }) => invalidate(serverId),
  })
}

export function useSetMemberRole() {
  const invalidate = useInvalidateRoles()
  return useMutation({
    mutationFn: ({ serverId, userId, roleId, add }: { serverId: string; userId: string; roleId: string; add: boolean }) =>
      apiFetch(`/api/servers/${serverId}/members/${userId}/roles/${roleId}`, { method: add ? 'PUT' : 'DELETE' }),
    onSuccess: (_data, { serverId }) => invalidate(serverId),
  })
}
