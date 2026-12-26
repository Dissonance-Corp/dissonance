/**
 * "Membros" section of the server settings: a Discord-style table with search,
 * sortable dates, a role count (managed in a modal) and pagination (12 per page).
 */

import { useMemo, useState } from 'react'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import {
  ArrowDown,
  ArrowUp,
  ArrowUpDown,
  CalendarDays,
  ChevronLeft,
  ChevronRight,
  Crown,
  Search,
  UserPlus,
  Users,
  type LucideIcon,
} from 'lucide-react'
import type { ServerDetail, ServerMemberInfo } from '@/hooks/useServers'
import { MemberRolesCell } from '@/components/settings/RolesSettings'
import { MemberModViewButton } from '@/components/settings/MemberModView'
import { canViewModeration, type RoleAccess } from '@/lib/roleAccess'
import { parseServerDate, timeAgo } from '@/lib/datetime'
import { SettingsBody, SettingsHeader } from '@/components/settings/SettingsPage'
import { StatusBadge } from '@/components/ui/StatusBadge'
import { useTranslation } from 'react-i18next'
import { dateLocale } from '@/i18n'

type SortKey = 'joinedAt' | 'accountCreatedAt'
const PAGE_SIZE = 12

function fullDate(iso?: string) {
  return iso
    ? parseServerDate(iso).toLocaleDateString(dateLocale(), { day: '2-digit', month: 'long', year: 'numeric' })
    : undefined
}

/** A date column: icon tile in the column's colour, "há quanto tempo" big, the date below. */
function DateCell({ iso, icon: Icon, color }: { iso?: string; icon: LucideIcon; color: string }) {
  return (
    <div className="flex items-center gap-2.5" title={fullDate(iso)}>
      <span className="flex size-8 shrink-0 items-center justify-center rounded-lg" style={{ background: `${color}1F`, color }}>
        <Icon size={15} />
      </span>
      <div className="min-w-0 leading-tight">
        <span className="block text-sm font-extrabold text-text-primary">{iso ? timeAgo(iso) : '—'}</span>
        {iso && (
          <span className="block text-[11px] text-text-muted">
            {parseServerDate(iso).toLocaleDateString(dateLocale(), { day: 'numeric', month: 'short', year: 'numeric' })}
          </span>
        )}
      </div>
    </div>
  )
}

/** Page numbers to show around the current one (at most 7 buttons). */
function pageWindow(page: number, pages: number): number[] {
  const size = Math.min(7, pages)
  const start = Math.min(Math.max(1, page - 3), pages - size + 1)
  return Array.from({ length: size }, (_, i) => start + i)
}

export function MembersSettings({
  serverId,
  server,
  access,
  isUserOnline,
}: {
  serverId: string
  server: ServerDetail
  access: RoleAccess
  isUserOnline: (userId: string) => boolean
}) {
  const { t } = useTranslation()
  const [query, setQuery] = useState('')
  const [sort, setSort] = useState<{ key: SortKey; dir: 'asc' | 'desc' }>({ key: 'joinedAt', dir: 'desc' })
  const [page, setPage] = useState(1)

  // Stable when the server data is: the sorted list below is memoized on it.
  const members = useMemo(() => server.members ?? [], [server.members])
  const showModView = canViewModeration(access)
  const onlineCount = members.filter((m) => isUserOnline(m.userId)).length

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase()
    const list = q
      ? members.filter(
          (m) => m.displayName.toLowerCase().includes(q) || (m.username ?? '').toLowerCase().includes(q)
        )
      : members
    const time = (m: ServerMemberInfo) => (m[sort.key] ? parseServerDate(m[sort.key]!).getTime() : 0)
    return [...list].sort((a, b) => (sort.dir === 'desc' ? time(b) - time(a) : time(a) - time(b)))
  }, [members, query, sort])

  const pages = Math.max(1, Math.ceil(filtered.length / PAGE_SIZE))
  const current = Math.min(page, pages)
  const rows = filtered.slice((current - 1) * PAGE_SIZE, current * PAGE_SIZE)

  function toggleSort(key: SortKey) {
    setSort((s) => (s.key === key ? { key, dir: s.dir === 'desc' ? 'asc' : 'desc' } : { key, dir: 'desc' }))
    setPage(1)
  }

  function renderSortHeader(label: string, sortKey: SortKey) {
    const active = sort.key === sortKey
    const Icon = !active ? ArrowUpDown : sort.dir === 'desc' ? ArrowDown : ArrowUp
    return (
      <th className="px-3 pb-1 text-left font-extrabold">
        <button
          type="button"
          onClick={() => toggleSort(sortKey)}
          aria-label={t('serverSettings.members.sortBy', { column: label })}
          className={`flex items-center gap-1.5 uppercase tracking-wider hover:text-white transition-colors cursor-pointer ${active ? 'text-text-brand' : ''}`}
        >
          {label}
          <Icon size={13} className={active ? '' : 'opacity-60'} />
        </button>
      </th>
    )
  }

  return (
    <>
      <SettingsHeader
        icon={Users}
        color="#28A9F5"
        title={t('serverSettings.tabs.members')}
        subtitle={t('serverSettings.membersOnline', { count: members.length, online: onlineCount })}
      />
      <SettingsBody>
      {/* Toolbar: search and how many match. */}
      <div className="flex flex-wrap items-center gap-3">
        <div className="relative min-w-0 flex-1">
          <Search size={16} className="absolute left-3.5 top-1/2 -translate-y-1/2 text-text-muted pointer-events-none" />
          <input
            value={query}
            onChange={(e) => {
              setQuery(e.target.value)
              setPage(1)
            }}
            placeholder={t('serverSettings.members.search')}
            aria-label={t('serverSettings.members.searchAria')}
            className="w-full h-11 pl-10 pr-3 rounded-xl bg-bg-column text-sm text-text-primary placeholder-text-muted outline-none border border-line focus:border-brand"
          />
        </div>
        <p className="flex h-11 items-center rounded-xl border border-line bg-bg-column px-4 text-sm font-bold text-text-secondary">
          {t('serverSettings.membersCount', { count: filtered.length })}
        </p>
      </div>

      {/* Each member is a card: the cells share one rounded frame (separate borders, row gaps). */}
      <div className="mt-4 overflow-x-auto">
        <table className="w-full min-w-[640px] border-separate border-spacing-y-1.5 text-[13px]">
          <thead className="text-[11px] text-text-muted">
            <tr>
              <th className="px-4 pb-1 text-left font-extrabold uppercase tracking-wider">{t('serverSettings.members.name')}</th>
              {renderSortHeader(t('serverSettings.members.since'), 'joinedAt')}
              {renderSortHeader(t('serverSettings.members.joinedDissonance'), 'accountCreatedAt')}
              <th className="px-3 pb-1 text-left font-extrabold uppercase tracking-wider">{t('serverSettings.tabs.roles')}</th>
              {showModView && <th className="w-px" aria-label={t('serverSettings.members.actions')} />}
            </tr>
          </thead>
          <tbody>
            {rows.map((m) => {
              const isOwner = m.userId === server.ownerId
              const online = isUserOnline(m.userId)
              return (
                <tr
                  key={m.userId}
                  className="group/row [&>td]:border-y [&>td]:border-line [&>td]:bg-bg-column [&>td:first-child]:rounded-l-xl [&>td:first-child]:border-l [&>td:last-child]:rounded-r-xl [&>td:last-child]:border-r hover:[&>td]:border-border hover:[&>td]:bg-bg-column"
                >
                  <td className="px-4 py-2.5">
                    <div className="flex items-center gap-3 min-w-0">
                      <div className="relative shrink-0">
                        <Avatar.Root className="flex size-10 items-center justify-center overflow-hidden rounded-[11px] bg-brand">
                          <PersonImage src={m.avatarUrl ?? undefined} alt="" className="size-full object-cover" />
                          <Avatar.Fallback className="text-sm font-extrabold text-white">
                            {m.displayName[0]?.toUpperCase()}
                          </Avatar.Fallback>
                        </Avatar.Root>
                        <StatusBadge color={online ? '#35C98A' : '#4E5058'} surface="var(--color-bg-column)" label={online ? t('status.online') : undefined} userId={online ? m.userId : undefined} />
                      </div>
                      <div className="min-w-0">
                        <p className="flex items-center gap-1.5 truncate text-sm font-extrabold" style={{ color: m.color ?? 'var(--color-text-primary)' }}>
                          <span className="truncate">{m.displayName}</span>
                          {isOwner && <Crown size={13} className="shrink-0 fill-text-warning text-text-warning" aria-label={t('common.owner')} />}
                        </p>
                        <p className="truncate text-xs text-text-muted">
                          {isOwner ? t('common.owner') : m.username ?? t(online ? 'status.online' : 'status.offline')}
                        </p>
                      </div>
                    </div>
                  </td>
                  <td className="px-3 py-2.5 whitespace-nowrap">
                    <DateCell iso={m.joinedAt} icon={UserPlus} color="#28A9F5" />
                  </td>
                  <td className="px-3 py-2.5 whitespace-nowrap">
                    <DateCell iso={m.accountCreatedAt} icon={CalendarDays} color="#B9B1FF" />
                  </td>
                  <td className="px-3 py-2.5">
                    <MemberRolesCell serverId={serverId} server={server} userId={m.userId} access={access} />
                  </td>
                  {showModView && (
                    <td className="py-2.5 pr-3">
                      <MemberModViewButton serverId={serverId} server={server} member={m} access={access} />
                    </td>
                  )}
                </tr>
              )
            })}
            {rows.length === 0 && (
              <tr>
                <td
                  colSpan={showModView ? 5 : 4}
                  className="rounded-xl border border-dashed border-bg-surface px-4 py-10 text-center text-sm text-text-muted"
                >
                  {t('serverSettings.members.none')}
                </td>
              </tr>
            )}
          </tbody>
        </table>
      </div>

      {pages > 1 && (
        <nav aria-label={t('common.pages')} className="mt-3 flex items-center justify-center gap-1.5 text-sm">
          <button
            type="button"
            onClick={() => setPage(current - 1)}
            disabled={current === 1}
            className="flex h-9 items-center gap-1 rounded-lg bg-bg-surface px-3 font-bold text-text-normal hover:bg-bg-active cursor-pointer disabled:cursor-default disabled:opacity-40 disabled:hover:bg-bg-surface"
          >
            <ChevronLeft size={16} />
            {t('common.previous')}
          </button>
          {pageWindow(current, pages).map((n) => (
            <button
              key={n}
              type="button"
              onClick={() => setPage(n)}
              aria-current={n === current ? 'page' : undefined}
              className={`flex size-9 items-center justify-center rounded-lg font-bold transition-colors cursor-pointer ${
                n === current ? 'bg-brand text-white' : 'bg-bg-column text-text-normal hover:bg-bg-surface'
              }`}
            >
              {n}
            </button>
          ))}
          <button
            type="button"
            onClick={() => setPage(current + 1)}
            disabled={current === pages}
            className="flex h-9 items-center gap-1 rounded-lg bg-bg-surface px-3 font-bold text-text-normal hover:bg-bg-active cursor-pointer disabled:cursor-default disabled:opacity-40 disabled:hover:bg-bg-surface"
          >
            {t('common.next')}
            <ChevronRight size={16} />
          </button>
        </nav>
      )}
      </SettingsBody>
    </>
  )
}
