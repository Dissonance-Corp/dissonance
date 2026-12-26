import { useState, type ReactNode } from 'react'
import { useToggleBlock } from '@/hooks/useBlocks'
import * as ContextMenu from '@radix-ui/react-context-menu'
import { useNavigate } from 'react-router-dom'
import {
  ChevronRight,
  Copy,
  Eye,
  LogOut,
  MessageSquare,
  Mic,
  MicOff,
  Ban,
  Clock,
  PhoneOff,
  Shield,
  ArrowRightLeft,
  AudioLines,
  Tag,
  User,
  UserPlus,
} from 'lucide-react'
import { useAuth } from '@/hooks/useAuth'
import { useFriends, useSendFriendRequest } from '@/hooks/useFriends'
import { useCreateConversation } from '@/hooks/useConversations'
import { useServerDetail, type ServerDetail } from '@/hooks/useServers'
import { useDisconnectFromVoice, useMoveToVoice, useSetVoiceMute } from '@/hooks/useMemberOverview'
import { useProfileModalStore } from '@/stores/profileModalStore'
import { usePresenceStore } from '@/stores/presenceStore'
import { useVoiceStore } from '@/stores/voiceStore'
import { isSilenced, useVoiceVolumeStore, volumeOf } from '@/stores/voiceVolumeStore'
import { VolumeSlider } from '@/components/ui/VolumeSlider'
import {
  canModerateVoice,
  canViewModeration,
  removalBlockReason,
  roleAssignBlockReason,
  serverRoleAccess,
  voiceModerationBlockReason,
} from '@/lib/roleAccess'
import { PERMISSIONS, hasPermission } from '@/lib/permissions'
import { errorMessage, translateApiError } from '@/lib/apiErrors'
import { toast } from '@/stores/toastStore'
import { ConfirmRemove, MemberModView } from '@/components/settings/MemberModView'
import { MemberRolesDialog } from '@/components/settings/RolesSettings'
import { useTranslation } from 'react-i18next'
import { TimeoutDialog } from '@/components/settings/TimeoutDialog'
import { activeTimeout } from '@/lib/timeouts'
import { isGuestTab } from '@/lib/guestSession'

const CONTENT =
  'z-[90] min-w-[208px] rounded-[14px] border border-bg-surface bg-bg-column p-1.5 text-text-normal shadow-[0_18px_44px_rgba(0,0,0,0.6)] outline-none'
const ITEM =
  'flex h-8 cursor-pointer select-none items-center gap-2.5 rounded-lg px-2.5 text-[12.5px] font-semibold outline-none data-[highlighted]:bg-bg-surface data-[disabled]:cursor-not-allowed data-[disabled]:opacity-40'
const ICON = 'shrink-0 text-text-muted'
const DANGER = `${ITEM} text-text-danger data-[highlighted]:bg-text-danger/12`
const SEPARATOR = 'my-1.5 mx-1 h-px bg-line'

type Dialog = 'roles' | 'mod' | 'kick' | 'ban' | 'timeout' | null

/**
 * Right-click menu on a person (voice list, member list): my volume for them, profile, message,
 * friend request and, for whoever moderates the server, a "Moderação ›" submenu with roles, the
 * moderator view, silencing for everyone and disconnecting from the call, kick and ban. Nothing
 * here appears for actions I am not allowed to do.
 */
export function PersonContextMenu({
  userId,
  displayName,
  serverId = null,
  children,
}: {
  userId: string
  displayName: string
  /** The server the person is shown in; without it there is no moderation submenu. */
  serverId?: string | null
  children: ReactNode
}) {
  const [dialog, setDialog] = useState<Dialog>(null)
  // The menu body and the dialogs only mount while open: a closed menu on every row of a
  // list costs nothing (no queries per row).
  return (
    <>
      <ContextMenu.Root modal={false}>
        <ContextMenu.Trigger asChild>{children}</ContextMenu.Trigger>
        <ContextMenu.Portal>
          <ContextMenu.Content className={CONTENT} aria-label={`Ações para ${displayName}`}>
            <MenuBody userId={userId} displayName={displayName} serverId={serverId} onDialog={setDialog} />
          </ContextMenu.Content>
        </ContextMenu.Portal>
      </ContextMenu.Root>
      {dialog && serverId && (
        <PersonDialogs dialog={dialog} userId={userId} serverId={serverId} onClose={() => setDialog(null)} />
      )}
    </>
  )
}

/** Server, member and my access in it, for the moderation entries and dialogs. */
function useModeration(userId: string, serverId: string | null) {
  const { currentUser } = useAuth()
  const { data: server } = useServerDetail(serverId)
  const id = userId.toLowerCase()
  const member = server?.members?.find((m) => m.userId.toLowerCase() === id)
  const access = server ? serverRoleAccess(server, currentUser?.id) : null
  return { server, member, access, myId: currentUser?.id }
}

/**
 * The server's voice channels, in the order the channel list shows them. A channel can come
 * both in `channels` and in its category: each one once.
 */
function serverVoiceChannels(server: ServerDetail) {
  const all = [...(server.channels ?? []), ...(server.categories ?? []).flatMap((c) => c.channels ?? [])]
  const seen = new Set<string>()
  return all.filter((c) => {
    const id = c.id.toLowerCase()
    if (c.type !== 'voice' || seen.has(id)) return false
    seen.add(id)
    return true
  })
}

/** Whether `channelId` is one of the server's voice channels. */
function isServerVoiceChannel(server: ServerDetail, channelId: string | null | undefined) {
  if (!channelId) return false
  const id = channelId.toLowerCase()
  return serverVoiceChannels(server).some((c) => c.id.toLowerCase() === id)
}

function MenuBody({
  userId,
  displayName,
  serverId,
  onDialog,
}: {
  userId: string
  displayName: string
  serverId: string | null
  onDialog: (dialog: Dialog) => void
}) {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const { data: friends } = useFriends()
  const sendFriendRequest = useSendFriendRequest()
  const createConversation = useCreateConversation()
  const openProfile = useProfileModalStore((s) => s.openProfile)
  const { server, member, access, myId } = useModeration(userId, serverId)
  const blocking = useToggleBlock(userId, displayName)

  const id = userId.toLowerCase()
  const isSelf = myId?.toLowerCase() === id
  // My volume for them only matters when they are in my call.
  const inMyCall = useVoiceStore((s) => s.isConnected && s.participants.some((p) => !p.isLocal && p.identity.toLowerCase() === id))
  const volume = useVoiceVolumeStore((s) => volumeOf(id, s))
  const silenced = useVoiceVolumeStore((s) => isSilenced(id, s))
  const setVolume = useVoiceVolumeStore((s) => s.setVolume)
  const toggleSilenced = useVoiceVolumeStore((s) => s.toggleSilenced)
  const isFriend = (friends ?? []).some((f) => f.id.toLowerCase() === id)
  const guest = isGuestTab()

  // Where they are talking right now, from presence (I may not be in that call).
  const theirVoiceChannel = usePresenceStore((s) => (s.onlineUsers[id] ?? s.onlineUsers[userId])?.voiceChannelId)
  const setVoiceMute = useSetVoiceMute()
  const disconnectFromVoice = useDisconnectFromVoice()
  const moveToVoice = useMoveToVoice()

  const target = !!server && !!member && !!access && !isSelf
  const showRemoval = target && canViewModeration(access!)
  // "Roles" only when the server would accept at least one role change for this person.
  const showRoles =
    target &&
    (server!.roles ?? []).some((r) => !r.isDefault && roleAssignBlockReason(server!, r, member!, access!, myId) === null)
  const showVoice = target && canModerateVoice(access!)
  const blocked = showRemoval ? removalBlockReason(server!, member!, access!, myId) : null
  const can = (bit: number) => !!access && (access.isOwner || hasPermission(access.myPermissions, bit))
  const showMute = showVoice && can(PERMISSIONS.muteMembers)
  // Only while they are in one of this server's calls.
  const showDisconnect = showVoice && can(PERMISSIONS.moveMembers) && isServerVoiceChannel(server!, theirVoiceChannel)
  const muteBlocked = showMute ? voiceModerationBlockReason(server!, member!, access!, myId, PERMISSIONS.muteMembers) : null
  const moveBlocked = showDisconnect
    ? voiceModerationBlockReason(server!, member!, access!, myId, PERMISSIONS.moveMembers)
    : null
  const voiceMuted = member?.voiceMuted === true
  const timedOut = activeTimeout(member?.timedOutUntil) !== null
  // No empty submenu (e.g. only "Desconectar membros" while they are not in a call).
  const showModeration = showRemoval || showRoles || showMute || showDisconnect

  async function toggleVoiceMute() {
    try {
      await setVoiceMute.mutateAsync({ serverId: server!.id, userId: member!.userId, muted: !voiceMuted })
      toast.success(
        t(voiceMuted ? 'person.canSpeak' : 'person.mutedInCalls', { name: displayName }),
        voiceMuted ? undefined : t('person.mutedHint')
      )
    } catch (err) {
      toast.error(
        t('person.muteFailed'),
        translateApiError(err instanceof Error ? err.message : null, t('common.tryAgainSentence'))
      )
    }
  }

  async function disconnect() {
    try {
      await disconnectFromVoice.mutateAsync({ serverId: server!.id, userId: member!.userId })
      toast.success(t('person.leftCall', { name: displayName }))
    } catch (err) {
      toast.error(
        t('person.disconnectFailed'),
        translateApiError(err instanceof Error ? err.message : null, t('common.tryAgainSentence'))
      )
    }
  }

  // The other rooms of the server they can be moved to.
  const otherRooms = showDisconnect
    ? serverVoiceChannels(server!).filter((c) => c.id.toLowerCase() !== theirVoiceChannel?.toLowerCase())
    : []

  async function moveTo(channel: { id: string; name: string }) {
    try {
      await moveToVoice.mutateAsync({ serverId: server!.id, userId: member!.userId, channelId: channel.id })
      toast.success(t('person.moved', { name: displayName, channel: channel.name }))
    } catch (err) {
      toast.error(
        t('person.moveFailed'),
        translateApiError(err instanceof Error ? err.message : null, t('common.tryAgainSentence'))
      )
    }
  }

  async function openConversation() {
    try {
      const res = await createConversation.mutateAsync(userId)
      navigate(`/app/dm/${res.data.id}`)
    } catch (err) {
      toast.error(t('moderation.openDmFailed'), translateApiError(errorMessage(err), t('common.tryAgainSentence')))
    }
  }

  async function addFriend() {
    try {
      await sendFriendRequest.mutateAsync(userId)
      toast.success(t('person.requestSent', { name: displayName }))
    } catch (err) {
      toast.error(
        t('person.requestFailed'),
        translateApiError(err instanceof Error ? err.message : null, t('common.tryAgainSentence'))
      )
    }
  }

  async function copyId() {
    try {
      await navigator.clipboard.writeText(userId)
      toast.success(t('moderation.idCopied'))
    } catch {
      toast.error(t('moderation.copyIdFailed'))
    }
  }

  return (
    <>
      {inMyCall && !isSelf && (
        <>
          {/* Plain block, not an item: dragging the slider must not close the menu. */}
          <div className="px-1 pt-1 pb-1.5" onKeyDown={(e) => e.stopPropagation()}>
            {/* The slider shows its own speaker icon and percentage. */}
            <VolumeSlider
              className={silenced ? 'opacity-50' : ''}
              value={volume}
              onValueChange={(v) => setVolume(id, v)}
              label={t('person.volumeFor', { name: displayName })}
              kind="voice"
            />
          </div>
          <ContextMenu.Item
            className={ITEM}
            onSelect={(e) => {
              e.preventDefault()
              toggleSilenced(id)
            }}
          >
            <MicOff size={15} className={silenced ? 'shrink-0 text-text-danger' : ICON} aria-hidden />
            {t(silenced ? 'person.listenAgain' : 'person.muteForMe')}
          </ContextMenu.Item>
          <ContextMenu.Separator className={SEPARATOR} />
        </>
      )}

      <ContextMenu.Item className={ITEM} onSelect={() => openProfile(userId)}>
        <User size={15} className={ICON} aria-hidden />
        {t('person.viewProfile')}
      </ContextMenu.Item>
      {/* A guest tab: friends and direct messages are at the person's home. */}
      {!isSelf && !guest && (
        <ContextMenu.Item className={ITEM} onSelect={openConversation}>
          <MessageSquare size={15} className={ICON} aria-hidden />
          {t('person.message')}
        </ContextMenu.Item>
      )}
      {!isSelf && !isFriend && !guest && (
        <ContextMenu.Item className={ITEM} onSelect={addFriend}>
          <UserPlus size={15} className={ICON} aria-hidden />
          {t('person.addFriend')}
        </ContextMenu.Item>
      )}

      <ContextMenu.Separator className={SEPARATOR} />

      {showModeration && (
        <ContextMenu.Sub>
          <ContextMenu.SubTrigger className={`${ITEM} data-[state=open]:bg-bg-surface`}>
            <Shield size={15} className={ICON} aria-hidden />
            <span className="flex-1">{t('person.moderation')}</span>
            <ChevronRight size={13} className={ICON} aria-hidden />
          </ContextMenu.SubTrigger>
          <ContextMenu.Portal>
            <ContextMenu.SubContent className={`${CONTENT} min-w-[188px]`} sideOffset={6} alignOffset={-6}>
              {showRoles && (
                <ContextMenu.Item className={ITEM} onSelect={() => onDialog('roles')}>
                  <Tag size={15} className={ICON} aria-hidden />
                  {t('serverSettings.tabs.roles')}
                </ContextMenu.Item>
              )}
              {showRemoval && (
                <ContextMenu.Item className={ITEM} onSelect={() => onDialog('mod')}>
                  <Eye size={15} className={ICON} aria-hidden />
                  {t('moderation.title')}
                </ContextMenu.Item>
              )}
              {(showMute || showDisconnect) && (
                <>
                  {(showRoles || showRemoval) && <ContextMenu.Separator className={SEPARATOR} />}
                  {showMute && (
                    <ContextMenu.Item
                      className={ITEM}
                      disabled={!!muteBlocked || setVoiceMute.isPending}
                      title={muteBlocked ?? undefined}
                      onSelect={toggleVoiceMute}
                    >
                      {voiceMuted ? (
                        <Mic size={15} className={ICON} aria-hidden />
                      ) : (
                        <MicOff size={15} className={ICON} aria-hidden />
                      )}
                      {t(voiceMuted ? 'person.unmuteAll' : 'person.muteAll')}
                    </ContextMenu.Item>
                  )}
                  {showDisconnect && (
                    <ContextMenu.Item
                      className={ITEM}
                      disabled={!!moveBlocked || disconnectFromVoice.isPending}
                      title={moveBlocked ?? undefined}
                      onSelect={disconnect}
                    >
                      <PhoneOff size={15} className={ICON} aria-hidden />
                      {t('person.disconnect')}
                    </ContextMenu.Item>
                  )}
                  {showDisconnect && otherRooms.length > 0 && (
                    <ContextMenu.Sub>
                      <ContextMenu.SubTrigger
                        className={`${ITEM} data-[state=open]:bg-bg-surface`}
                        disabled={!!moveBlocked || moveToVoice.isPending}
                        title={moveBlocked ?? undefined}
                      >
                        <ArrowRightLeft size={15} className={ICON} aria-hidden />
                        <span className="flex-1">{t('person.moveTo')}</span>
                        <ChevronRight size={13} className={ICON} aria-hidden />
                      </ContextMenu.SubTrigger>
                      <ContextMenu.Portal>
                        <ContextMenu.SubContent
                          className={`${CONTENT} min-w-[176px] max-h-[320px] overflow-y-auto`}
                          sideOffset={6}
                          alignOffset={-6}
                        >
                          {otherRooms.map((room) => (
                            <ContextMenu.Item key={room.id} className={ITEM} onSelect={() => moveTo(room)}>
                              <AudioLines size={15} className={ICON} aria-hidden />
                              <span className="truncate">{room.name}</span>
                            </ContextMenu.Item>
                          ))}
                        </ContextMenu.SubContent>
                      </ContextMenu.Portal>
                    </ContextMenu.Sub>
                  )}
                </>
              )}
              {showRemoval && (
                <>
                  <ContextMenu.Separator className={SEPARATOR} />
                  <ContextMenu.Item
                    className={DANGER}
                    disabled={!!blocked}
                    title={blocked ?? undefined}
                    onSelect={() => onDialog('timeout')}
                  >
                    <Clock size={15} className="shrink-0" aria-hidden />
                    {t(timedOut ? 'moderation.timeout.manage' : 'moderation.timeout.menu')}
                  </ContextMenu.Item>
                  <ContextMenu.Item
                    className={DANGER}
                    disabled={!!blocked}
                    title={blocked ?? undefined}
                    onSelect={() => onDialog('kick')}
                  >
                    <LogOut size={15} className="shrink-0" aria-hidden />
                    {t('moderation.kickAction')}
                  </ContextMenu.Item>
                  <ContextMenu.Item
                    className={DANGER}
                    disabled={!!blocked}
                    title={blocked ?? undefined}
                    onSelect={() => onDialog('ban')}
                  >
                    <Ban size={15} className="shrink-0" aria-hidden />
                    {t('moderation.banAction')}
                  </ContextMenu.Item>
                </>
              )}
            </ContextMenu.SubContent>
          </ContextMenu.Portal>
        </ContextMenu.Sub>
      )}
      {!isSelf && (
        <ContextMenu.Item className={blocking.blocked ? ITEM : DANGER} disabled={blocking.pending} onSelect={() => void blocking.toggle()}>
          <Ban size={15} className={blocking.blocked ? ICON : 'shrink-0'} aria-hidden />
          {t(blocking.blocked ? 'block.undo' : 'block.action')}
        </ContextMenu.Item>
      )}
      <ContextMenu.Item className={ITEM} onSelect={copyId}>
        <Copy size={15} className={ICON} aria-hidden />
        {t('person.copyId')}
      </ContextMenu.Item>
    </>
  )
}

function PersonDialogs({
  dialog,
  userId,
  serverId,
  onClose,
}: {
  dialog: Exclude<Dialog, null>
  userId: string
  serverId: string
  onClose: () => void
}) {
  const { server, member, access } = useModeration(userId, serverId)
  if (!server || !member || !access) return null
  if (dialog === 'roles')
    return (
      <MemberRolesDialog
        open
        onOpenChange={(o) => !o && onClose()}
        serverId={server.id}
        server={server}
        userId={member.userId}
        access={access}
      />
    )
  if (dialog === 'timeout') return <TimeoutDialog serverId={server.id} member={member} onClose={onClose} />
  if (dialog === 'mod')
    return (
      <MemberModView
        open
        onOpenChange={(o) => !o && onClose()}
        serverId={server.id}
        server={server}
        member={member}
        access={access}
      />
    )
  return (
    <ConfirmRemove
      kind={dialog}
      serverId={server.id}
      serverName={server.name}
      member={member}
      onClose={onClose}
      onDone={onClose}
    />
  )
}
