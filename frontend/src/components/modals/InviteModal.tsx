import { useTranslation } from 'react-i18next'
import { useEffect, useMemo, useState } from 'react'
import { useNavigate } from 'react-router-dom'
import * as Dialog from '@radix-ui/react-dialog'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import { X, Search, Hash, Volume2, ShieldAlert, Users, UserPlus } from 'lucide-react'
import { apiFetch, useCreateInvite, type Channel } from '@/hooks/useServers'
import { useFriends, type FriendUser } from '@/hooks/useFriends'
import { toast } from '@/stores/toastStore'

type SendState = 'sending' | 'sent'

interface Props {
  open: boolean
  onClose: () => void
  serverId: string
  serverName?: string
  /** The server's "geral", where accepted invites land. Only used as a label. */
  channel?: Channel | null
  /** Owner, or a role with "manage invites" (same rule as the backend). */
  canInvite: boolean
  /** Friends already in the server get no "Convidar" button. */
  memberIds: string[]
}

export function InviteModal({ open, onClose, serverId, serverName, channel, canInvite, memberIds }: Props) {
  const { t } = useTranslation()
  const createInvite = useCreateInvite()
  const navigate = useNavigate()
  const { data: friends = [], isLoading: friendsLoading } = useFriends()
  const [code, setCode] = useState<string | null>(null)
  const [copied, setCopied] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [query, setQuery] = useState('')
  const [sent, setSent] = useState<Record<string, SendState>>({})

  const link = code ? `${window.location.origin}/app/invite/${code}` : null

  function generate() {
    setError(null)
    createInvite
      .mutateAsync({ serverId })
      .then((invite) => setCode(invite.code))
      .catch((err: { status?: number }) => {
        console.error('Falha ao gerar convite', err)
        setError(t('invite.genFailed'))
      })
  }

  useEffect(() => {
    if (open && canInvite && !code && !createInvite.isPending) generate()
    if (!open) {
      setCode(null)
      setCopied(false)
      setError(null)
      setQuery('')
      setSent({})
    }
    // Only when the modal opens or the server changes: also watching `code` and the
    // mutation would mint a new invite after every render.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, serverId, canInvite])

  const members = useMemo(() => new Set(memberIds.map((id) => id.toLowerCase())), [memberIds])
  const visibleFriends = useMemo(() => {
    const q = query.trim().toLowerCase()
    if (!q) return friends
    return friends.filter(
      (f) => f.displayName.toLowerCase().includes(q) || (f.username ?? '').toLowerCase().includes(q)
    )
  }, [friends, query])

  async function copyLink() {
    if (!link) return
    try {
      await navigator.clipboard.writeText(link)
    } catch {
      toast.error(t('invite.copyFailed'), t('invite.copyFailedHint'))
      return
    }
    setCopied(true)
    toast.success(t('invite.copied'), t('invite.copiedHint'))
    setTimeout(() => setCopied(false), 2000)
  }

  // The invite goes out as a direct message with the server link.
  async function inviteFriend(friend: FriendUser) {
    if (!link) return
    setSent((s) => ({ ...s, [friend.id]: 'sending' }))
    try {
      const conversation = await apiFetch<{ id: string }>('/api/dm', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ userId: friend.id }),
      })
      await apiFetch(`/api/dm/${conversation.id}/messages`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          content: serverName ? t('invite.message', { server: serverName, link }) : t('invite.messageNoName', { link }),
        }),
      })
      setSent((s) => ({ ...s, [friend.id]: 'sent' }))
    } catch (err) {
      console.error('Falha ao enviar convite', err)
      setSent((s) => {
        const next = { ...s }
        delete next[friend.id]
        return next
      })
      toast.error(t('invite.sendFailed'), t('invite.sendFailedHint', { name: friend.displayName }))
    }
  }

  // The friends screen lives at /app/dm (DmPage without a conversation).
  function goToFriends() {
    onClose()
    navigate('/app/dm')
  }

  const ChannelIcon = channel?.type === 'voice' ? Volume2 : Hash

  return (
    <Dialog.Root open={open} onOpenChange={(v) => { if (!v) onClose() }}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-40 bg-black/70 backdrop-blur-xs" />
        <Dialog.Content className="fixed z-50 top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 w-[calc(100%-2rem)] max-w-md max-h-[85vh] flex flex-col rounded-lg shadow-2xl bg-bg-surface text-text-normal border border-bg-secondary outline-none">
          <div className="flex items-start justify-between gap-3 px-5 pt-5">
            <div className="min-w-0">
              <Dialog.Title className="text-base font-bold text-text-primary truncate">
                {t('invite.title', { server: serverName || t('invite.theServer') })}
              </Dialog.Title>
              {canInvite && channel && (
                <Dialog.Description className="flex items-center gap-1 text-xs text-text-muted mt-1">
                  {t('invite.landIn')}
                  <ChannelIcon size={13} className="shrink-0" />
                  <span className="truncate">{channel.name}</span>
                </Dialog.Description>
              )}
            </div>
            <Dialog.Close asChild>
              <button
                className="flex items-center justify-center size-8 shrink-0 rounded text-text-muted hover:text-text-primary hover:bg-bg-active transition-colors cursor-pointer"
                aria-label={t('common.close')}
              >
                <X size={18} />
              </button>
            </Dialog.Close>
          </div>

          {!canInvite ? (
            <div className="px-5 pb-5 pt-4">
              <div role="alert" className="flex gap-3 rounded-lg border border-bg-active bg-bg-surface p-4">
                <ShieldAlert size={20} className="shrink-0 text-text-warning mt-0.5" />
                <div className="space-y-1">
                  <p className="text-sm font-semibold text-text-primary">{t('invite.cannot')}</p>
                  <p className="text-xs text-text-secondary leading-relaxed">
                    {/* The permission's name stands out: the sentence is split around it. */}
                    {t('invite.cannotHint', { permission: '\u0000' })
                      .split('\u0000')
                      .flatMap((part, i) => (i === 0 ? [part] : [<strong key={i}>{t('permissions.manageInvites')}</strong>, part]))}
                  </p>
                </div>
              </div>
            </div>
          ) : (
            <>
              <div className="px-5 pt-4">
                <div className="relative flex items-center">
                  <Search size={15} className="absolute left-3 text-text-muted pointer-events-none" />
                  <input
                    value={query}
                    onChange={(e) => setQuery(e.target.value)}
                    placeholder={t('invite.searchFriends')}
                    aria-label={t('invite.searchFriends')}
                    className="w-full h-9 pl-9 pr-3 rounded-md text-sm bg-bg-primary text-text-primary placeholder-text-muted outline-none border border-bg-primary focus:border-brand"
                  />
                </div>
              </div>

              <div className="flex-1 min-h-0 overflow-y-auto px-5 py-3 space-y-1">
                {friendsLoading ? (
                  <p className="text-xs text-text-muted py-6 text-center">{t('invite.loadingFriends')}</p>
                ) : friends.length === 0 ? (
                  <div className="flex flex-col items-center gap-3 py-6 text-center">
                    <Users size={28} className="text-text-muted" />
                    <div className="space-y-1">
                      <p className="text-sm font-semibold text-text-primary">{t('invite.noFriends')}</p>
                      <p className="text-xs text-text-muted">{t('invite.noFriendsHint')}</p>
                    </div>
                    <button
                      type="button"
                      onClick={goToFriends}
                      className="flex items-center justify-center gap-2 h-8 rounded px-4 text-xs font-semibold text-white bg-brand hover:bg-brand-hover transition-colors cursor-pointer"
                    >
                      <UserPlus size={14} />
                      {t('invite.addFriends')}
                    </button>
                  </div>
                ) : visibleFriends.length === 0 ? (
                  <p className="text-xs text-text-muted py-6 text-center">{t('dm.noFriendFound')}</p>
                ) : (
                  visibleFriends.map((friend) => {
                    const isMember = members.has(friend.id.toLowerCase())
                    const state = sent[friend.id]
                    return (
                      <div key={friend.id} className="flex items-center gap-3 rounded-md px-1 py-1.5 hover:bg-bg-surface">
                        <Avatar.Root className="flex size-8 shrink-0 items-center justify-center overflow-hidden rounded-full bg-brand">
                          <PersonImage src={friend.avatarUrl ?? undefined} alt="" className="size-full object-cover" />
                          <Avatar.Fallback className="text-xs font-semibold text-white">
                            {friend.displayName.charAt(0).toUpperCase()}
                          </Avatar.Fallback>
                        </Avatar.Root>
                        <div className="min-w-0 flex-1">
                          <p className="truncate text-sm font-semibold text-text-primary">{friend.displayName}</p>
                          {friend.username && <p className="truncate text-[11px] text-text-muted">{friend.username}</p>}
                        </div>
                        <button
                          type="button"
                          onClick={() => void inviteFriend(friend)}
                          disabled={isMember || !!state || !link}
                          className="flex items-center justify-center h-8 min-w-20 shrink-0 rounded px-3 text-xs font-semibold bg-bg-active text-text-primary hover:bg-border transition-colors cursor-pointer disabled:cursor-default disabled:hover:bg-bg-active disabled:text-text-muted"
                        >
                          {t(isMember ? 'invite.member' : state === 'sent' ? 'invite.sent' : state === 'sending' ? 'invite.sending' : 'invite.invite')}
                        </button>
                      </div>
                    )
                  })
                )}
              </div>

              <div className="border-t border-bg-secondary px-5 py-4 space-y-2">
                <p className="text-sm font-semibold text-text-primary">{t('invite.orLink')}</p>
                <div className="flex items-center gap-2 rounded-md bg-bg-primary p-1 pl-3">
                  <input
                    readOnly
                    value={link ?? (createInvite.isPending ? t('invite.generating') : '')}
                    onFocus={(e) => e.currentTarget.select()}
                    aria-label={t('invite.linkAria')}
                    className="flex-1 min-w-0 bg-transparent text-sm text-text-primary outline-none"
                  />
                  <button
                    onClick={copyLink}
                    disabled={!link}
                    className={`flex items-center justify-center h-8 min-w-20 rounded px-4 text-xs font-semibold text-white transition-colors cursor-pointer disabled:opacity-50 ${
                      copied ? 'bg-success' : 'bg-brand hover:bg-brand-hover'
                    }`}
                  >
                    {t(copied ? 'invite.copiedShort' : 'common.copy')}
                  </button>
                </div>
                {error ? (
                  <p role="alert" className="text-[11px] text-danger">
                    {error}{' '}
                    <button
                      type="button"
                      onClick={generate}
                      disabled={createInvite.isPending}
                      className="font-semibold text-text-link hover:underline cursor-pointer disabled:opacity-50"
                    >
                      {t('common.tryAgain')}
                    </button>
                  </p>
                ) : (
                  <p className="text-[11px] text-text-muted">{t('invite.neverExpires')}</p>
                )}
              </div>
            </>
          )}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
