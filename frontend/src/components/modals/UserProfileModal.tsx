/**
 * UserProfileModal — full profile of any user you share a friendship or server with.
 * A cover in the person's colour with the photo over it, the dates in two tiles, the most
 * played games from most to least time (the WoW character card under its game),
 * and the friends and servers in common in one row.
 */

import * as Dialog from '@radix-ui/react-dialog'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import { useNavigate, useMatch } from 'react-router-dom'
import { Ban, Crown, MessageSquare, UserPlus, Check, X, Gamepad2 } from 'lucide-react'
import { useToggleBlock } from '@/hooks/useBlocks'
import { useProfileModalStore } from '@/stores/profileModalStore'
import { useUserProfile, type ProfileGame, type ProfilePerson } from '@/hooks/useUserProfile'
import { useServerDetail } from '@/hooks/useServers'
import { useCreateConversation } from '@/hooks/useConversations'
import { useFriends, usePendingRequests, useSendFriendRequest } from '@/hooks/useFriends'
import { usePresenceStore, getStatusColor, getStatusLabel } from '@/stores/presenceStore'
import { toast } from '@/stores/toastStore'
import { StatusBadge } from '@/components/ui/StatusBadge'
import { formatPlayTime, gameIconUrl } from '@/lib/gameActivity'
import { GameIcon } from '@/components/layout/VoiceGameBadge'
import { WowCharacterLine } from '@/components/modals/WowCharacterLine'
import { WowArmoryButton } from '@/components/modals/WowArmoryButton'
import { WowCharacterList } from '@/components/modals/WowCharacterList'
import { WowAddonUpdateButton } from '@/components/modals/WowAddonUpdateButton'
import { NudgeButton } from '@/components/ui/NudgeButton'
import { errorMessage, translateApiError } from '@/lib/apiErrors'
import { dateLocale } from '@/i18n'
import { useTranslation } from 'react-i18next'
import { isGuestTab } from '@/lib/guestSession'

const DEFAULT_BANNER = '#7667F5'

function formatDate(iso: string | null | undefined): string {
  if (!iso) return ''
  const d = new Date(iso)
  if (Number.isNaN(d.getTime())) return ''
  return d.toLocaleDateString(dateLocale(), { day: 'numeric', month: 'short', year: 'numeric' })
}

export function UserProfileModal() {
  const { t } = useTranslation()
  const userId = useProfileModalStore((s) => s.userId)
  const closeProfile = useProfileModalStore((s) => s.closeProfile)

  return (
    <Dialog.Root open={userId !== null} onOpenChange={(v) => { if (!v) closeProfile() }}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[80] bg-black/70" />
        <Dialog.Content
          aria-describedby={undefined}
          className="fixed z-[80] left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 w-[min(94vw,25rem)] max-h-[90dvh] overflow-y-auto rounded-[18px] shadow-[0_0_0_1px_#2B2D33,0_24px_60px_rgba(0,0,0,.5)] bg-bg-column outline-none text-text-primary select-text"
        >
          <Dialog.Title className="sr-only">{t('profile.title')}</Dialog.Title>
          {userId && <ProfileBody userId={userId} onClose={closeProfile} />}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}

function MiniAvatar({ person, ring }: { person: ProfilePerson; ring?: boolean }) {
  return (
    <Avatar.Root
      className={`w-[22px] h-[22px] rounded-[6px] overflow-hidden block bg-bg-primary shrink-0 ${ring ? '-ml-1.5 ring-2 ring-bg-primary' : ''}`}
    >
      <PersonImage src={person.avatarUrl ?? undefined} alt="" className="w-full h-full object-cover" />
      <Avatar.Fallback className="w-full h-full flex items-center justify-center text-[10px] font-extrabold text-white bg-brand">
        {person.displayName[0]?.toUpperCase() ?? '?'}
      </Avatar.Fallback>
    </Avatar.Root>
  )
}

function Eyebrow({ children, className = '' }: { children: React.ReactNode; className?: string }) {
  return (
    <p className={`text-[10px] font-extrabold uppercase tracking-[0.1em] text-text-muted ${className}`}>{children}</p>
  )
}

/** A game: icon (the one their desktop app sent, as in a voice channel), name and play time. */
function GameRow({ game, userId }: { game: ProfileGame; userId: string }) {
  return (
    <div className="flex items-center gap-2.5" data-testid="profile-game">
      <GameIcon game={game.name} size={26} radius={8} iconUrl={game.icon ? gameIconUrl(userId, game.name) : undefined} />
      <span className="min-w-0 flex-1 truncate text-[13px] font-bold text-text-primary">{game.name}</span>
      <span className="shrink-0 text-[11.5px] font-bold tabular-nums text-text-muted">{formatPlayTime(game.totalSeconds)}</span>
    </div>
  )
}

function ProfileBody({ userId, onClose }: { userId: string; onClose: () => void }) {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const { data: profile, isLoading, isError } = useUserProfile(userId)

  const matchChannel = useMatch('/app/servers/:serverId/channels/:channelId')
  const matchServer = useMatch('/app/servers/:serverId')
  const serverId = matchChannel?.params.serverId ?? matchServer?.params.serverId ?? null
  const { data: server } = useServerDetail(serverId)

  const { data: friends = [] } = useFriends()
  const { data: pending } = usePendingRequests()
  const createConversation = useCreateConversation()
  const sendFriendRequest = useSendFriendRequest()
  const blocking = useToggleBlock(userId, profile?.displayName ?? '')

  const onlineUsers = usePresenceStore((s) => s.onlineUsers)
  const presence = onlineUsers[userId.toLowerCase()] || onlineUsers[userId]
  const status = presence?.status ?? 'offline'

  const closeButton = (
    <Dialog.Close asChild>
      <button
        aria-label={t('common.close')}
        data-fixed-dark
        className="absolute top-3 right-3 z-10 w-[30px] h-[30px] rounded-[9px] bg-bg-rail/55 hover:bg-bg-rail/80 text-text-primary flex items-center justify-center cursor-pointer"
      >
        <X size={15} />
      </button>
    </Dialog.Close>
  )

  if (isLoading) {
    return (
      <div className="relative">
        {closeButton}
        <div className="h-24 bg-brand/60 animate-pulse" />
        <div className="p-4 space-y-3">
          <div className="h-4 w-32 bg-bg-surface rounded animate-pulse" />
          <div className="h-12 w-full bg-bg-surface rounded-xl animate-pulse" />
        </div>
      </div>
    )
  }

  if (isError || !profile) {
    return (
      <div className="relative p-6 text-center">
        {closeButton}
        <p className="text-sm text-text-secondary">{t('profile.loadFailed')}</p>
      </div>
    )
  }

  const friend = friends.find((f) => f.id === profile.id)
  const isFriend = profile.isFriend || Boolean(friend)
  const requestSent =
    sendFriendRequest.isSuccess || Boolean(pending?.outgoing.some((r) => r.user.id === profile.id))
  const requestReceived = Boolean(pending?.incoming.some((r) => r.user.id === profile.id))

  const isOwner = Boolean(server && server.ownerId.toLowerCase() === profile.id.toLowerCase())
  const memberRole = server?.members.find((m) => m.userId.toLowerCase() === profile.id.toLowerCase())?.role
  const banner = profile.bannerColor ?? DEFAULT_BANNER
  const statusColor = getStatusColor(status)
  const friendsSince = profile.isFriend && profile.friendsSince ? formatDate(profile.friendsSince) : ''

  async function handleMessage() {
    try {
      const conv = await createConversation.mutateAsync(profile!.id)
      onClose()
      navigate(`/app/dm/${conv.data.id}`)
    } catch (err) {
      console.error('Failed to open DM:', err)
      toast.error(t('moderation.openDmFailed'), translateApiError(errorMessage(err), t('common.tryAgainSentence')))
    }
  }

  async function handleAddFriend() {
    try {
      await sendFriendRequest.mutateAsync(profile!.id)
      toast.success(t('person.requestSent', { name: profile!.displayName }))
    } catch (err) {
      toast.error(errorMessage(err) || t('person.requestFailed'))
    }
  }

  return (
    <div className="relative">
      {closeButton}
      <div
        className="h-24"
        style={{
          background: `radial-gradient(circle at 85% 20%, rgba(255,255,255,.18), transparent 40%), linear-gradient(135deg, ${banner}, color-mix(in srgb, ${banner} 50%, #141518) 60%, #1B1C20)`,
        }}
      />

      <div className="px-4 pb-4">
        <div className="flex items-end gap-3 -mt-10">
          <div className="relative shrink-0">
            <Avatar.Root className="w-[84px] h-[84px] rounded-[24px] border-4 border-bg-column overflow-hidden block bg-bg-primary">
              <PersonImage always src={profile.avatarUrl} alt={profile.displayName} className="w-full h-full object-cover" />
              <Avatar.Fallback className="w-full h-full flex items-center justify-center text-3xl font-bold text-white bg-brand">
                {profile.displayName[0]?.toUpperCase() ?? '?'}
              </Avatar.Fallback>
            </Avatar.Root>
            <StatusBadge color={statusColor} surface="var(--color-bg-column)" size="lg" userId={userId} />
          </div>
          <div className="min-w-0 pb-1">
            <p className="flex items-center gap-1.5 text-xl font-black leading-tight text-text-primary">
              <span className="truncate">{profile.displayName}</span>
              {isOwner && <Crown size={15} className="text-text-warning fill-text-warning shrink-0" />}
            </p>
            <p className="mt-0.5 text-xs font-bold" style={{ color: statusColor }}>{getStatusLabel(status)}</p>
          </div>
        </div>

        {profile.playingNow && (
          <p className="mt-3 flex items-center gap-1.5 text-xs font-bold text-text-success">
            <Gamepad2 size={14} className="shrink-0" />
            <span className="truncate">{t('game.playing', { game: profile.playingNow.name })}</span>
          </p>
        )}

        {profile.bio && (
          <p className="mt-3 text-sm text-text-normal whitespace-pre-wrap break-words">{profile.bio}</p>
        )}

        <div className={`grid gap-2 mt-3.5 ${friendsSince ? 'grid-cols-2' : 'grid-cols-1'}`}>
          <div className="px-3 py-2 rounded-[11px] bg-bg-primary">
            <Eyebrow>{t('profile.memberTile')}</Eyebrow>
            <p className="mt-1 text-[13px] font-extrabold text-text-primary">{formatDate(profile.memberSince)}</p>
          </div>
          {friendsSince && (
            <div className="px-3 py-2 rounded-[11px] bg-bg-primary">
              <Eyebrow>{t('profile.friendsTile')}</Eyebrow>
              <p className="mt-1 text-[13px] font-extrabold text-text-primary">{friendsSince}</p>
            </div>
          )}
        </div>

        {server && (isOwner || memberRole) && (
          <div className="flex flex-wrap gap-1.5 mt-2.5" aria-label={t('serverSettings.tabs.roles')}>
            {isOwner && (
              <span className="flex items-center gap-1 h-6 px-2.5 rounded-[7px] text-[11.5px] font-extrabold bg-warning/15 text-text-warning">
                <Crown size={12} className="fill-text-warning" /> {t('common.owner')}
              </span>
            )}
            {memberRole && (
              <span className="flex items-center h-6 px-2.5 rounded-[7px] text-[11.5px] font-bold bg-bg-primary text-text-secondary">
                {memberRole.name}
              </span>
            )}
          </div>
        )}

        {profile.games.length > 0 && (
          <div className="mt-4">
            <Eyebrow className="mb-2">{t('profile.mostPlayed')}</Eyebrow>
            <div className="flex flex-col gap-3">
              {[...profile.games].sort((a, b) => b.totalSeconds - a.totalSeconds).map((g) => (
                <div key={g.name} className="flex flex-col gap-2.5">
                  <GameRow game={g} userId={userId} />
                  {g.character &&
                    (profile.wowCharacters && profile.wowCharacters.length > 0 ? (
                      <WowCharacterList userId={profile.id} characters={profile.wowCharacters} />
                    ) : (
                      <div className="flex flex-col gap-2">
                        <WowCharacterLine character={g.character} />
                        <WowArmoryButton userId={profile.id} />
                      </div>
                    ))}
                  {g.character && profile.isSelf && <WowAddonUpdateButton />}
                </div>
              ))}
            </div>
          </div>
        )}

        {!profile.isSelf && (profile.mutualFriends.length > 0 || profile.mutualServers.length > 0) && (
          <div className="mt-4">
            <Eyebrow className="mb-2">{t('profile.inCommon')}</Eyebrow>
            <div className="flex items-center justify-between gap-2 px-3 py-2 rounded-[11px] bg-bg-primary">
              {profile.mutualFriends.length > 0 ? (
                <span
                  className="flex min-w-0 items-center gap-2 text-xs font-bold text-text-normal"
                  title={profile.mutualFriends.map((p) => p.displayName).join(', ')}
                  data-testid="profile-mutual-friends"
                >
                  <span className="flex shrink-0 pl-1.5">
                    {profile.mutualFriends.slice(0, 3).map((p) => (
                      <MiniAvatar key={p.id} person={p} ring />
                    ))}
                  </span>
                  <span className="truncate">
                    {profile.mutualFriends.length === 1
                      ? t('profile.oneFriend')
                      : t('profile.friendsCount', { n: profile.mutualFriends.length })}
                  </span>
                </span>
              ) : (
                <span />
              )}
              {profile.mutualServers.length > 0 && (
                <span className="flex min-w-0 flex-wrap justify-end gap-1" data-testid="profile-mutual-servers">
                  {profile.mutualServers.map((s) => (
                    <span key={s.id} className="max-w-[9rem] truncate px-2 py-0.5 rounded-md bg-bg-surface text-[11px] font-bold text-text-secondary">
                      {s.name}
                    </span>
                  ))}
                </span>
              )}
            </div>
          </div>
        )}

        {profile.isSelf ? (
          <p className="mt-4 text-xs text-text-muted">{t('profile.self')}</p>
        ) : blocking.blocked ? (
          <div className="mt-4 flex items-center gap-2" data-testid="profile-blocked">
            <p className="flex-1 text-xs text-text-secondary">{t('block.profileNote', { name: profile.displayName })}</p>
            <button
              onClick={() => void blocking.toggle()}
              disabled={blocking.pending}
              className="h-[38px] px-3.5 rounded-[11px] text-[13px] font-extrabold bg-bg-surface hover:bg-bg-active text-text-normal transition-colors cursor-pointer disabled:opacity-60"
            >
              {t('block.undo')}
            </button>
          </div>
        ) : (
          <div className="mt-4 flex gap-2">
            {/* A guest tab: friends and direct messages are at the person's home. */}
            {isGuestTab() ? (
              <span className="flex-1" />
            ) : isFriend ? (
              <>
                <button
                  onClick={handleMessage}
                  disabled={createConversation.isPending}
                  className="flex-1 h-[38px] px-3 rounded-[11px] text-[13px] font-extrabold bg-brand hover:bg-brand-hover text-white flex items-center justify-center gap-1.5 transition-colors cursor-pointer disabled:opacity-50"
                >
                  <MessageSquare size={15} /> {t('chat.message')}
                </button>
                <NudgeButton friendId={profile.id} friendName={profile.displayName} allowNudges={friend?.allowNudges ?? true} />
              </>
            ) : requestReceived ? (
              <p className="flex-1 text-xs text-text-secondary py-2">
                {t('profile.sentYouRequest', { name: profile.displayName })}
              </p>
            ) : (
              <>
                <button
                  onClick={handleMessage}
                  disabled={createConversation.isPending}
                  className="flex-1 h-[38px] px-3 rounded-[11px] text-[13px] font-extrabold bg-brand hover:bg-brand-hover text-white flex items-center justify-center gap-1.5 transition-colors cursor-pointer disabled:opacity-50"
                >
                  <MessageSquare size={15} /> {t('chat.message')}
                </button>
                <button
                  onClick={handleAddFriend}
                  disabled={sendFriendRequest.isPending || requestSent}
                  className="h-[38px] px-3.5 rounded-[11px] text-[13px] font-extrabold bg-bg-surface hover:bg-bg-active text-text-normal flex items-center justify-center gap-1.5 transition-colors cursor-pointer disabled:opacity-60 disabled:cursor-default"
                >
                  {requestSent ? (
                    <>
                      <Check size={14} className="text-text-success" /> {t('profile.requestSent')}
                    </>
                  ) : (
                    <>
                      <UserPlus size={14} /> {t('profile.add')}
                    </>
                  )}
                </button>
              </>
            )}
            <button
              onClick={() => void blocking.toggle()}
              disabled={blocking.pending}
              title={t('block.action')}
              aria-label={t('block.action')}
              className="size-[38px] shrink-0 rounded-[11px] bg-bg-surface hover:bg-danger hover:text-white text-text-muted flex items-center justify-center transition-colors cursor-pointer disabled:opacity-60"
            >
              <Ban size={16} />
            </button>
          </div>
        )}
      </div>
    </div>
  )
}
