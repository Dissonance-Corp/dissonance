/**
 * Admin "Servidores" tab: find any server by its name or a channel's name, enter it
 * without being seen (no welcome, not in the member list), open it, and leave.
 * Staff (`canEnter` false) only find them: they have no power inside servers.
 */

import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useNavigate } from 'react-router-dom'
import { AudioLines, Crown, EyeOff, Hash, Loader2, LogIn, LogOut, Search, SquareArrowOutUpRight, Users } from 'lucide-react'
import { useAdminServers, useEnterServerHidden, useLeaveServerHidden, type AdminServer } from '@/hooks/useAdmin'
import { toast } from '@/stores/toastStore'
import { translateApiError, errorMessage } from '@/lib/apiErrors'

/** The text typed, settled for a moment (one request per pause, not per key). */
function useSettled(value: string, ms = 250) {
  const [settled, setSettled] = useState(value)
  useEffect(() => {
    const id = setTimeout(() => setSettled(value), ms)
    return () => clearTimeout(id)
  }, [value, ms])
  return settled
}

export function AdminServers({ canEnter = true }: { canEnter?: boolean }) {
  const { t } = useTranslation()
  const [query, setQuery] = useState('')
  const settled = useSettled(query.trim())
  const { data: servers = [], isLoading, isFetching } = useAdminServers(settled)

  return (
    <div className="space-y-4">
      <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
        <div className="min-w-0">
          <h2 className="text-xl font-bold text-text-primary">{t('admin.servers.title')}</h2>
          <p className="text-xs text-text-muted">{t('admin.servers.hint')}</p>
        </div>
        <div className="relative w-full sm:w-72 sm:shrink-0">
          <Search size={15} className="absolute left-3 top-2.5 text-text-muted" />
          <input
            id="admin-server-search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t('admin.servers.search')}
            className="w-full pl-9 pr-8 py-1.5 rounded bg-bg-primary text-sm text-text-primary outline-none border border-bg-primary focus:border-brand"
          />
          {isFetching && <Loader2 size={14} className="absolute right-3 top-2.5 animate-spin text-text-muted" />}
        </div>
      </div>

      {isLoading ? (
        <div className="flex justify-center py-10">
          <Loader2 size={20} className="animate-spin text-text-muted" />
        </div>
      ) : servers.length === 0 ? (
        <p className="py-10 text-center text-sm text-text-muted">{t('admin.servers.none')}</p>
      ) : (
        <ul className="space-y-2">
          {servers.map((s) => (
            <ServerRow key={s.id} server={s} query={settled} canEnter={canEnter} />
          ))}
        </ul>
      )}
    </div>
  )
}

function ServerRow({ server, query, canEnter }: { server: AdminServer; query: string; canEnter: boolean }) {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const enter = useEnterServerHidden()
  const leave = useLeaveServerHidden()
  const busy = enter.isPending || leave.isPending
  // Staff open only the servers they are a member of anyway.
  const canOpen = canEnter || server.inside === 'member'

  // With a search, the channels whose names match; without one, none (the server is enough).
  const needle = query.toLowerCase()
  const matching = needle ? server.channels.filter((c) => c.name.toLowerCase().includes(needle)) : []
  const firstText = server.channels.find((c) => c.isDefault) ?? server.channels.find((c) => c.type === 'text')

  async function open(channelId?: string) {
    try {
      if (!server.inside) {
        await enter.mutateAsync(server.id)
        toast.success(t('admin.servers.entered', { name: server.name }))
      }
      const target = channelId ?? firstText?.id
      navigate(target ? `/app/servers/${server.id}/channels/${target}` : `/app/servers/${server.id}`)
    } catch (err) {
      toast.error(t('admin.servers.enterFailed'), translateApiError(errorMessage(err), t('common.tryAgainSentence')))
    }
  }

  async function handleLeave() {
    try {
      await leave.mutateAsync(server.id)
      toast.success(t('admin.servers.left', { name: server.name }))
    } catch (err) {
      toast.error(t('admin.servers.leaveFailed'), translateApiError(errorMessage(err), t('common.tryAgainSentence')))
    }
  }

  return (
    <li className="rounded-lg border border-line bg-bg-secondary p-3" data-testid="admin-server">
      <div className="flex flex-wrap items-center gap-3">
        {server.iconUrl ? (
          <img src={server.iconUrl} alt="" className="h-10 w-10 shrink-0 rounded-[10px] object-cover" />
        ) : (
          <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-[10px] bg-brand text-sm font-bold text-white">
            {server.name[0]?.toUpperCase() ?? '?'}
          </div>
        )}

        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <span className="truncate text-sm font-semibold text-text-primary">{server.name}</span>
            {server.inside === 'hidden' && (
              <span className="inline-flex items-center gap-1 rounded bg-brand/15 px-1.5 py-0.5 text-[10px] font-semibold text-brand">
                <EyeOff size={11} /> {t('admin.servers.insideHidden')}
              </span>
            )}
            {server.inside === 'member' && (
              <span className="rounded bg-bg-active px-1.5 py-0.5 text-[10px] font-semibold text-text-muted">
                {t('admin.servers.insideMember')}
              </span>
            )}
          </div>
          <div className="mt-0.5 flex flex-wrap items-center gap-x-3 gap-y-0.5 text-[11px] text-text-muted">
            {server.owner && (
              <span className="inline-flex items-center gap-1">
                <Crown size={11} /> {server.owner.displayName}
              </span>
            )}
            <span className="inline-flex items-center gap-1">
              <Users size={11} /> {t('admin.servers.members', { count: server.memberCount })}
            </span>
          </div>
        </div>

        <div className="flex shrink-0 items-center gap-2">
          {canOpen && (
            <button
              onClick={() => void open()}
              disabled={busy}
              className="inline-flex items-center gap-1.5 rounded bg-brand px-3 py-1.5 text-xs font-semibold text-white transition-colors hover:bg-brand-hover disabled:opacity-60 cursor-pointer"
            >
              {server.inside ? <SquareArrowOutUpRight size={14} /> : <LogIn size={14} />}
              {server.inside ? t('admin.servers.open') : t('admin.servers.enter')}
            </button>
          )}
          {server.inside === 'hidden' && (
            <button
              onClick={() => void handleLeave()}
              disabled={busy}
              className="inline-flex items-center gap-1.5 rounded bg-bg-primary px-3 py-1.5 text-xs font-semibold text-text-normal transition-colors hover:bg-danger hover:text-white disabled:opacity-60 cursor-pointer"
            >
              <LogOut size={14} /> {t('admin.servers.leave')}
            </button>
          )}
        </div>
      </div>

      {matching.length > 0 && (
        <div className="mt-2.5 flex flex-wrap gap-1.5 pl-[52px]">
          {matching.map((c) => (
            <button
              key={c.id}
              onClick={() => void open(c.type === 'text' ? c.id : undefined)}
              disabled={busy || !canOpen}
              title={t('admin.servers.openChannel', { name: c.name })}
              className="inline-flex items-center gap-1 rounded bg-bg-primary px-2 py-1 text-[11px] font-medium text-text-normal transition-colors hover:bg-bg-active cursor-pointer disabled:opacity-60"
            >
              {c.type === 'voice' ? <AudioLines size={12} /> : <Hash size={12} />}
              {c.name}
            </button>
          ))}
        </div>
      )}
    </li>
  )
}
