import { useHasDraft } from '@/stores/composerStore'
import { Fragment, lazy, Suspense, useState, useEffect, useMemo, useRef } from 'react'
import { useNavigate, useParams } from 'react-router-dom'
import {
  ChevronDown,
  ChevronRight,
  Hash,
  Plus,
  UserPlus,
  Settings,
  LogOut,
  X,
  MicOff,
  ShieldCheck,
  Headphones,
  Video,
  Search,
  Trash2,
  BarChart3,
  BellOff,
  BellRing,
  Ellipsis,
  Link,
  Pencil,
  Copy,
  Lock,
  Gauge,
} from 'lucide-react'
import { copyId } from '@/lib/copyId'
import * as DropdownMenu from '@radix-ui/react-dropdown-menu'
import * as ContextMenu from '@radix-ui/react-context-menu'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import { useServerDetail, useChannels, useCreateChannel, useDeleteChannel, useLeaveServer, memberPermissions, type Channel } from '@/hooks/useServers'
import { useAuth } from '@/hooks/useAuth'
import { useVoiceStore } from '@/stores/voiceStore'
import { useVoice } from '@/hooks/useVoice'
import { usePresence } from '@/hooks/usePresence'
import { useMessagingStore } from '@/stores/messagingStore'
import { useFocusStore } from '@/stores/focusStore'
import { useProfileModalStore } from '@/stores/profileModalStore'
import type { ServerSettingsTab } from '@/components/modals/ServerSettingsModal'
import { autoModAccess, useAutoModSettings } from '@/hooks/useAutoMod'
// The server settings load when first opened (they are large and most members never open them).
const ServerSettingsModal = lazy(() => import('@/components/modals/ServerSettingsModal').then((m) => ({ default: m.ServerSettingsModal })))
import { toast } from '@/stores/toastStore'
import { InviteModal } from '@/components/modals/InviteModal'
import { EditChannelModal } from '@/components/modals/EditChannelModal'
import { PassphraseDialog } from '@/components/voice/PassphraseDialog'
import { useCallKeys } from '@/lib/callKeys'
import { PERMISSIONS, hasPermission } from '@/lib/permissions'
import { useSoundboardActivity } from '@/lib/soundboard'
import { SpeakingBars } from '@/components/voice/SpeakingBars'
import { VoiceGameBadge } from '@/components/layout/VoiceGameBadge'
import { PersonContextMenu } from '@/components/people/PersonContextMenu'
import { LiveHoverCard } from '@/components/voice/LiveHoverCard'
import type { PresenceGame } from '@/lib/wowCharacter'
import { VoiceRoomChip } from '@/components/voice/VoiceRoomChip'
import { roomOpenSince } from '@/lib/roomTime'
import { usersInVoiceChannel } from '@/lib/presenceState'
import { mergeRoomRoster } from '@/lib/voiceRoster'
import { hasOwnerPowers, serverRoleAccess, voiceModerationBlockReason } from '@/lib/roleAccess'
import { moveMemberToVoice } from '@/hooks/useMemberOverview'
import { errorMessage, translateApiError } from '@/lib/apiErrors'
import type { Track } from 'livekit-client'
import { useTranslation } from 'react-i18next'
import { PermissionContextPopup } from '@/components/ui/PermissionContextPopup'

interface Props {
  serverId: string | null
}

export default function ChannelSidebar({ serverId }: Props) {
  const { t } = useTranslation()
  const { currentUser, isLoading: authLoading } = useAuth()
  const { data: server } = useServerDetail(serverId)
  const { data: categories = [] } = useChannels(serverId)
  const [inviteOpen, setInviteOpen] = useState(false)
  const [serverSettingsOpen, setServerSettingsOpen] = useState(false)
  const [settingsTab, setSettingsTab] = useState<ServerSettingsTab | undefined>(undefined)
  // Assisted moderation: moderators see how many messages wait for review.
  const reviewer = server?.autoModeration === true && !!currentUser && autoModAccess(server, currentUser.id).canReview
  const { data: automod } = useAutoModSettings(server?.id ?? '', reviewer)
  const [searchQuery, setSearchQuery] = useState('')
  const { channelId } = useParams()
  const navigate = useNavigate()

  // Categories are not shown: every channel is listed by type, with "geral" pinned on top.
  const channels = useMemo(() => categories.flatMap((cat) => cat.channels), [categories])
  const isSearching = searchQuery.trim() !== ''
  const filteredChannels = useMemo(() => {
    const q = searchQuery.toLowerCase().trim()
    return q ? channels.filter((ch) => ch.name.toLowerCase().includes(q)) : channels
  }, [channels, searchQuery])
  const defaultChannel = filteredChannels.find((ch) => ch.isDefault)

  const membersMap = useMemo(() => {
    const map: Record<string, { displayName: string; avatarUrl: string | null }> = {}
    if (server?.members) {
      server.members.forEach((m) => {
        if (m.userId) {
          map[m.userId.toLowerCase()] = {
            displayName: m.displayName,
            avatarUrl: m.avatarUrl,
          }
        }
      })
    }
    return map
  }, [server?.members])

  if (!serverId) return <EmptySidebar />
  if (!server || authLoading) return <LoadingSidebar />

  // Compare both as lowercase strings to guard against casing differences
  // The owner (or a platform admin, who has every permission).
  const isOwner = hasOwnerPowers(server, currentUser?.id)
  // Same rules as the backend: the owner, or a role with the matching permission.
  const me = server.members?.find((m) => m.userId.toLowerCase() === currentUser?.id.toLowerCase())
  const myPermissions = memberPermissions(server, me)
  const amAccess = autoModAccess(server, currentUser?.id)
  const canManageChannels = isOwner || hasPermission(myPermissions, PERMISSIONS.manageChannels)
  const canInvite = isOwner || hasPermission(myPermissions, PERMISSIONS.manageInvites)
  // Settings open for whoever can change something there: profile, roles or the welcome channel.
  const canOpenSettings =
    isOwner ||
    hasPermission(myPermissions, PERMISSIONS.manageServer) ||
    hasPermission(myPermissions, PERMISSIONS.manageRoles) ||
    canManageChannels ||
    amAccess.canReview

  // Invites are server-wide and land on "geral", whichever channel the button was clicked on.
  function handleOpenInvite() {
    setInviteOpen(true)
  }

  return (
    <div className="pixel-clear flex flex-col h-full bg-el-sidebar select-none text-text-secondary">
      {/* Server Header with mobile Discord styling */}
      <ServerHeader
        server={server}
        // Only the real owner can't leave (a platform admin inside hidden can).
        canLeave={!currentUser || currentUser.id.toLowerCase() !== server.ownerId.toLowerCase()}
        canOpenSettings={canOpenSettings}
        onOpenInvite={() => handleOpenInvite()}
        onOpenSettings={() => {
          setSettingsTab(undefined)
          setServerSettingsOpen(true)
        }}
        // Where hosting is charged, every member can read the plan and help pay for it
        // (docs/hosting-plans.md), also those who can change nothing in the settings.
        showPlan={!!server.plan}
        onOpenPlan={() => {
          setSettingsTab('plan')
          setServerSettingsOpen(true)
        }}
        reviewCount={amAccess.canReview && server.autoModeration ? (automod?.open ?? 0) : null}
        onOpenReview={() => {
          setSettingsTab('automod')
          setServerSettingsOpen(true)
        }}
      />

      {/* Mobile Discord Search capsule */}
      <div className="px-3 pt-2 pb-1">
        <div className="relative flex items-center w-full">
          <Search size={15} className="absolute left-3 text-text-muted pointer-events-none" />
          <input
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder={t('common.search')}
            className="theme-frame w-full h-8 pl-9 pr-7 rounded-md text-xs bg-bg-rail text-text-primary placeholder-text-muted outline-none border border-border/40 focus:border-brand transition-all"
          />
          {searchQuery && (
            <button
              onClick={() => setSearchQuery('')}
              className="absolute right-2.5 text-text-muted hover:text-white"
            >
              <X size={13} />
            </button>
          )}
        </div>
      </div>

      {/* Channel list */}
      <div className="flex-1 overflow-y-auto px-2 pt-1 pb-2 space-y-3" data-tour="channels">
        {defaultChannel && (
          <div className="pt-2">
            <ChannelRow
              channel={defaultChannel}
              serverId={server.id}
              canManageChannels={canManageChannels}
              active={defaultChannel.id === channelId}
              membersMap={membersMap}
              onClick={() => navigate(`/app/servers/${server.id}/channels/${defaultChannel.id}`)}
              onInvite={handleOpenInvite}
            />
          </div>
        )}

        {CHANNEL_SECTIONS.map((section) => {
          const sectionChannels = filteredChannels.filter((ch) => ch.type === section.type && !ch.isDefault)
          // Text and voice always show (their "+" is how channels get created); the rest only when used.
          if (sectionChannels.length === 0 && (isSearching || !section.alwaysShown)) return null
          return (
            <ChannelSection
              key={section.type}
              type={section.type}
              label={section.label}
              channels={sectionChannels}
              serverId={server.id}
              canManageChannels={canManageChannels}
              membersMap={membersMap}
              onOpenInvite={handleOpenInvite}
            />
          )
        })}

        {isSearching && filteredChannels.length === 0 && (
          <p className="text-xs px-2 mt-4 text-text-muted">Nenhum canal encontrado.</p>
        )}
      </div>

      <InviteModal
        open={inviteOpen}
        onClose={() => setInviteOpen(false)}
        serverId={server.id}
        serverName={server.name}
        channel={channels.find((ch) => ch.isDefault) ?? null}
        canInvite={canInvite}
        memberIds={server.members?.map((m) => m.userId) ?? []}
      />

      {serverSettingsOpen && (
        <Suspense fallback={null}>
          <ServerSettingsModal
            open
            onClose={() => setServerSettingsOpen(false)}
            serverId={server.id}
            initialTab={settingsTab}
            planOnly={!canOpenSettings}
          />
        </Suspense>
      )}
    </div>
  )
}

function ServerHeader({
  server,
  canLeave,
  canOpenSettings,
  onOpenInvite,
  onOpenSettings,
  showPlan,
  onOpenPlan,
  reviewCount,
  onOpenReview,
}: {
  server: { id: string; name: string; ownerId: string }
  canLeave: boolean
  canOpenSettings: boolean
  onOpenInvite: () => void
  onOpenSettings: () => void
  /** The instance charges for hosting: the server's plan is a menu item for every member. */
  showPlan: boolean
  onOpenPlan: () => void
  /** Assisted moderation is on and I review it: how many messages wait (null: not mine). */
  reviewCount: number | null
  onOpenReview: () => void
}) {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const leaveServer = useLeaveServer()

  return (
    <div className="flex items-center justify-between w-full px-4 h-12 shrink-0 border-b border-line">
      <DropdownMenu.Root>
        <DropdownMenu.Trigger asChild>
          <button
            className="group flex items-center gap-1 flex-1 min-w-0 h-8 font-bold text-base leading-none hover:opacity-80 transition-opacity cursor-pointer text-left text-white"
          >
            <span className="theme-title truncate font-bold tracking-tight leading-5 text-text-primary">{server.name}</span>
            {/* Radix sets data-state="open" on the trigger while the menu is open: the arrow turns down. */}
            <ChevronRight
              size={16}
              className="shrink-0 text-text-muted transition-transform duration-200 ease-out group-data-[state=open]:rotate-90"
            />
          </button>
        </DropdownMenu.Trigger>

        <DropdownMenu.Portal>
          <DropdownMenu.Content
            className="min-w-56 rounded-xl p-1.5 shadow-2xl z-50 text-xs font-semibold bg-bg-surface border border-border"
            sideOffset={4}
          >
            <MenuItem icon={<UserPlus size={14} />} label={t('sidebar.invite')} onClick={onOpenInvite} highlight />
            {canOpenSettings && (
              <MenuItem icon={<Settings size={14} />} label={t('serverSettings.dialogTitle')} onClick={onOpenSettings} />
            )}
            {showPlan && <MenuItem icon={<Gauge size={14} />} label={t('serverSettings.tabs.plan')} onClick={onOpenPlan} />}
            {reviewCount !== null && (
              <MenuItem
                icon={
                  reviewCount > 0 ? (
                    <span className="min-w-5 h-5 px-1.5 rounded-full bg-danger text-white text-[10px] font-extrabold tabular-nums flex items-center justify-center">
                      {reviewCount > 99 ? '99+' : reviewCount}
                    </span>
                  ) : (
                    <ShieldCheck size={14} />
                  )
                }
                label={t('automod.review')}
                onClick={onOpenReview}
              />
            )}
            <MenuItem icon={<Copy size={14} />} label={t('sidebar.copyServerId')} onClick={() => void copyId(server.id)} />
            {canLeave && (
              <MenuItem
                icon={<LogOut size={14} />}
                label={t('sidebar.leave')}
                danger
                onClick={async () => {
                  await leaveServer.mutateAsync(server.id)
                  navigate('/app')
                }}
              />
            )}
          </DropdownMenu.Content>
        </DropdownMenu.Portal>
      </DropdownMenu.Root>

      {/* Top right header icons (Invite, Server settings) */}
      <div className="flex items-center gap-1 shrink-0 text-text-secondary">
        <button
          onClick={onOpenInvite}
          data-tour="invite"
          title={t('sidebar.invite')}
          className="p-1.5 rounded-full hover:bg-bg-hover text-text-secondary hover:text-white transition-colors cursor-pointer"
        >
          <UserPlus size={18} />
        </button>
        {canOpenSettings && (
          <PermissionContextPopup serverId={server.id} featureKey="manageServer" side="bottom">
            <button
              title={t('serverSettings.dialogTitle')}
              aria-label={t('serverSettings.dialogTitle')}
              onClick={onOpenSettings}
              className="relative p-1.5 rounded-full hover:bg-bg-hover text-text-secondary hover:text-white transition-colors cursor-pointer"
            >
              <Settings size={18} />
              {/* Messages waiting for review: a dot that says how many in the menu. */}
              {(reviewCount ?? 0) > 0 && (
                <span className="absolute top-0.5 right-0.5 w-2.5 h-2.5 rounded-full bg-danger ring-2 ring-bg-column" aria-label={t('automod.badge', { count: reviewCount ?? 0 })} />
              )}
            </button>
          </PermissionContextPopup>
        )}
      </div>
    </div>
  )
}

// Labels are translation keys; each section also has sidebar.show/collapse/create.<type>.
const CHANNEL_SECTIONS = [
  { type: 'text', label: 'sidebar.textChannels', alwaysShown: true },
  { type: 'voice', label: 'sidebar.voiceChannels', alwaysShown: true },
  { type: 'polls', label: 'sidebar.pollChannels', alwaysShown: false },
] as const

function ChannelSection({
  type,
  label,
  channels,
  serverId,
  canManageChannels,
  membersMap,
  onOpenInvite,
}: {
  type: Channel['type']
  label: string
  channels: Channel[]
  serverId: string
  canManageChannels: boolean
  membersMap: Record<string, { displayName: string; avatarUrl: string | null }>
  onOpenInvite: (channel: Channel) => void
}) {
  const { t } = useTranslation()
  const [collapsed, setCollapsed] = useState(false)
  const { channelId } = useParams()
  const navigate = useNavigate()
  const createChannel = useCreateChannel()
  const [adding, setAdding] = useState(false)
  const [newName, setNewName] = useState('')

  async function handleAddChannel(e: React.FormEvent) {
    e.preventDefault()
    if (!newName.trim()) return
    try {
      const created = await createChannel.mutateAsync({ serverId, attrs: { name: newName.trim(), type } })
      setNewName('')
      setAdding(false)
      if (created?.id) {
        navigate(`/app/servers/${serverId}/channels/${created.id}`)
      }
    } catch (err) {
      // Among others: the server's plan has no room for one more channel of this type.
      toast.error(t('sidebar.createChannelFailed'), translateApiError(errorMessage(err), t('common.tryAgainSentence')))
    }
  }

  return (
    <div className="pt-1">
      <div className="group/section flex items-center gap-0.5 w-full px-2 h-7 text-[11px] font-bold text-text-muted">
        <span
          aria-hidden
          className={`mr-1.5 size-1.5 shrink-0 rounded-full ${
            type === 'voice' ? 'bg-success shadow-[0_0_6px_#35C98A]' : 'bg-brand'
          }`}
        />
        <span className="truncate select-none">{t(label)}</span>
        <span className="flex-1" />
        {/* Only collapsible when there is something to hide; the arrow shows on hover (or while collapsed). */}
        {channels.length > 0 && (
          <button
            type="button"
            onClick={() => setCollapsed((c) => !c)}
            className={`flex items-center justify-center size-5 rounded hover:text-white transition-colors cursor-pointer ${
              collapsed ? '' : 'opacity-0 group-hover/section:opacity-100 focus-visible:opacity-100 max-md:opacity-100'
            }`}
            title={t(`sidebar.${collapsed ? 'show' : 'collapse'}.${type}`)}
            aria-label={t(`sidebar.${collapsed ? 'show' : 'collapse'}.${type}`)}
            aria-expanded={!collapsed}
          >
            <ChevronDown size={13} className={`transition-transform duration-150 ${collapsed ? '-rotate-90' : ''}`} />
          </button>
        )}
        {canManageChannels && (
          <PermissionContextPopup serverId={serverId} featureKey="manageChannels" side="right">
            <button
              type="button"
              onClick={() => { setCollapsed(false); setAdding(true) }}
              className="flex items-center justify-center size-5 rounded hover:text-white transition-colors cursor-pointer"
              title={t(`sidebar.create.${type}`)}
              aria-label={t(`sidebar.create.${type}`)}
            >
              <Plus size={14} />
            </button>
          </PermissionContextPopup>
        )}
      </div>

      {!collapsed && (
        <div className="space-y-0.5">
          {channels.map((ch) => (
            <ChannelRow
              key={ch.id}
              channel={ch}
              serverId={serverId}
              canManageChannels={canManageChannels}
              active={ch.id === channelId}
              membersMap={membersMap}
              onClick={() => navigate(`/app/servers/${serverId}/channels/${ch.id}`)}
              onInvite={() => onOpenInvite(ch)}
            />
          ))}

          {adding && (
            <form onSubmit={handleAddChannel} className="px-2 py-2 space-y-1.5 rounded bg-bg-primary mt-1">
              <input
                value={newName}
                onChange={(e) => setNewName(e.target.value)}
                placeholder={t(`sidebar.newChannel.${type}`)}
                autoFocus
                className="w-full px-2 py-1 rounded text-xs outline-none bg-bg-surface text-text-primary border border-bg-active"
              />
              <div className="flex gap-1">
                <button
                  type="submit"
                  disabled={!newName.trim() || createChannel.isPending}
                  className="flex-1 py-1 rounded text-[11px] font-semibold bg-brand text-white transition-opacity disabled:opacity-50 cursor-pointer"
                >
                  {t(createChannel.isPending ? 'common.creating' : 'common.create')}
                </button>
                <button
                  type="button"
                  onClick={() => { setAdding(false); setNewName('') }}
                  className="px-2 py-1 rounded text-[11px] text-text-muted hover:text-white cursor-pointer"
                >
                  {t('common.cancel')}
                </button>
              </div>
            </form>
          )}
        </div>
      )}
    </div>
  )
}

/**
 * The person being dragged to another room (one drag at a time). Kept here rather than in the
 * drag data: while dragging over a room the browser hides the data, and the room must know
 * whether it can take them (not the room they are already in).
 */
let draggingMember: { userId: string; name: string; fromChannelId: string } | null = null

export interface VoiceTreeUser {
  id: string
  name: string
  avatarUrl?: string | null
  isSpeaking: boolean
  isMuted: boolean
  isDeafened: boolean
  /** Silenced by a moderator: shown with its own red icon instead of the plain "muted" one. */
  isServerMuted?: boolean
  /** Sharing their screen ("AO VIVO"). Camera alone does not count. */
  isScreenSharing: boolean
  /** Their camera is on (LiveKit inside the call, presence for everyone else). */
  isVideoOn?: boolean
  /** The game they are playing, when they chose to share it (WoW adds class and level). */
  game?: PresenceGame | null
  /** Live LiveKit track, only available while we are in the same call. */
  screenTrack?: Track
}

function ChannelRow({
  channel,
  serverId,
  canManageChannels,
  active,
  membersMap,
  onClick,
  onInvite,
}: {
  channel: Channel
  serverId: string
  canManageChannels: boolean
  active: boolean
  membersMap: Record<string, { displayName: string; avatarUrl: string | null }>
  onClick: () => void
  onInvite: () => void
}) {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const { channelId: currentChannelId } = useParams()
  const deleteChannel = useDeleteChannel()
  const [editing, setEditing] = useState(false)
  // While the "⋯" menu is open its button must stay on screen: the menu is placed against it,
  // and once the pointer leaves the row a hidden button would send the menu to the corner.
  const [menuOpen, setMenuOpen] = useState(false)
  const Icon = channel.type === 'voice' ? VoiceChannelIcon : channel.type === 'polls' ? BarChart3 : Hash

  async function handleDeleteChannel() {
    if (!window.confirm(t('sidebar.deleteChannelConfirm', { name: channel.name }))) return
    try {
      await deleteChannel.mutateAsync({ serverId, channelId: channel.id })
      setEditing(false)
      toast.success(t('sidebar.channelDeleted'))
      if (currentChannelId === channel.id) navigate(`/app/servers/${serverId}`)
    } catch (err) {
      console.error('Failed to delete channel:', err)
      toast.error(t('sidebar.channelDeleteFailed'))
    }
  }
  const isVoice = channel.type === 'voice'
  // An encrypted voice channel: this browser has its passphrase (docs/e2ee.md §2, "Calls").
  const encrypted = useCallKeys((s) => isVoice && s.channels.has(channel.id))
  const [passphraseOpen, setPassphraseOpen] = useState(false)

  const voiceStore = useVoiceStore()
  const { joinVoice } = useVoice()
  const { onlineUsers } = usePresence()
  const myId = useAuth().currentUser?.id
  const isMuted = useFocusStore((s) => Boolean(s.muted[channel.id]))

  // Moving people between rooms by dragging them ("Mover membros", same rank rules as the menu).
  const { data: serverDetail } = useServerDetail(serverId)
  const [dropTarget, setDropTarget] = useState(false)
  const moveAccess = serverDetail ? serverRoleAccess(serverDetail, myId) : null
  function canDrag(userId: string) {
    if (!isVoice || !serverDetail || !moveAccess) return false
    const member = serverDetail.members?.find((m) => m.userId.toLowerCase() === userId.toLowerCase())
    return !!member && voiceModerationBlockReason(serverDetail, member, moveAccess, myId, PERMISSIONS.moveMembers) === null
  }
  const takesDrop = () => isVoice && !!draggingMember && draggingMember.fromChannelId !== channel.id

  async function handleDrop(e: React.DragEvent) {
    const drag = draggingMember
    draggingMember = null
    setDropTarget(false)
    if (!drag || drag.fromChannelId === channel.id) return
    e.preventDefault()
    try {
      await moveMemberToVoice({ serverId, userId: drag.userId, channelId: channel.id })
      toast.success(t('person.moved', { name: drag.name, channel: channel.name }))
    } catch (err) {
      toast.error(
        t('person.moveFailed'),
        translateApiError(err instanceof Error ? err.message : null, t('common.tryAgainSentence'))
      )
    }
  }
  // Focus mode: a silenced channel never shows an unread badge.
  const unread = useMessagingStore((s) => (isMuted ? 0 : s.unread[channel.id] || 0))
  // Unsent text left in this channel (9.3).
  const hasDraft = useHasDraft(channel.id)
  const registerChannel = useMessagingStore((s) => s.registerChannel)
  const muteChannel = useFocusStore((s) => s.mute)
  const unmuteChannel = useFocusStore((s) => s.unmute)

  async function handleToggleMute() {
    const ok = isMuted ? await unmuteChannel(channel.id) : await muteChannel(channel.id)
    if (!ok) toast.error(t('sidebar.focusFailed'))
    else toast.success(t(isMuted ? 'focus.reactivated' : 'sidebar.focusOn'))
  }

  useEffect(() => {
    registerChannel(channel.id, serverId)
  }, [channel.id, serverId, registerChannel])

  const isCurrentVoiceActive =
    voiceStore.activeChannelId === channel.id &&
    voiceStore.isConnected

  // Compute connected voice users
  let voiceUsers: VoiceTreeUser[] = []

  // Who is in the room comes from presence for everyone, in the room or not; LiveKit only adds
  // what the media connection knows (speaking, live) while we are in it. The list never
  // switches source, so it does not empty while the call is connecting or re-joining.
  const presenceInChannel = useMemo(
    () => (isVoice ? usersInVoiceChannel(onlineUsers, channel.id) : []),
    [isVoice, onlineUsers, channel.id]
  )

  if (isVoice) {
    const roster = mergeRoomRoster(isCurrentVoiceActive ? voiceStore.participants : [], presenceInChannel, myId)
    voiceUsers = roster.map((p) => {
      const idLower = p.identity.toLowerCase()
      const memberInfo = membersMap[idLower]
      const presenceInfo = onlineUsers[idLower] || onlineUsers[p.identity]

      return {
        id: p.identity,
        name: memberInfo?.displayName || presenceInfo?.displayName || p.name || 'Usuário',
        avatarUrl: memberInfo?.avatarUrl ?? presenceInfo?.avatarUrl ?? null,
        isSpeaking: p.isSpeaking,
        // LiveKit reaches remote peers through metadata; presence is the shared source of
        // truth for everyone, so either one reporting "muted" must be reflected here.
        isMuted: p.isMuted || Boolean(!p.isLocal && presenceInfo?.isMuted),
        isDeafened: p.isDeafened || Boolean(!p.isLocal && presenceInfo?.isDeafened),
        isScreenSharing: p.isScreenSharing,
        isVideoOn: p.isVideoEnabled || Boolean(!p.isLocal && presenceInfo?.isVideo),
        isServerMuted: p.isLocal ? voiceStore.serverMuted : Boolean(presenceInfo?.isServerMuted),
        game: presenceInfo?.game ?? null,
        screenTrack: p.screenTrack,
      }
    })
  }

  const hasConnectedUsers = voiceUsers.length > 0
  // Since when the room has had people: the earliest join among those in it (presence).
  const roomSince = isVoice ? roomOpenSince(presenceInChannel.map((u) => u.voiceJoinedAt)) : null

  function handleRowClick() {
    onClick()
    if (isVoice && voiceStore.activeChannelId !== channel.id) {
      joinVoice(channel.id, serverId, channel.name)
    }
  }

  async function handleCopyLink() {
    try {
      await navigator.clipboard.writeText(`${window.location.origin}/app/servers/${serverId}/channels/${channel.id}`)
      toast.success(t('channel.linkCopied'))
    } catch {
      toast.error(t('channel.linkCopyFailed'))
    }
  }

  const menuActions: ChannelMenuAction[] = [
    ...(canManageChannels ? [{ key: 'edit', icon: <Pencil size={15} />, label: t('channel.edit'), onSelect: () => setEditing(true) }] : []),
    { key: 'invite', icon: <UserPlus size={15} />, label: t('channel.invite'), onSelect: onInvite },
    ...(channel.type === 'text'
      ? [{
          key: 'mute',
          icon: isMuted ? <BellRing size={15} /> : <BellOff size={15} />,
          label: t(isMuted ? 'sidebar.unmuteChannel' : 'sidebar.muteChannel'),
          onSelect: () => void handleToggleMute(),
        }]
      : []),
    { key: 'link', icon: <Link size={15} />, label: t('channel.copyLink'), onSelect: () => void handleCopyLink() },
    ...(isVoice
      ? [{
          key: 'passphrase',
          icon: <Lock size={15} />,
          label: t(encrypted ? 'sidebar.changePass' : 'sidebar.setPass'),
          onSelect: () => setPassphraseOpen(true),
        }]
      : []),
    ...(canManageChannels && !channel.isDefault
      ? [{ key: 'delete', icon: <Trash2 size={15} />, label: t('serverSettings.channels.delete'), onSelect: () => void handleDeleteChannel(), danger: true }]
      : []),
  ]

  // Clicking "AO VIVO": open the channel, join the call if needed and focus that live.
  function handleWatchLive(userId: string) {
    voiceStore.watchLive(userId)
    voiceStore.setFocusSharer(userId)
    handleRowClick()
  }

  // The picture in a live's card, a live I already receive: open the call with it on the stage.
  function handleFocusLive(userId: string) {
    voiceStore.setFocusSharer(userId)
    handleRowClick()
  }

  return (
    <div
      className="space-y-0.5"
      data-tour={isVoice ? 'voice-channel' : undefined}
      onDragOver={(e) => {
        if (!takesDrop()) return
        e.preventDefault()
        e.dataTransfer.dropEffect = 'move'
        if (!dropTarget) setDropTarget(true)
      }}
      onDragLeave={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setDropTarget(false)
      }}
      onDrop={(e) => void handleDrop(e)}
      data-testid={isVoice ? 'voice-drop-zone' : undefined}
      data-drop-target={dropTarget || undefined}
    >
      <ContextMenu.Root modal={false}>
      <ContextMenu.Trigger asChild>
      <div
        onClick={handleRowClick}
        role="button"
        tabIndex={0}
        onKeyDown={(e) => {
          if (e.key === 'Enter' || e.key === ' ') handleRowClick()
        }}
        className={`group relative flex items-center justify-between w-full px-2.5 py-1.5 rounded-md text-sm transition-colors text-left cursor-pointer select-none ${
          isMuted && !active ? 'opacity-50 ' : ''
        }${
          // Someone is being dragged over this room: it takes them.
          dropTarget
            ? 'bg-brand/20 ring-1 ring-inset ring-brand text-text-primary'
            : active
            ? 'bg-brand/15 text-white font-semibold'
            : isVoice && (isCurrentVoiceActive || hasConnectedUsers)
            ? 'text-text-primary hover:bg-bg-hover/60'
            : 'text-text-muted hover:bg-bg-hover/50 hover:text-text-primary'
        }`}
      >
        <div className="flex items-center gap-2.5 min-w-0 flex-1">
          {active && (
            <span aria-hidden className="absolute left-0 top-1/2 -translate-y-1/2 w-[3px] h-[18px] rounded-r bg-brand" />
          )}
          <Icon
            size={18}
            className={`shrink-0 ${
              active
                ? 'text-brand'
                : unread > 0
                ? 'text-white'
                : isVoice && (isCurrentVoiceActive || hasConnectedUsers)
                ? 'text-text-success'
                : 'text-text-muted group-hover:text-text-primary'
            }`}
          />
          <span data-testid="channel-name" title={channel.name} className={`min-w-0 break-words leading-[18px] text-[13px] ${active ? 'text-white font-bold' : unread > 0 ? 'text-text-primary font-bold' : 'text-text-secondary'}`}>
            {channel.name}
          </span>
          {hasDraft && !active && (
            <Pencil size={12} className="shrink-0 text-text-muted" aria-label={t('chat.hasDraft')} data-testid="channel-draft" />
          )}
        </div>

        {/* The "⋯" sits inside the row, left of the voice count, so it never covers it.
            Fixed 18px height (same as the channel icon) keeps the row from growing on hover. */}
        <div className={`${menuOpen ? 'flex' : 'hidden group-hover:flex group-focus-within:flex'} items-center h-[18px] shrink-0 ml-1`}>
          <DropdownMenu.Root modal={false} open={menuOpen} onOpenChange={setMenuOpen}>
            <DropdownMenu.Trigger asChild>
              <button
                type="button"
                onClick={(e) => e.stopPropagation()}
                onKeyDown={(e) => e.stopPropagation()}
                className="p-1 rounded text-text-muted hover:text-text-primary hover:bg-bg-surface data-[state=open]:text-text-primary data-[state=open]:bg-bg-surface transition-colors cursor-pointer"
                title={t('channel.menu')}
                aria-label={t('channel.menu')}
                data-testid="channel-menu-button"
              >
                <Ellipsis size={14} />
              </button>
            </DropdownMenu.Trigger>
            <DropdownMenu.Portal>
              <DropdownMenu.Content
                align="end"
                sideOffset={6}
                className={CHANNEL_MENU}
                onClick={(e) => e.stopPropagation()}
              >
                <ChannelMenuItems kind="dropdown" actions={menuActions} />
              </DropdownMenu.Content>
            </DropdownMenu.Portal>
          </DropdownMenu.Root>
        </div>

        {isVoice && voiceUsers.length > 0 && <VoiceRoomChip since={roomSince} count={voiceUsers.length} />}
        {encrypted && (
          <span title={t('sidebar.e2ee')} className="ml-1 shrink-0 text-text-success" data-testid="voice-encrypted">
            <Lock size={13} aria-label={t('sidebar.e2ee')} />
          </span>
        )}

        {/* Unread badge and mute bell make way for the actions on hover. */}
        {unread > 0 && !active && (
          <span className="ml-1 min-w-[18px] h-[18px] px-1 rounded-[5px] text-[10px] font-bold bg-brand text-white shrink-0 flex items-center justify-center shadow animate-in fade-in zoom-in duration-150 group-hover:hidden group-focus-within:hidden">
            {unread > 99 ? '99+' : unread}
          </span>
        )}

        {isMuted && (
          <BellOff
            size={13}
            className="ml-1 text-text-muted shrink-0 group-hover:hidden group-focus-within:hidden"
            aria-label={t('sidebar.channelMuted')}
          />
        )}
      </div>
      </ContextMenu.Trigger>
      <ContextMenu.Portal>
        <ContextMenu.Content className={CHANNEL_MENU}>
          <ChannelMenuItems kind="context" actions={menuActions} />
        </ContextMenu.Content>
      </ContextMenu.Portal>
      </ContextMenu.Root>

      {isVoice && (
        <PassphraseDialog channelId={channel.id} channelName={channel.name} open={passphraseOpen} onClose={() => setPassphraseOpen(false)} />
      )}

      {canManageChannels && (
        <EditChannelModal
          serverId={serverId}
          channel={channel}
          icon={<Icon size={18} />}
          open={editing}
          onOpenChange={setEditing}
          onDelete={() => void handleDeleteChannel()}
        />
      )}

      {/* Voice Participants Tree List */}
      {isVoice && hasConnectedUsers && (
        <div className="pl-6 pr-1 py-1 space-y-1">
          {voiceUsers.map((user) => (
            <PersonContextMenu key={user.id} userId={user.id} displayName={user.name} serverId={serverId}>
              <div
                draggable={canDrag(user.id) || undefined}
                onDragStart={(e) => {
                  if (!canDrag(user.id)) return
                  draggingMember = { userId: user.id, name: user.name, fromChannelId: channel.id }
                  e.dataTransfer.effectAllowed = 'move'
                  e.dataTransfer.setData('text/plain', user.name)
                }}
                onDragEnd={() => {
                  draggingMember = null
                }}
                className={canDrag(user.id) ? 'cursor-grab active:cursor-grabbing' : undefined}
                data-testid="voice-member-drag"
              >
                <VoiceParticipantTreeItem
                  user={user}
                  inCall={isCurrentVoiceActive}
                  channelId={channel.id}
                  isSelf={Boolean(myId) && user.id.toLowerCase() === myId!.toLowerCase()}
                  watching={isCurrentVoiceActive && voiceStore.watchedLives.includes(user.id)}
                  onWatchLive={() => handleWatchLive(user.id)}
                  onFocusLive={() => handleFocusLive(user.id)}
                  onStopWatching={() => voiceStore.stopWatchingLive(user.id)}
                />
              </div>
            </PersonContextMenu>
          ))}
        </div>
      )}
    </div>
  )
}

interface ChannelMenuAction {
  key: string
  icon: React.ReactNode
  label: string
  onSelect: () => void
  danger?: boolean
}

const CHANNEL_MENU =
  'z-[90] min-w-[208px] rounded-[14px] border border-bg-surface bg-bg-column p-1.5 text-text-normal shadow-[0_18px_44px_rgba(0,0,0,0.6)] outline-none'
const CHANNEL_ITEM =
  'flex h-8 cursor-pointer select-none items-center gap-2.5 rounded-lg px-2.5 text-[12.5px] font-semibold outline-none'

/** The channel menu, the same from the "⋯" button and from a right click on the row. */
function ChannelMenuItems({ kind, actions }: { kind: 'dropdown' | 'context'; actions: ChannelMenuAction[] }) {
  const Item = kind === 'dropdown' ? DropdownMenu.Item : ContextMenu.Item
  const Separator = kind === 'dropdown' ? DropdownMenu.Separator : ContextMenu.Separator
  return (
    <>
      {actions.map((a) => (
        <Fragment key={a.key}>
          {a.danger && <Separator className="my-1.5 mx-1 h-px bg-line" />}
          <Item
            onSelect={a.onSelect}
            className={`${CHANNEL_ITEM} ${
              a.danger
                ? 'text-text-danger data-[highlighted]:bg-text-danger/12'
                : 'data-[highlighted]:bg-bg-surface data-[highlighted]:text-white'
            }`}
          >
            <span className={a.danger ? 'shrink-0' : 'shrink-0 text-text-muted'}>{a.icon}</span>
            {a.label}
          </Item>
        </Fragment>
      ))}
    </>
  )
}

/** Voice channel icon: audio bars, in the size and colour of the other channel icons. */
function VoiceChannelIcon({ size = 18, className }: { size?: number; className?: string }) {
  return (
    <svg width={size} height={size} viewBox="0 0 120 120" fill="currentColor" aria-hidden className={className}>
      <rect x="14" y="44" width="12" height="32" rx="6" />
      <rect x="38" y="20" width="12" height="80" rx="6" />
      <rect x="62" y="36" width="12" height="48" rx="6" />
      <rect x="86" y="28" width="12" height="64" rx="6" />
    </svg>
  )
}

/** How long a click on someone live waits for a second one (a double click opens their live). */
const PROFILE_CLICK_DELAY_MS = 250

export function VoiceParticipantTreeItem({
  user,
  inCall,
  onWatchLive,
  onFocusLive,
  onStopWatching,
  channelId,
  watching = false,
  isSelf = false,
}: {
  user: VoiceTreeUser
  inCall: boolean
  onWatchLive: () => void
  /** Put their live, which I already receive, on the stage. Defaults to `onWatchLive`. */
  onFocusLive?: () => void
  onStopWatching?: () => void
  /** The voice channel they are in (for the picture of their live). */
  channelId?: string
  /** I am watching their live. */
  watching?: boolean
  isSelf?: boolean
}) {
  const { t } = useTranslation()
  const rowRef = useRef<HTMLDivElement>(null)
  const [previewAnchor, setPreviewAnchor] = useState<{ top: number; left: number } | null>(null)
  const closeTimer = useRef<ReturnType<typeof setTimeout> | null>(null)
  const iAmDeafened = useVoiceStore((s) => s.isDeafened)
  // Deafened, I hear no one: no purple ring for their soundboard either (my own stays).
  const sound = useSoundboardActivity((s) => (isSelf || !iAmDeafened ? s.activity[user.id] : undefined))
  const speaking = user.isSpeaking && !user.isMuted && !user.isDeafened

  useEffect(() => () => {
    if (closeTimer.current) clearTimeout(closeTimer.current)
  }, [])

  // The card opens on the person (not only the AO VIVO flag) and stays while the pointer
  // goes over to it, so its button can be clicked.
  function keepPreview() {
    if (closeTimer.current) clearTimeout(closeTimer.current)
    closeTimer.current = null
  }
  function showPreview() {
    keepPreview()
    if (!user.isScreenSharing || !rowRef.current) return
    const rect = rowRef.current.getBoundingClientRect()
    setPreviewAnchor({ top: rect.top + rect.height / 2, left: rect.right + 10 })
  }
  function hidePreviewSoon() {
    keepPreview()
    closeTimer.current = setTimeout(() => setPreviewAnchor(null), 180)
  }

  // A click opens their profile. On someone live it waits a moment: a double click opens
  // their live instead.
  const openProfile = useProfileModalStore((s) => s.openProfile)
  const profileTimer = useRef<ReturnType<typeof setTimeout> | null>(null)
  useEffect(() => () => {
    if (profileTimer.current) clearTimeout(profileTimer.current)
  }, [])
  function handleClick(e: React.MouseEvent) {
    // Clicks in the live's card (a portal) reach here through React: not on the row itself.
    if (e.detail > 1 || !rowRef.current?.contains(e.target as Node)) return
    if (profileTimer.current) clearTimeout(profileTimer.current)
    if (!user.isScreenSharing) {
      openProfile(user.id)
      return
    }
    profileTimer.current = setTimeout(() => {
      profileTimer.current = null
      setPreviewAnchor(null)
      openProfile(user.id)
    }, PROFILE_CLICK_DELAY_MS)
  }

  return (
    <div
      ref={rowRef}
      onMouseEnter={showPreview}
      onMouseLeave={hidePreviewSoon}
      onClick={handleClick}
      // Double click on someone live (the row or its AO VIVO flag): open their live.
      onDoubleClick={
        user.isScreenSharing
          ? () => {
              if (profileTimer.current) clearTimeout(profileTimer.current)
              profileTimer.current = null
              setPreviewAnchor(null)
              onWatchLive()
            }
          : undefined
      }
      data-testid="voice-tree-item"
      className="group flex items-center justify-between px-2 py-1 rounded-md hover:bg-bg-hover/50 transition-colors cursor-pointer select-none"
    >
      <div className="flex items-center gap-2 min-w-0 flex-1">
        {/* Square avatar; purple ring while their soundboard sound plays (talking shows bars at the end) */}
        <div className="relative shrink-0" title={sound ? t('sidebar.soundPlaying', { name: sound.name }) : undefined}>
          <Avatar.Root
            className={`w-6 h-6 rounded-md overflow-hidden block bg-bg-surface transition-all ${
              sound ? 'ring-2 ring-brand' : ''
            }`}
          >
            <PersonImage
              src={user.avatarUrl}
              alt={user.name}
              playing={speaking}
              className="w-full h-full object-cover"
            />
            <Avatar.Fallback className="w-full h-full flex items-center justify-center text-[10px] font-semibold text-white bg-brand">
              {user.name[0]?.toUpperCase()}
            </Avatar.Fallback>
          </Avatar.Root>
        </div>

        {/* Display name */}
        <span
          className={`text-xs truncate transition-colors ${
            speaking ? 'text-text-primary font-semibold' : 'text-text-secondary group-hover:text-white'
          }`}
        >
          {user.name}
        </span>
      </div>

      {/* Right icons: talking (mini equalizer), game, screen sharing, muted, deafened. The bars come
          first: they blink on and off while talking, and on the left they grow into free space
          instead of pushing the other icons around. */}
      <div className="flex items-center gap-1.5 shrink-0 text-text-muted">
        {speaking && <SpeakingBars className="shrink-0" />}
        {user.game && <VoiceGameBadge game={user.game} userId={user.id} />}
        {user.isScreenSharing && (
          <>
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation()
                setPreviewAnchor(null)
                onWatchLive()
              }}
              onFocus={showPreview}
              onBlur={hidePreviewSoon}
              aria-label={t('sidebar.watchLive', { name: user.name })}
              className="px-1.5 py-0.5 text-[9px] font-black uppercase rounded bg-danger hover:bg-danger-hover text-white tracking-wide shadow-xs cursor-pointer transition-colors"
            >
              {t('sidebar.live')}
            </button>
            {previewAnchor && (
              <LiveHoverCard
                channelId={channelId}
                userId={user.id}
                name={user.name}
                avatarUrl={user.avatarUrl}
                subtitle={user.game?.game ?? t('watch.streamingNow')}
                track={user.screenTrack}
                watching={watching}
                isSelf={isSelf}
                inCall={inCall}
                anchor={previewAnchor}
                onWatch={() => {
                  setPreviewAnchor(null)
                  onWatchLive()
                }}
                onStopWatching={() => {
                  setPreviewAnchor(null)
                  onStopWatching?.()
                }}
                onFocus={() => {
                  setPreviewAnchor(null)
                  ;(onFocusLive ?? onWatchLive)()
                }}
                onPointerEnter={keepPreview}
                onPointerLeave={hidePreviewSoon}
              />
            )}
          </>
        )}
        {user.isVideoOn && (
          <span title={t('sidebar.cameraOnTip')} aria-label={t('sidebar.cameraOnTip')} data-testid="camera-on-icon" className="flex text-text-muted">
            <Video size={14} />
          </span>
        )}
        {user.isServerMuted ? (
          // Red mic with a small shield: a moderator did it, the person can't turn it back on.
          <span
            title={t('sidebar.mutedByMod')}
            aria-label={t('sidebar.mutedByMod')}
            data-testid="server-muted-icon"
            className="relative flex text-danger"
          >
            <MicOff size={14} />
            <ShieldCheck
              size={9}
              strokeWidth={2.5}
              className="absolute -right-[3px] -bottom-[3px] fill-bg-column text-danger"
              aria-hidden
            />
          </span>
        ) : (
          user.isMuted && (
            <span title={t('sidebar.mutedTip')} className="text-text-muted">
              <MicOff size={14} />
            </span>
          )
        )}
        {user.isDeafened && (
          <span title={t('sidebar.deafenedTip')} className="text-danger">
            <Headphones size={14} />
          </span>
        )}
      </div>
    </div>
  )
}

function MenuItem({
  icon,
  label,
  onClick,
  danger = false,
  highlight = false,
}: {
  icon: React.ReactNode
  label: string
  onClick: () => void
  danger?: boolean
  highlight?: boolean
}) {
  return (
    <DropdownMenu.Item
      onSelect={onClick}
      className={`flex items-center justify-between px-2.5 py-2 rounded text-xs font-semibold cursor-pointer outline-none transition-colors ${
        danger
          ? 'text-danger hover:bg-danger hover:text-white'
          : highlight
          ? 'text-brand hover:bg-brand hover:text-white'
          : 'text-text-normal hover:bg-brand hover:text-white'
      }`}
    >
      <span>{label}</span>
      {icon}
    </DropdownMenu.Item>
  )
}

function EmptySidebar() {
  const { t } = useTranslation()
  return (
    <div className="flex flex-col h-full items-center justify-center p-4" style={{ background: 'var(--color-bg-secondary)' }}>
      <p className="text-sm text-center" style={{ color: 'var(--color-text-muted)' }}>{t('sidebar.selectServer')}</p>
    </div>
  )
}

function LoadingSidebar() {
  return (
    <div className="flex flex-col h-full" style={{ background: 'var(--color-bg-secondary)' }}>
      <div className="h-12 animate-pulse" style={{ background: 'var(--color-bg-tertiary)' }} />
    </div>
  )
}
