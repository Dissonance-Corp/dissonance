/**
 * "Visualização de moderador" for one member (opened from the members table): server
 * activity (the messages count opens the list of their messages), roles and account
 * info, including the invite used.
 * Owner or members with "Gerenciar membros" / "Gerenciar cargos" only.
 */

import { useEffect, useState, type ReactNode } from 'react'
import * as Dialog from '@radix-ui/react-dialog'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import * as Tooltip from '@radix-ui/react-tooltip'
import { useNavigate } from 'react-router-dom'
import {
  ArrowLeft,
  Ban,
  Clock,
  CalendarDays,
  ChevronRight,
  Copy,
  Crown,
  Hash,
  Image,
  Link,
  MessageCircle,
  MessageSquare,
  Paperclip,
  Pencil,
  Search,
  ScanEye,
  Ticket,
  UserMinus,
  UserPlus,
  X,
} from 'lucide-react'
import type { ServerDetail, ServerMemberInfo } from '@/hooks/useServers'
import { useMemberMessages, useMemberOverview, useRemoveMember } from '@/hooks/useMemberOverview'
import { useCreateConversation } from '@/hooks/useConversations'
import { useAuth } from '@/hooks/useAuth'
import { errorMessage, translateApiError } from '@/lib/apiErrors'
import { toast } from '@/stores/toastStore'
import { MemberRolesDialog } from '@/components/settings/RolesSettings'
import { roleAssignBlockReason, type RoleAccess } from '@/lib/roleAccess'
import { PERMISSIONS, hasPermission } from '@/lib/permissions'
import { parseServerDate } from '@/lib/datetime'
import { FormattedMessage } from '@/components/messaging/FormattedMessage'
import { useTranslation } from 'react-i18next'
import { TimeoutDialog } from '@/components/settings/TimeoutDialog'
import { timeoutEndLabel, useActiveTimeout } from '@/lib/timeouts'
import i18n, { dateLocale } from '@/i18n'

const DEFAULT_ROLE_COLOR = '#99AAB5'

function longDate(iso?: string) {
  return iso ? parseServerDate(iso).toLocaleDateString(dateLocale(), { day: 'numeric', month: 'short', year: 'numeric' }) : '—'
}

export function MemberModViewButton(props: {
  serverId: string
  server: ServerDetail
  member: ServerMemberInfo
  access: RoleAccess
}) {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)
  return (
    <>
      <button
        type="button"
        onClick={() => setOpen(true)}
        aria-label={t('moderation.titleOf', { name: props.member.displayName })}
        title={t('moderation.title')}
        className="flex size-8 shrink-0 items-center justify-center rounded-lg bg-bg-surface text-text-secondary transition-colors hover:bg-brand hover:text-white cursor-pointer"
      >
        <ScanEye size={16} />
      </button>
      {open && <MemberModView {...props} open={open} onOpenChange={setOpen} />}
    </>
  )
}

export function MemberModView({
  serverId,
  server,
  member,
  access,
  open,
  onOpenChange,
}: {
  serverId: string
  server: ServerDetail
  member: ServerMemberInfo
  access: RoleAccess
  open: boolean
  onOpenChange: (open: boolean) => void
}) {
  const { t } = useTranslation()
  const { currentUser } = useAuth()
  const { data: overview, isLoading } = useMemberOverview(serverId, member.userId, open)
  const [rolesOpen, setRolesOpen] = useState(false)
  const [view, setView] = useState<'overview' | 'messages'>('overview')

  const isOwner = member.userId === server.ownerId

  const roles = (server.roles ?? []).filter((r) => !r.isDefault)
  const heldIds = member.roleIds ?? (member.role ? [member.role.id] : [])
  const held = roles.filter((r) => heldIds.includes(r.id))
  // The roles key shows only when the server would accept at least one change for this member.
  const canEditRoles = roles.some((r) => roleAssignBlockReason(server, r, member, access, currentUser?.id) === null)

  const count = (n: number | undefined) => (isLoading ? '…' : (n ?? 0).toLocaleString(dateLocale()))

  // Cover in the member's role colour; a plain dark one when they have none.
  const cover = member.color
    ? `linear-gradient(120deg, ${member.color}, ${member.color}55 60%, #1B1C20)`
    : '#141518'

  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[60] bg-black/70" />
        <Dialog.Content
          aria-describedby={undefined}
          // No focus ring on the close button just for opening.
          onOpenAutoFocus={(e) => e.preventDefault()}
          className="fixed z-[60] left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 outline-none"
        >
          <div className="flex max-h-[88dvh] w-[min(94vw,28rem)] flex-col overflow-hidden rounded-2xl border border-line bg-bg-primary text-text-primary shadow-2xl">
            <div className="relative h-20 shrink-0" style={{ background: cover }}>
              {view === 'overview' && (
                <Dialog.Title data-fixed-dark className="absolute left-4 top-3.5 flex items-center gap-1.5 rounded-lg bg-bg-rail/55 px-2.5 py-1 text-xs font-bold backdrop-blur">
                  <ScanEye size={14} />
                  {t('moderation.title')}
                </Dialog.Title>
              )}
              <Dialog.Close
                aria-label={t('common.close')}
                data-fixed-dark
                className="absolute right-3 top-3 flex size-8 items-center justify-center rounded-lg bg-bg-rail/55 text-text-normal backdrop-blur hover:bg-bg-rail/80 hover:text-white cursor-pointer"
              >
                <X size={17} />
              </Dialog.Close>
            </div>

            {/* relative: painted after the (relative) cover, so the photo sits on top of it. */}
            <div className="relative flex items-end gap-3 px-5">
              <Avatar.Root className="-mt-9 flex size-[76px] shrink-0 items-center justify-center overflow-hidden rounded-[20px] border-[5px] border-bg-primary bg-brand">
                <PersonImage src={member.avatarUrl ?? undefined} alt="" className="size-full object-cover" />
                <Avatar.Fallback className="text-2xl font-extrabold text-white">{member.displayName[0]?.toUpperCase()}</Avatar.Fallback>
              </Avatar.Root>
              <div className="min-w-0 flex-1 pb-1">
                <p className="flex items-center gap-1.5 truncate text-lg font-extrabold" style={{ color: member.color ?? 'var(--color-text-primary)' }}>
                  <span className="truncate">{member.displayName}</span>
                  {isOwner && <Crown size={15} className="shrink-0 fill-text-warning text-text-warning" aria-label={t('common.owner')} />}
                </p>
                {member.username && <p className="truncate text-xs text-text-secondary">@{member.username}</p>}
              </div>
            </div>

            {view === 'messages' ? (
              <MemberMessagesList serverId={serverId} member={member} onBack={() => setView('overview')} />
            ) : (
              <div className="min-h-0 flex-1 overflow-y-auto px-5 pb-5">
                <h3 className="mt-5 mb-2 text-xs font-extrabold tracking-wider text-text-muted uppercase">{t('moderation.activity')}</h3>
                <div className="grid grid-cols-3 gap-2">
                  <Stat
                    icon={<MessageCircle size={16} />}
                    label={t('moderation.messages')}
                    value={count(overview?.messages)}
                    color="#B9B1FF"
                    onClick={() => setView('messages')}
                  />
                  <Stat icon={<Link size={16} />} label={t('moderation.links')} value={count(overview?.links)} color="#28A9F5" />
                  <Stat icon={<Image size={16} />} label={t('moderation.media')} value={count(overview?.media)} color="#35C98A" />
                </div>

                <Section
                  title={t('serverSettings.tabs.roles')}
                  action={
                    canEditRoles && (
                      <button
                        type="button"
                        onClick={() => setRolesOpen(true)}
                        aria-label={t('serverSettings.members.manageRolesOf', { name: member.displayName })}
                        title={t('permissions.manageRoles')}
                        className="flex h-7 items-center gap-1.5 rounded-lg bg-bg-surface px-2.5 text-xs font-bold text-text-normal hover:bg-bg-active hover:text-white cursor-pointer"
                      >
                        <Pencil size={12} />
                        {t('common.edit')}
                      </button>
                    )
                  }
                >
                  <div className="flex flex-wrap gap-1.5 p-3">
                    {held.map((r) => (
                      <Chip key={r.id}>
                        <span className="size-2.5 shrink-0 rounded-full" style={{ background: r.color ?? DEFAULT_ROLE_COLOR }} />
                        {r.name}
                      </Chip>
                    ))}
                    {held.length === 0 && <span className="text-xs text-text-muted">{t('serverSettings.members.noRoles')}</span>}
                  </div>
                </Section>

                <Section title={t('moderation.account')}>
                  <Row icon={<CalendarDays size={16} />} label={t('serverSettings.members.joinedDissonance')} value={longDate(member.accountCreatedAt)} />
                  <Row icon={<UserPlus size={16} />} label={t('moderation.joinedServer')} value={longDate(member.joinedAt)} />
                  <Row
                    icon={<Ticket size={16} />}
                    label={t('moderation.howJoined')}
                    value={
                      isOwner ? (
                        t('moderation.createdServer')
                      ) : isLoading ? (
                        '…'
                      ) : overview?.inviteCode ? (
                        <span className="flex flex-col items-end gap-1">
                          <span className="flex items-center gap-1 rounded bg-bg-surface px-1.5 py-0.5 font-mono text-xs">
                            <Link size={11} />
                            {overview.inviteCode}
                          </span>
                          {overview.invitedBy && (
                            <span className="flex items-center gap-1 text-[11px] text-text-secondary">
                              {t('moderation.invitedBy')}
                              <Avatar.Root className="flex size-4 items-center justify-center overflow-hidden rounded-full bg-brand">
                                <PersonImage src={overview.invitedBy.avatarUrl ?? undefined} alt="" className="size-full object-cover" />
                                <Avatar.Fallback className="text-[8px] font-bold text-white">
                                  {overview.invitedBy.displayName[0]?.toUpperCase()}
                                </Avatar.Fallback>
                              </Avatar.Root>
                              <span className="font-semibold text-text-primary">{overview.invitedBy.displayName}</span>
                            </span>
                          )}
                        </span>
                      ) : (
                        <span className="text-text-muted">{t('moderation.unknown')}</span>
                      )
                    }
                  />
                </Section>
              </div>
            )}

            <MemberActions serverId={serverId} server={server} member={member} access={access} onDone={() => onOpenChange(false)} />
          </div>

          {canEditRoles && (
            <MemberRolesDialog
              open={rolesOpen}
              onOpenChange={setRolesOpen}
              serverId={serverId}
              server={server}
              userId={member.userId}
              access={access}
            />
          )}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}

/** Key bar at the bottom of the modal: message and copy ID, then kick and ban in red. */
function MemberActions({
  serverId,
  server,
  member,
  access,
  onDone,
}: {
  serverId: string
  server: ServerDetail
  member: ServerMemberInfo
  access: RoleAccess
  onDone: () => void
}) {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const { currentUser } = useAuth()
  const createConversation = useCreateConversation()
  const [confirm, setConfirm] = useState<'kick' | 'ban' | null>(null)
  const [timingOut, setTimingOut] = useState(false)
  const timedOut = useActiveTimeout(member.timedOutUntil)

  const isSelf = member.userId === currentUser?.id
  const isOwner = member.userId === server.ownerId
  // Same rule as the backend: "manage members" and a role strictly above the target's.
  const targetTop = Math.min(
    ...(server.roles ?? []).filter((r) => !r.isDefault && (member.roleIds ?? []).includes(r.id)).map((r) => r.position)
  )
  const myRank = access.myTopPosition ?? Infinity
  const canManageMembers = access.isOwner || hasPermission(access.myPermissions, PERMISSIONS.manageMembers)
  const removeBlocked = isSelf
    ? t('moderation.blocked.self')
    : isOwner
      ? t('moderation.blocked.owner')
      : !canManageMembers
        ? t('moderation.blocked.permission')
        : myRank < targetTop
          ? null
          : t('moderation.blocked.hierarchy')

  async function openConversation() {
    try {
      const res = await createConversation.mutateAsync(member.userId)
      onDone()
      navigate(`/app/dm/${res.data.id}`)
    } catch (err) {
      toast.error(t('moderation.openDmFailed'), translateApiError(errorMessage(err), t('common.tryAgainSentence')))
    }
  }

  async function copyId() {
    try {
      await navigator.clipboard.writeText(member.userId)
      toast.success(t('moderation.idCopied'))
    } catch {
      toast.error(t('moderation.copyIdFailed'))
    }
  }

  return (
    <Tooltip.Provider delayDuration={150}>
      <div className="flex shrink-0 items-center gap-1.5 border-t border-line bg-bg-column px-5 py-3">
        {!isSelf && (
          <ActionButton
            label={t('moderation.sendMessage')}
            icon={<MessageSquare size={18} />}
            onClick={openConversation}
            disabled={createConversation.isPending}
          />
        )}
        <ActionButton label={t('moderation.copyId')} icon={<Copy size={18} />} onClick={copyId} />
        <span className="flex-1" />
        {/* Timeout: same rank rules as kicking. */}
        <ActionButton
          label={
            removeBlocked
              ? t('moderation.timeout.blocked', { reason: removeBlocked })
              : timedOut
                ? t('moderation.timeout.until', { time: timeoutEndLabel(timedOut) })
                : t('moderation.timeout.menu')
          }
          icon={<Clock size={18} />}
          onClick={() => setTimingOut(true)}
          disabled={!!removeBlocked}
          danger
        />
        <ActionButton
          label={removeBlocked ? t('moderation.kickBlocked', { reason: removeBlocked }) : t('moderation.kick')}
          icon={<UserMinus size={18} />}
          onClick={() => setConfirm('kick')}
          disabled={!!removeBlocked}
          danger
        />
        <ActionButton
          label={removeBlocked ? t('moderation.banBlocked', { reason: removeBlocked }) : t('moderation.ban')}
          icon={<Ban size={18} />}
          onClick={() => setConfirm('ban')}
          disabled={!!removeBlocked}
          danger
        />
      </div>

      {confirm && (
        <ConfirmRemove
          kind={confirm}
          serverId={serverId}
          serverName={server.name}
          member={member}
          onClose={() => setConfirm(null)}
          onDone={onDone}
        />
      )}
      {timingOut && <TimeoutDialog serverId={serverId} member={member} onClose={() => setTimingOut(false)} />}
    </Tooltip.Provider>
  )
}

function ActionButton({
  label,
  icon,
  onClick,
  disabled,
  danger,
}: {
  label: string
  icon: ReactNode
  onClick: () => void
  disabled?: boolean
  danger?: boolean
}) {
  return (
    <Tooltip.Root>
      <Tooltip.Trigger asChild>
        {/* A disabled button fires no pointer events, so the tooltip lives on a wrapper. */}
        <span className="inline-flex">
          <button
            type="button"
            onClick={onClick}
            disabled={disabled}
            aria-label={label}
            className={`flex size-11 items-center justify-center rounded-xl transition-colors cursor-pointer disabled:cursor-not-allowed disabled:opacity-40 ${
              danger
                ? 'bg-text-danger/10 text-text-danger hover:bg-danger hover:text-white disabled:hover:bg-text-danger/10 disabled:hover:text-text-danger'
                : 'bg-bg-surface text-text-normal hover:bg-bg-active hover:text-white disabled:hover:bg-bg-surface'
            }`}
          >
            {icon}
          </button>
        </span>
      </Tooltip.Trigger>
      <Tooltip.Portal>
        <Tooltip.Content
          side="top"
          sideOffset={8}
          className="z-[70] max-w-56 rounded-md bg-bg-rail px-2.5 py-1.5 text-xs font-semibold text-text-primary shadow-xl"
        >
          {label}
          <Tooltip.Arrow className="fill-bg-rail" />
        </Tooltip.Content>
      </Tooltip.Portal>
    </Tooltip.Root>
  )
}

export function ConfirmRemove({
  kind,
  serverId,
  serverName,
  member,
  onClose,
  onDone,
}: {
  kind: 'kick' | 'ban'
  serverId: string
  serverName: string
  member: ServerMemberInfo
  onClose: () => void
  onDone: () => void
}) {
  const { t } = useTranslation()
  const removeMember = useRemoveMember()
  const ban = kind === 'ban'
  const [reason, setReason] = useState('')

  async function confirm() {
    try {
      await removeMember.mutateAsync({ serverId, userId: member.userId, ban, reason: ban ? reason : undefined })
      toast.success(t(ban ? 'moderation.banned' : 'moderation.kicked', { name: member.displayName }))
      onClose()
      onDone()
    } catch (err) {
      toast.error(
        t(ban ? 'moderation.banFailed' : 'moderation.kickFailed'),
        translateApiError(err instanceof Error ? err.message : null, i18n.t('common.tryAgainSentence'))
      )
    }
  }

  return (
    <Dialog.Root open onOpenChange={(o) => !o && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[70] bg-black/60" />
        <Dialog.Content
          aria-describedby={undefined}
          className="fixed z-[70] left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 w-[min(92vw,24rem)] rounded-xl border border-border bg-bg-primary p-5 text-text-primary shadow-2xl outline-none"
        >
          <Dialog.Title className="text-base font-semibold">
            {t(ban ? 'moderation.banTitle' : 'moderation.kickTitle', { name: member.displayName })}
          </Dialog.Title>
          <p className="mt-2 text-sm text-text-secondary">
            {t(ban ? 'moderation.banBody' : 'moderation.kickBody', { server: serverName })}
          </p>
          {/* The reason shows in the server's list of bans. */}
          {ban && (
            <label className="mt-4 block">
              <span className="mb-2 block text-[10px] font-extrabold uppercase tracking-[0.1em] text-text-muted">
                {t('moderation.reasonOptional')}
              </span>
              <textarea
                value={reason}
                onChange={(e) => setReason(e.target.value)}
                maxLength={512}
                rows={2}
                placeholder={t('moderation.reasonPlaceholder')}
                className="block w-full resize-none rounded-lg bg-bg-rail px-3 py-2 text-[13px] text-text-normal placeholder:text-text-muted outline-none shadow-[inset_0_0_0_1px_#2B2D33] focus:shadow-[inset_0_0_0_1.5px_#7667F5]"
                data-testid="ban-reason"
              />
            </label>
          )}
          <div className="mt-5 flex justify-end gap-2">
            <Dialog.Close className="h-9 rounded-md px-4 text-sm font-medium text-text-normal hover:underline cursor-pointer">
              {t('common.cancel')}
            </Dialog.Close>
            <button
              type="button"
              onClick={confirm}
              disabled={removeMember.isPending}
              className={`h-9 rounded-md px-4 text-sm font-semibold text-white cursor-pointer disabled:opacity-60 ${
                ban ? 'bg-danger hover:bg-danger-hover' : 'bg-moderation hover:bg-moderation/85'
              }`}
            >
              {t(ban ? 'moderation.banAction' : 'moderation.kickAction')}
            </button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}

function Section({ title, action, children }: { title: string; action?: ReactNode; children: ReactNode }) {
  return (
    <section className="mt-5">
      <div className="mb-2 flex items-center justify-between">
        <h3 className="text-xs font-extrabold uppercase tracking-wider text-text-muted">{title}</h3>
        {action}
      </div>
      <div className="divide-y divide-line rounded-xl border border-line bg-bg-column">{children}</div>
    </section>
  )
}

/** One activity number as a small tile; the messages one opens the list. */
function Stat({
  icon,
  label,
  value,
  color,
  onClick,
}: {
  icon: ReactNode
  label: string
  value: ReactNode
  color: string
  onClick?: () => void
}) {
  const content = (
    <>
      <span className="flex items-center justify-between">
        <span className="flex size-7 items-center justify-center rounded-lg" style={{ background: `${color}24`, color }}>
          {icon}
        </span>
        {onClick && <ChevronRight size={15} className="text-text-muted" />}
      </span>
      <span className="mt-2 block text-xl font-extrabold tabular-nums text-text-primary">{value}</span>
      <span className="block text-xs font-semibold text-text-muted">{label}</span>
    </>
  )
  const className = 'rounded-xl border border-line bg-bg-column p-3 text-left'
  return onClick ? (
    <button type="button" onClick={onClick} className={`${className} transition-colors hover:border-border cursor-pointer`}>
      {content}
    </button>
  ) : (
    <div className={className}>{content}</div>
  )
}

function Row({
  icon,
  label,
  value,
  onClick,
}: {
  icon: ReactNode
  label: string
  value: ReactNode
  onClick?: () => void
}) {
  const content = (
    <>
      <span className="shrink-0 text-text-secondary">{icon}</span>
      <span className="flex-1 text-left font-medium text-text-normal">{label}</span>
      <span className="text-right text-text-primary">{value}</span>
      {onClick && <ChevronRight size={16} className="shrink-0 text-text-muted" />}
    </>
  )
  const className = 'flex min-h-11 w-full items-center gap-3 px-3 py-2 text-[13px]'
  return onClick ? (
    <button
      type="button"
      onClick={onClick}
      className={`${className} transition-colors first:rounded-t-lg last:rounded-b-lg hover:bg-bg-primary cursor-pointer`}
    >
      {content}
    </button>
  ) : (
    <div className={className}>{content}</div>
  )
}

function messageDate(iso: string) {
  return parseServerDate(iso)
    .toLocaleString(dateLocale(), { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit' })
    .replace(',', '')
}

/** The member's messages in the server, newest first, grouped by channel as they come. */
function MemberMessagesList({
  serverId,
  member,
  onBack,
}: {
  serverId: string
  member: ServerMemberInfo
  onBack: () => void
}) {
  const { t } = useTranslation()
  const [query, setQuery] = useState('')
  const [search, setSearch] = useState('')
  // The search runs on the server (over every message, not just the loaded ones), so wait for a pause in typing.
  useEffect(() => {
    const id = setTimeout(() => setSearch(query.trim()), 300)
    return () => clearTimeout(id)
  }, [query])

  const { data, isLoading, isError, hasNextPage, fetchNextPage, isFetchingNextPage } = useMemberMessages(
    serverId,
    member.userId,
    search,
    true
  )
  const messages = data?.pages.flat() ?? []

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex items-center gap-2 px-5 pt-4 pb-3">
        <button
          type="button"
          onClick={onBack}
          aria-label={t('common.back')}
          className="flex size-7 items-center justify-center rounded-md text-text-secondary hover:bg-bg-surface hover:text-white cursor-pointer"
        >
          <ArrowLeft size={16} />
        </button>
        <Dialog.Title className="shrink-0 text-sm font-semibold">{t('moderation.messagesSent')}</Dialog.Title>
        <div className="relative ml-auto w-full max-w-48">
          <Search size={14} className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-text-muted" />
          <input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t('common.search')}
            aria-label={t('moderation.searchMessages')}
            className="h-8 w-full rounded-md border border-border/60 bg-bg-column pl-8 pr-7 text-[13px] text-text-primary placeholder-text-muted outline-none transition-colors focus:border-brand"
          />
          {query && (
            <button
              type="button"
              onClick={() => setQuery('')}
              aria-label={t('common.clearSearch')}
              className="absolute right-1.5 top-1/2 flex size-5 -translate-y-1/2 items-center justify-center rounded text-text-muted hover:text-white cursor-pointer"
            >
              <X size={13} />
            </button>
          )}
        </div>
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto px-5 pb-5">
        {isLoading && <p className="py-8 text-center text-sm text-text-muted">{t('common.loading')}</p>}
        {isError && <p className="py-8 text-center text-sm text-text-muted">{t('moderation.messagesFailed')}</p>}
        {!isLoading && !isError && messages.length === 0 && (
          <p className="py-8 text-center text-sm text-text-muted">
            {search ? t('moderation.noMatch', { query: search }) : t('moderation.noMessages')}
          </p>
        )}

        <ul className="space-y-2">
          {messages.map((msg, i) => (
            <li key={msg.id}>
              {msg.channelId !== messages[i - 1]?.channelId && (
                <p className={`mb-2 flex items-center gap-1 text-xs font-semibold text-text-secondary ${i > 0 ? 'mt-4' : ''}`}>
                  <Hash size={13} />
                  {msg.channelName}
                </p>
              )}
              <div className="flex gap-3 rounded-lg border border-border/60 bg-bg-column px-3 py-2.5">
                <Avatar.Root className="flex size-9 shrink-0 items-center justify-center overflow-hidden rounded-full bg-brand">
                  <PersonImage src={member.avatarUrl ?? undefined} alt="" className="size-full object-cover" />
                  <Avatar.Fallback className="text-xs font-bold text-white">{member.displayName[0]?.toUpperCase()}</Avatar.Fallback>
                </Avatar.Root>
                <div className="min-w-0 flex-1">
                  <p className="flex items-baseline gap-2">
                    <span className="truncate text-sm font-semibold" style={{ color: member.color ?? 'var(--color-text-primary)' }}>
                      {member.displayName}
                    </span>
                    <span className="shrink-0 text-[11px] text-text-muted">{messageDate(msg.insertedAt)}</span>
                  </p>
                  {msg.content && (
                    <div className="break-words text-sm text-text-normal">
                      <FormattedMessage content={msg.content} images={msg.images} />
                      {msg.editedAt && <span className="ml-1 text-[10px] text-text-muted">{t('common.edited')}</span>}
                    </div>
                  )}
                  {msg.attachments.map((a) =>
                    a.contentType.startsWith('image/') ? (
                      <a key={a.id} href={a.url} target="_blank" rel="noreferrer" className="mt-1.5 block">
                        <img src={a.url} alt={a.filename} className="max-h-40 rounded-md object-cover" />
                      </a>
                    ) : (
                      <a
                        key={a.id}
                        href={a.url}
                        target="_blank"
                        rel="noreferrer"
                        className="mt-1.5 flex items-center gap-1.5 truncate text-xs text-text-link hover:underline"
                      >
                        <Paperclip size={12} className="shrink-0" />
                        {a.filename}
                      </a>
                    )
                  )}
                </div>
              </div>
            </li>
          ))}
        </ul>

        {hasNextPage && (
          <button
            type="button"
            onClick={() => fetchNextPage()}
            disabled={isFetchingNextPage}
            className="mt-3 h-9 w-full rounded-md bg-bg-surface text-sm font-medium text-text-normal hover:bg-border cursor-pointer disabled:opacity-60"
          >
            {t(isFetchingNextPage ? 'common.loading' : 'common.loadMore')}
          </button>
        )}
      </div>
    </div>
  )
}

function Chip({ children }: { children: ReactNode }) {
  return (
    <span className="flex items-center gap-1.5 rounded-md bg-bg-surface px-2 py-1 text-xs text-text-normal">{children}</span>
  )
}
