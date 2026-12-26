/**
 * Blocking (backend Dissonance.Blocks). Who I blocked, and blocking or unblocking
 * someone (with the confirmation and toasts the person menu, the profile and Settings ›
 * Bloqueados share). A block ends the friendship, so the friend lists and DMs refresh too.
 */

import { useCallback, useMemo } from 'react'
import { useTranslation } from 'react-i18next'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { apiFetch } from '@/hooks/useServers'
import { translateApiError } from '@/lib/apiErrors'
import { toast } from '@/stores/toastStore'

export interface BlockedUser {
  userId: string
  displayName: string
  username: string | null
  avatarUrl: string | null
  blockedAt: string
}

export function useBlocks() {
  return useQuery<BlockedUser[]>({ queryKey: ['blocks'], queryFn: () => apiFetch('/api/me/blocks'), staleTime: 60_000 })
}

/** Ids I blocked (lower case), for hiding messages. */
export function useBlockedIds(): Set<string> {
  const { data } = useBlocks()
  return useMemo(() => new Set((data ?? []).map((b) => b.userId.toLowerCase())), [data])
}

export function useIsBlocked(userId: string | null | undefined): boolean {
  const ids = useBlockedIds()
  return !!userId && ids.has(userId.toLowerCase())
}

/** Block / unblock `userId` (`name` for the texts). Blocking asks first. */
export function useToggleBlock(userId: string, name: string) {
  const { t } = useTranslation()
  const qc = useQueryClient()
  const blocked = useIsBlocked(userId)
  const mutation = useMutation({
    mutationFn: (block: boolean) => apiFetch(`/api/users/${userId}/block`, { method: block ? 'POST' : 'DELETE' }),
    onSettled: () => {
      for (const key of ['blocks', 'friends', 'friend-requests', 'conversations']) qc.invalidateQueries({ queryKey: [key] })
    },
  })

  const toggle = useCallback(async () => {
    const block = !blocked
    if (block && !window.confirm(t('block.confirm', { name }))) return
    try {
      await mutation.mutateAsync(block)
      toast.success(t(block ? 'block.done' : 'block.undone', { name }))
    } catch (err) {
      toast.error(t(block ? 'block.failed' : 'block.unblockFailed'), translateApiError(err instanceof Error ? err.message : null, t('common.tryAgainSentence')))
    }
  }, [blocked, mutation, name, t])

  return { blocked, toggle, pending: mutation.isPending }
}
