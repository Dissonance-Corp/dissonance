import { useEffect, useState, useMemo } from 'react'
import { useNavigate, useSearchParams } from 'react-router-dom'
import { Users, Check, X, MessageSquare, MoreVertical, Search, Menu, Volume2, Radio } from 'lucide-react'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import { useUIStore } from '@/stores/uiStore'
import { useProfileModalStore } from '@/stores/profileModalStore'
import * as DropdownMenu from '@radix-ui/react-dropdown-menu'
import { useQueries } from '@tanstack/react-query'
import {
  useFriends,
  usePendingRequests,
  useSendFriendRequest,
  useAcceptFriendRequest,
  useDeclineFriendRequest,
  useRemoveFriend,
  type FriendUser,
  type FriendRequest,
} from '@/hooks/useFriends'
import { useServers, apiFetch, type Category } from '@/hooks/useServers'
import { useCreateConversation } from '@/hooks/useConversations'
import { usePresence, getStatusLabel, getStatusColor, type UserPresenceInfo } from '@/hooks/usePresence'
import { translateApiError, errorMessage } from '@/lib/apiErrors'
import { toast } from '@/stores/toastStore'
import { StatusBadge } from '@/components/ui/StatusBadge'
import { useTranslation } from 'react-i18next'

type Tab = 'online' | 'all' | 'pending' | 'add'

export default function FriendsPage() {
  const { t } = useTranslation()
  // `?tab=pending`: the inbox's friend request goes straight to the requests.
  const [searchParams] = useSearchParams()
  const [tab, setTab] = useState<Tab>(searchParams.get('tab') === 'pending' ? 'pending' : 'online')
  const askedTab = searchParams.get('tab')
  useEffect(() => {
    if (askedTab === 'pending') setTab('pending')
  }, [askedTab])
  const [search, setSearch] = useState('')

  const { data: friends = [] } = useFriends()
  const { data: pending } = usePendingRequests()
  const { isUserOnline, getUserStatus } = usePresence()

  const onlineFriends = friends.filter((f) => isUserOnline(f.id))
  const incomingCount = pending?.incoming.length ?? 0

  return (
    <div className="flex flex-col h-full overflow-hidden select-none bg-bg-primary text-text-primary">
      {/* Top Navigation Header */}
      <header
        className="flex items-center justify-between px-3 sm:px-4 h-12 shrink-0 border-b border-line bg-bg-column"
      >
        <div className="flex items-center gap-2 sm:gap-4 overflow-x-auto no-scrollbar">
          <button
            onClick={useUIStore.getState().openMobileNav}
            className="p-1 -ml-1 text-text-muted hover:text-text-primary md:hidden cursor-pointer shrink-0"
            title={t('friends.openMenu')}
          >
            <Menu size={20} />
          </button>
          <div className="flex items-center gap-2 font-bold text-sm text-text-primary shrink-0">
            <Users size={20} className="text-text-muted" />
            <span>{t('dm.friends')}</span>
          </div>

          <div className="h-4 w-px bg-border" />

          <div className="flex items-center gap-2 text-sm font-medium">
            <TabButton
              active={tab === 'online'}
              onClick={() => setTab('online')}
              label={t('status.online')}
            />
            <TabButton
              active={tab === 'all'}
              onClick={() => setTab('all')}
              label={t('friends.tab.all')}
            />
            <TabButton
              active={tab === 'pending'}
              onClick={() => setTab('pending')}
              label={t('friends.tab.pending')}
              badgeCount={incomingCount}
            />
            <button
              onClick={() => setTab('add')}
              data-tour="add-friend"
              className={`px-3 py-1 rounded-lg text-xs font-bold transition-all cursor-pointer ${
                tab === 'add'
                  ? 'bg-transparent text-text-success'
                  : 'bg-brand text-white hover:bg-brand-hover shadow-xs'
              }`}
            >
              {t('person.addFriend')}
            </button>
          </div>
        </div>

        {/* Right utility icons in header (not on phones: the tabs need the width) */}
        <div className="hidden md:flex items-center gap-3 text-text-secondary">
          <button title={t('friends.groupChat')} className="hover:text-white cursor-pointer transition-colors">
            <MessageSquare size={18} />
          </button>
          <div className="h-4 w-px bg-border" />
          <button title={t('friends.help')} className="hover:text-white cursor-pointer transition-colors text-sm font-bold">
            ?
          </button>
        </div>
      </header>

      {/* Main Content Area with Friends List + Active Now Panel */}
      <div className="flex-1 flex overflow-hidden">
        {/* Friends View (Center) */}
        <div className="flex-1 overflow-y-auto p-6">
          {tab === 'add' && <AddFriendView />}

          {tab === 'pending' && (
            <PendingView
              incoming={pending?.incoming ?? []}
              outgoing={pending?.outgoing ?? []}
            />
          )}

          {(tab === 'online' || tab === 'all') && (
            <FriendsListView
              friends={tab === 'online' ? onlineFriends : friends}
              title={tab === 'online' ? t('friends.onlineCount', { n: onlineFriends.length }) : t('friends.allCount', { n: friends.length })}
              search={search}
              setSearch={setSearch}
              getUserStatus={getUserStatus}
            />
          )}
        </div>

        {/* Right "Ativo agora" (Active Now) Panel */}
        <ActiveNowPanel friends={friends} />
      </div>
    </div>
  )
}

function TabButton({
  active,
  onClick,
  label,
  count,
  badgeCount,
}: {
  active: boolean
  onClick: () => void
  label: string
  count?: number
  badgeCount?: number
}) {
  return (
    <button
      onClick={onClick}
      className={`flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-medium transition-colors cursor-pointer ${
        active
          ? 'bg-bg-active text-white font-bold'
          : 'text-text-secondary hover:bg-bg-hover/50 hover:text-text-primary'
      }`}
    >
      <span>{label}</span>
      {count !== undefined && <span className="opacity-70">({count})</span>}
      {badgeCount !== undefined && badgeCount > 0 && (
        <span
          className="px-1.5 py-0.5 rounded-full text-[10px] font-bold bg-danger text-white"
        >
          {badgeCount}
        </span>
      )}
    </button>
  )
}

function FriendsListView({
  friends,
  title,
  search,
  setSearch,
  getUserStatus,
}: {
  friends: FriendUser[]
  title: string
  search: string
  setSearch: (s: string) => void
  getUserStatus: (id: string) => string
}) {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const createConversation = useCreateConversation()
  const removeFriend = useRemoveFriend()

  const filtered = friends.filter(
    (f) =>
      f.displayName.toLowerCase().includes(search.toLowerCase()) ||
      (f.email ?? f.username ?? '').toLowerCase().includes(search.toLowerCase())
  )

  async function handleOpenDm(userId: string) {
    try {
      const res = await createConversation.mutateAsync(userId)
      navigate(`/app/dm/${res.data.id}`)
    } catch (err) {
      console.error('Failed to open DM:', err)
      toast.error(t('moderation.openDmFailed'), translateApiError(errorMessage(err), t('common.tryAgainSentence')))
    }
  }

  return (
    <div className="max-w-4xl mx-auto space-y-4">
      {/* Search Input */}
      <div className="relative">
        <Search
          size={16}
          className="absolute left-3.5 top-1/2 -translate-y-1/2 text-text-muted pointer-events-none"
        />
        <input
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          placeholder={t('dm.searchFriends')}
          className="w-full pl-10 pr-3 py-2.5 rounded-lg text-sm outline-none bg-bg-primary text-text-primary placeholder-text-muted border border-border/40 focus:border-brand transition-all"
        />
      </div>

      <h3 className="text-xs font-bold uppercase tracking-wider text-text-muted pt-2">
        {title}
      </h3>

      {filtered.length === 0 ? (
        <div className="py-12 text-center space-y-2">
          <p className="text-sm font-semibold text-text-primary">
            {t('dm.noFriendFound')}
          </p>
          <p className="text-xs max-w-sm mx-auto text-text-muted">
            {t('friends.noneHint')}
          </p>
        </div>
      ) : (
        <div className="divide-y divide-border/30">
          {filtered.map((friend) => {
            const status = getUserStatus(friend.id)

            return (
              <div
                key={friend.id}
                onClick={() => useProfileModalStore.getState().openProfile(friend.id)}
                className="flex items-center justify-between p-2.5 rounded-xl transition-colors group hover:bg-bg-active/50 cursor-pointer"
              >
                <div className="flex items-center gap-3">
                  <div className="relative shrink-0">
                    <Avatar.Root className="w-10 h-10 rounded-[11px] overflow-hidden flex items-center justify-center bg-bg-surface">
                      <PersonImage src={friend.avatarUrl ?? undefined} alt={friend.displayName} className="w-full h-full object-cover" />
                      <Avatar.Fallback className="w-full h-full flex items-center justify-center text-sm font-bold text-white bg-brand">
                        {friend.displayName[0]?.toUpperCase()}
                      </Avatar.Fallback>
                    </Avatar.Root>
                    <StatusBadge color={getStatusColor(status)} surface="var(--color-bg-primary)" userId={friend.id} />
                  </div>

                  <div>
                    <p className="text-sm font-bold leading-tight text-text-primary">
                      {friend.displayName}
                    </p>
                    <p className="text-xs text-text-muted">
                      {getStatusLabel(status)}
                    </p>
                  </div>
                </div>

                <div className="flex items-center gap-2" onClick={(e) => e.stopPropagation()}>
                  <button
                    onClick={() => handleOpenDm(friend.id)}
                    className="w-9 h-9 rounded-full bg-bg-surface hover:bg-bg-hover text-text-secondary hover:text-white flex items-center justify-center transition-colors cursor-pointer border border-border/30"
                    title={t('chat.message')}
                  >
                    <MessageSquare size={17} />
                  </button>

                  <DropdownMenu.Root>
                    <DropdownMenu.Trigger asChild>
                      <button
                        className="p-2 rounded-full hover:bg-bg-hover text-text-muted hover:text-text-primary transition-colors cursor-pointer"
                        title={t('common.moreOptions')}
                      >
                        <MoreVertical size={18} />
                      </button>
                    </DropdownMenu.Trigger>
                    <DropdownMenu.Portal>
                      <DropdownMenu.Content
                        className="min-w-44 rounded-xl p-1.5 shadow-2xl z-50 text-xs font-semibold bg-bg-surface border border-border"
                      >
                        <DropdownMenu.Item
                          onSelect={() => removeFriend.mutate(friend.id)}
                          className="px-3 py-2 rounded-lg cursor-pointer outline-none hover:bg-danger/10 text-xs font-semibold text-danger transition-colors"
                        >
                          {t('friends.remove')}
                        </DropdownMenu.Item>
                      </DropdownMenu.Content>
                    </DropdownMenu.Portal>
                  </DropdownMenu.Root>
                </div>
              </div>
            )
          })}
        </div>
      )}
    </div>
  )
}

function PendingView({
  incoming,
  outgoing,
}: {
  incoming: FriendRequest[]
  outgoing: FriendRequest[]
}) {
  const { t } = useTranslation()
  const acceptRequest = useAcceptFriendRequest()
  const declineRequest = useDeclineFriendRequest()

  return (
    <div className="max-w-4xl mx-auto space-y-6">
      {/* Incoming Requests */}
      <div>
        <h3 className="text-xs font-semibold uppercase tracking-wider mb-3" style={{ color: 'var(--color-text-muted)' }}>
          {t('friends.incoming', { n: incoming.length })}
        </h3>

        {incoming.length === 0 ? (
          <p className="text-xs py-2" style={{ color: 'var(--color-text-muted)' }}>
            {t('friends.noIncoming')}
          </p>
        ) : (
          <div className="space-y-1">
            {incoming.map((req) => (
              <div
                key={req.id}
                className="flex items-center justify-between p-3 rounded-xl bg-bg-surface border border-border/40"
              >
                <div className="flex items-center gap-3">
                  <Avatar.Root className="w-10 h-10 rounded-full overflow-hidden flex items-center justify-center bg-bg-primary">
                    <PersonImage src={req.user.avatarUrl ?? undefined} alt={req.user.displayName} className="w-full h-full object-cover" />
                    <Avatar.Fallback className="w-full h-full flex items-center justify-center text-sm font-bold text-white bg-brand">
                      {req.user.displayName[0]?.toUpperCase()}
                    </Avatar.Fallback>
                  </Avatar.Root>
                  <div>
                    <p className="text-sm font-bold leading-tight text-text-primary">
                      {req.user.displayName}
                    </p>
                    <p className="text-xs text-text-muted">
                      {t('friends.receivedOne')}
                    </p>
                  </div>
                </div>

                <div className="flex items-center gap-2">
                  <button
                    onClick={() => acceptRequest.mutate(req.id)}
                    disabled={acceptRequest.isPending}
                    title={t('friends.accept')}
                    className="p-2 rounded-full hover:bg-success/80 transition-colors bg-success text-white cursor-pointer"
                  >
                    <Check size={16} />
                  </button>
                  <button
                    onClick={() => declineRequest.mutate(req.id)}
                    disabled={declineRequest.isPending}
                    title={t('friends.decline')}
                    className="p-2 rounded-full hover:bg-danger/80 transition-colors bg-danger text-white cursor-pointer"
                  >
                    <X size={16} />
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>

      {/* Outgoing Requests */}
      <div>
        <h3 className="text-xs font-bold uppercase tracking-wider mb-3 text-text-muted">
          {t('friends.sentTitle', { n: outgoing.length })}
        </h3>

        {outgoing.length === 0 ? (
          <p className="text-xs py-2 text-text-muted">
            {t('friends.noSent')}
          </p>
        ) : (
          <div className="space-y-1">
            {outgoing.map((req) => (
              <div
                key={req.id}
                className="flex items-center justify-between p-3 rounded-xl bg-bg-surface border border-border/40"
              >
                <div className="flex items-center gap-3">
                  <Avatar.Root className="w-10 h-10 rounded-full overflow-hidden flex items-center justify-center bg-bg-primary">
                    <PersonImage src={req.user.avatarUrl ?? undefined} alt={req.user.displayName} className="w-full h-full object-cover" />
                    <Avatar.Fallback className="w-full h-full flex items-center justify-center text-sm font-bold text-white bg-brand">
                      {req.user.displayName[0]?.toUpperCase()}
                    </Avatar.Fallback>
                  </Avatar.Root>
                  <div>
                    <p className="text-sm font-bold leading-tight text-text-primary">
                      {req.user.displayName}
                    </p>
                    <p className="text-xs text-text-muted">
                      {t('friends.sentOne')}
                    </p>
                  </div>
                </div>

                <button
                  onClick={() => declineRequest.mutate(req.id)}
                  disabled={declineRequest.isPending}
                  title={t('common.cancel')}
                  className="p-2 rounded-full hover:opacity-80 transition-opacity"
                  style={{ background: 'var(--color-bg-primary)', color: 'var(--color-danger)' }}
                >
                  <X size={16} />
                </button>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  )
}

function AddFriendView() {
  const { t } = useTranslation()
  const [target, setTarget] = useState('')
  const [statusMessage, setStatusMessage] = useState<{ type: 'success' | 'error'; text: string } | null>(null)
  const sendRequest = useSendFriendRequest()

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault()
    if (!target.trim()) return

    setStatusMessage(null)
    try {
      await sendRequest.mutateAsync(target.trim())
      setStatusMessage({ type: 'success', text: t('person.requestSent', { name: target.trim() }) })
      setTarget('')
    } catch (err) {
      setStatusMessage({ type: 'error', text: translateApiError(errorMessage(err), t('friends.sendFailed')) })
    }
  }

  return (
    <div className="max-w-xl mx-auto space-y-4">
      <div>
        <h2 className="text-base font-bold uppercase tracking-wide text-text-primary">
          {t('person.addFriend')}
        </h2>
        <p className="text-xs mt-1 text-text-muted">
          {t('friends.addHint')}
        </p>
      </div>

      <form onSubmit={handleSubmit} className="space-y-3">
        <div
          className="flex items-center rounded-xl p-2 border bg-bg-primary border-border"
        >
          <input
            value={target}
            onChange={(e) => {
              setTarget(e.target.value)
              setStatusMessage(null)
            }}
            placeholder={t('friends.addPlaceholder')}
            className="flex-1 bg-transparent text-sm outline-none px-2 text-text-primary placeholder-text-muted"
            autoFocus
          />
          <button
            type="submit"
            disabled={!target.trim() || sendRequest.isPending}
            className="px-4 py-2 rounded-lg font-bold text-xs transition-all bg-brand hover:bg-brand-hover text-white disabled:opacity-50 cursor-pointer shadow-xs"
          >
            {t(sendRequest.isPending ? 'friends.sending' : 'friends.send')}
          </button>
        </div>

        {statusMessage && (
          <p
            className={`text-xs font-semibold ${
              statusMessage.type === 'success' ? 'text-text-success' : 'text-danger'
            }`}
          >
            {statusMessage.text}
          </p>
        )}
      </form>
    </div>
  )
}

function ActiveNowPanel({ friends }: { friends: FriendUser[] }) {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const { data: servers = [] } = useServers()
  const { onlineUsers, getUserStatus } = usePresence()
  const createConversation = useCreateConversation()

  // Query channels for all servers the user belongs to
  const serverChannelQueries = useQueries({
    queries: servers.map((s) => ({
      queryKey: ['channels', s.id],
      queryFn: () => apiFetch<Category[]>(`/api/servers/${s.id}/channels`),
      staleTime: 1000 * 30,
    })),
  })

  // Build a fast lookup map for all voice channels
  const voiceChannelMap = useMemo(() => {
    const map: Record<
      string,
      {
        channelId: string
        channelName: string
        serverId: string
        serverName: string
        serverIcon?: string | null
      }
    > = {}

    servers.forEach((server, index) => {
      const categories = serverChannelQueries[index]?.data || []
      categories.forEach((cat) => {
        cat.channels?.forEach((ch) => {
          if (ch.type === 'voice') {
            map[ch.id.toLowerCase()] = {
              channelId: ch.id,
              channelName: ch.name,
              serverId: server.id,
              serverName: server.name,
              serverIcon: server.iconUrl,
            }
          }
        })
      })
    })

    return map
  }, [servers, serverChannelQueries])

  // Group connected presence users by voice channel
  const activeVoiceChannels = useMemo(() => {
    const groups: Record<
      string,
      {
        channel: {
          channelId: string
          channelName: string
          serverId: string
          serverName: string
          serverIcon?: string | null
        }
        users: UserPresenceInfo[]
      }
    > = {}

    Object.values(onlineUsers).forEach((u) => {
      if (u.voiceChannelId) {
        const channelIdLower = String(u.voiceChannelId).toLowerCase()
        const chInfo = voiceChannelMap[channelIdLower]
        if (chInfo) {
          if (!groups[channelIdLower]) {
            groups[channelIdLower] = {
              channel: chInfo,
              users: [],
            }
          }
          groups[channelIdLower].users.push(u)
        }
      }
    })

    return Object.values(groups)
  }, [onlineUsers, voiceChannelMap])

  // Filter online/active friends
  const activeFriends = useMemo(() => {
    return friends.filter((f) => {
      const status = getUserStatus(f.id)
      return status !== 'offline' && status !== 'invisible'
    })
  }, [friends, getUserStatus])

  const hasActivity = activeVoiceChannels.length > 0 || activeFriends.length > 0

  async function handleOpenDm(userId: string) {
    try {
      const res = await createConversation.mutateAsync(userId)
      navigate(`/app/dm/${res.data.id}`)
    } catch (err) {
      console.error('Failed to open DM:', err)
      toast.error(t('moderation.openDmFailed'), translateApiError(errorMessage(err), t('common.tryAgainSentence')))
    }
  }

  return (
    <aside className="w-80 shrink-0 hidden lg:flex flex-col border-l border-border/40 p-4 overflow-y-auto bg-bg-secondary">
      <h2 className="text-lg font-bold text-text-primary mb-4 flex items-center justify-between">
        <span>{t('friends.activeNow')}</span>
        {activeVoiceChannels.length > 0 && (
          <span className="flex items-center gap-1.5 text-xs text-text-success font-semibold bg-success/10 px-2 py-0.5 rounded-full">
            <Radio size={12} className="animate-pulse" />
            {t('friends.voiceChannels', { count: activeVoiceChannels.length })}
          </span>
        )}
      </h2>

      {!hasActivity ? (
        <div className="flex flex-col items-center justify-center py-12 px-2 text-center text-text-muted space-y-2">
          <div className="w-12 h-12 rounded-2xl bg-bg-surface border border-border/40 flex items-center justify-center text-text-muted mb-1">
            <Radio size={22} />
          </div>
          <p className="text-sm font-bold text-text-primary">{t('friends.quiet')}</p>
          <p className="text-xs max-w-[200px] leading-relaxed">
            {t('friends.quietHint')}
          </p>
        </div>
      ) : (
        <div className="space-y-3">
          {/* Active Voice Channels from all servers */}
          {activeVoiceChannels.map((group) => {
            const firstUsers = group.users.slice(0, 3)
            const remainingCount = group.users.length - firstUsers.length
            const userNames = group.users.map((u) => u.displayName || t('friends.user')).slice(0, 2).join(', ')
            const summary =
              remainingCount > 0
                ? t('friends.andMore', { names: userNames, n: remainingCount })
                : group.users.map((u) => u.displayName || t('friends.user')).join(', ')

            return (
              <div
                key={group.channel.channelId}
                onClick={() =>
                  navigate(`/app/servers/${group.channel.serverId}/channels/${group.channel.channelId}`)
                }
                className="p-3.5 rounded-xl border border-border/40 bg-bg-surface hover:bg-bg-active transition-all cursor-pointer group shadow-sm hover:shadow-md"
              >
                <div className="flex items-start justify-between gap-3 mb-2.5">
                  <div className="flex items-center gap-3 min-w-0">
                    <div className="w-9 h-9 rounded-full bg-gradient-to-tr from-brand to-indigo-700 flex items-center justify-center text-xs font-bold text-white shrink-0 shadow-xs">
                      {group.channel.serverName.slice(0, 2).toUpperCase()}
                    </div>
                    <div className="min-w-0 flex-1">
                      <p className="text-xs font-bold text-text-primary truncate group-hover:text-white">
                        {group.channel.serverName}
                      </p>
                      <p className="text-[11px] text-text-success font-semibold flex items-center gap-1 truncate mt-0.5">
                        <Volume2 size={13} className="shrink-0" />
                        <span className="truncate">{group.channel.channelName}</span>
                      </p>
                    </div>
                  </div>

                  {/* Connected users avatar stack / badge */}
                  <div className="flex -space-x-2 shrink-0 items-center">
                    {firstUsers.map((u, i) => (
                      <div
                        key={u.userId || i}
                        className="w-7 h-7 rounded-full border-2 border-bg-surface overflow-hidden bg-bg-primary shrink-0"
                      >
                        {u.avatarUrl ? (
                          <img src={u.avatarUrl} alt="" className="w-full h-full object-cover" />
                        ) : (
                          <div className="w-full h-full flex items-center justify-center text-[10px] font-bold text-white bg-brand">
                            {u.displayName?.[0]?.toUpperCase() ?? '?'}
                          </div>
                        )}
                      </div>
                    ))}
                    {remainingCount > 0 && (
                      <div className="w-7 h-7 rounded-full border-2 border-bg-surface bg-danger text-[10px] font-bold text-white flex items-center justify-center shrink-0">
                        +{remainingCount}
                      </div>
                    )}
                  </div>
                </div>

                {/* Subtitle list */}
                <div className="text-[11px] text-text-muted truncate pt-1 border-t border-border/40">
                  {/* The names stand out: the sentence is split around them. */}
                  {t('friends.inCall', { names: '\u0000' })
                    .split('\u0000')
                    .flatMap((part, i) => (i === 0 ? [part] : [<span key={i} className="text-text-secondary font-medium">{summary}</span>, part]))}
                </div>
              </div>
            )
          })}

          {/* Active Friends */}
          {activeFriends.length > 0 && (
            <div className="pt-2">
              <p className="text-[11px] font-bold uppercase tracking-wider text-text-muted mb-2 px-1">
                {t('friends.onlineFriends')}
              </p>
              <div className="space-y-1.5">
                {activeFriends.map((friend) => {
                  const status = getUserStatus(friend.id)
                  const statusColor = getStatusColor(status)
                  const statusLabel = getStatusLabel(status)

                  return (
                    <div
                      key={friend.id}
                      onClick={() => handleOpenDm(friend.id)}
                      className="p-2.5 rounded-xl border border-border/30 bg-bg-surface/60 hover:bg-bg-active transition-colors cursor-pointer flex items-center justify-between gap-2.5 group"
                    >
                      <div className="flex items-center gap-2.5 min-w-0">
                        <div className="relative shrink-0">
                          <Avatar.Root className="w-8 h-8 rounded-lg overflow-hidden flex items-center justify-center bg-bg-primary">
                            <PersonImage src={friend.avatarUrl ?? undefined} alt={friend.displayName} className="w-full h-full object-cover" />
                            <Avatar.Fallback className="text-xs font-bold text-white bg-brand">
                              {friend.displayName[0]?.toUpperCase()}
                            </Avatar.Fallback>
                          </Avatar.Root>
                          <StatusBadge color={statusColor} surface="var(--color-bg-secondary)" size="sm" userId={friend.id} />
                        </div>
                        <div className="min-w-0 flex-1">
                          <p className="text-xs font-bold text-text-primary truncate group-hover:text-white">
                            {friend.displayName}
                          </p>
                          <p className="text-[11px] text-text-muted truncate">
                            {statusLabel}
                          </p>
                        </div>
                      </div>

                      <button
                        type="button"
                        className="w-7 h-7 rounded-full bg-bg-primary hover:bg-brand text-text-muted hover:text-white flex items-center justify-center transition-colors shrink-0"
                        title={t('friends.chat')}
                      >
                        <MessageSquare size={13} />
                      </button>
                    </div>
                  )
                })}
              </div>
            </div>
          )}
        </div>
      )}
    </aside>
  )
}
