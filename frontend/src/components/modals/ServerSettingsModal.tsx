/**
 * ServerSettingsModal — full-screen server settings in the "Ficha" style: a rail of
 * icons on the left, and each section under a tinted header. The profile is the
 * server's own card (cover, big icon, name) with shortcuts to the other sections.
 */

import { useEffect, useRef, useState } from 'react'
import { useNavigate } from 'react-router-dom'
import * as Dialog from '@radix-ui/react-dialog'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import {
  Ban,
  X,
  Trash2,
  AlertTriangle,
  AudioWaveform,
  Sticker as StickerIcon,
  Pencil,
  Loader2,
  Store,
  Smile,
  SmilePlus,
  Users,
  Shield,
  ShieldCheck,
  Link2,
  ChevronRight,
  Gauge,
  Lock,
  type LucideIcon,
} from 'lucide-react'
import { useServerDetail, useInvites, useDeleteInvite, useDeleteServer, useUpdateServer, memberPermissions } from '@/hooks/useServers'
import { GuestsSetting } from '@/components/settings/GuestsSetting'
import { PERMISSIONS, hasPermission } from '@/lib/permissions'
import { RolesSettings } from '@/components/settings/RolesSettings'
import { hasOwnerPowers, type RoleAccess } from '@/lib/roleAccess'
import { WelcomeSettings } from '@/components/settings/WelcomeSettings'
import { EmojiSettings } from '@/components/settings/EmojiSettings'
import { SoundboardSettings } from '@/components/settings/SoundboardSettings'
import { StickerSettings } from '@/components/settings/StickerSettings'
import { MembersSettings } from '@/components/settings/MembersSettings'
import { BansSettings } from '@/components/settings/BansSettings'
import { AutoModSettings } from '@/components/settings/AutoModSettings'
import { autoModAccess, useAutoModSettings } from '@/hooks/useAutoMod'
import { TransferOwnership } from '@/components/settings/TransferOwnership'
import { PlanSettings, PLAN_COLOR } from '@/components/settings/PlanSettings'
import { usePlan } from '@/hooks/usePlan'
import { errorMessage, translateApiError } from '@/lib/apiErrors'
import { parsePlanLimit } from '@/lib/plans'
import { SettingsBody, SettingsHeader, SETTINGS_CARD, SETTINGS_COLUMN, SETTINGS_COVER } from '@/components/settings/SettingsPage'
import { RailDivider, RailKey, SettingsRail } from '@/components/settings/SettingsRail'
import { useAuth } from '@/hooks/useAuth'
import { usePresence } from '@/hooks/usePresence'
import { toast } from '@/stores/toastStore'
import { optimizeImage } from '@/lib/imageOptimize'
import { useTranslation } from 'react-i18next'
import { dateLocale } from '@/i18n'

interface Props {
  open: boolean
  onClose: () => void
  serverId: string
  /** Open on this section (the server menu's "Revisar mensagens"). */
  initialTab?: ServerSettingsTab
  /**
   * Opened by a member who can change nothing here: only the Plan section, which every
   * member can read and support the server from (docs/hosting-plans.md).
   */
  planOnly?: boolean
}

export type ServerSettingsTab = 'profile' | 'welcome' | 'emojis' | 'stickers' | 'soundboard' | 'members' | 'roles' | 'invites' | 'bans' | 'automod' | 'plan' | 'delete'
type Tab = ServerSettingsTab

// Labels are translation keys (serverSettings.tabs.*), read with t() where drawn.
const TABS: Record<Tab, { label: string; icon: LucideIcon; color: string }> = {
  profile: { label: 'serverSettings.tabs.profile', icon: Store, color: '#7667F5' },
  welcome: { label: 'serverSettings.tabs.welcome', icon: Smile, color: '#35C98A' },
  emojis: { label: 'serverSettings.tabs.emojis', icon: SmilePlus, color: '#F4B942' },
  stickers: { label: 'serverSettings.tabs.stickers', icon: StickerIcon, color: '#FF7EB6' },
  soundboard: { label: 'serverSettings.tabs.soundboard', icon: AudioWaveform, color: '#35C98A' },
  members: { label: 'serverSettings.tabs.members', icon: Users, color: '#28A9F5' },
  roles: { label: 'serverSettings.tabs.roles', icon: Shield, color: '#F4B942' },
  invites: { label: 'serverSettings.tabs.invites', icon: Link2, color: '#B9B1FF' },
  bans: { label: 'serverSettings.tabs.bans', icon: Ban, color: '#FF6B6E' },
  automod: { label: 'serverSettings.tabs.automod', icon: ShieldCheck, color: '#35C98A' },
  plan: { label: 'serverSettings.tabs.plan', icon: Gauge, color: PLAN_COLOR },
  delete: { label: 'serverSettings.tabs.delete', icon: Trash2, color: '#FF6B6E' },
}

/** Ready-made cover gradients, start → end. */
const BANNER_PRESETS: [string, string][] = [
  ['#4E3FD0', '#98734D'],
  ['#7667F5', '#35C98A'],
  ['#F23F43', '#F4B942'],
  ['#28A9F5', '#7667F5'],
  ['#EB459E', '#7667F5'],
  ['#141518', '#3C3F48'],
]

/** The cover the server has saved, or null for the default one. */
function savedBanner(server: { bannerFrom?: string | null; bannerTo?: string | null }): [string, string] | null {
  return server.bannerFrom && server.bannerTo ? [server.bannerFrom, server.bannerTo] : null
}

const gradient = ([from, to]: [string, string]) => `linear-gradient(135deg, ${from}, ${to})`

function initials(name: string) {
  return name
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((w) => w[0]?.toUpperCase())
    .join('')
}

export function ServerSettingsModal({ open, onClose, serverId, initialTab, planOnly = false }: Props) {
  const { t } = useTranslation()
  const { data: server } = useServerDetail(serverId)
  // null until the user picks a section: then the first section they can use is shown.
  const [chosenTab, setChosenTab] = useState<Tab | null>(null)
  const { data: invites = [] } = useInvites(serverId, open && chosenTab === 'invites')
  const deleteInvite = useDeleteInvite()
  const deleteServer = useDeleteServer()
  const updateServer = useUpdateServer()
  const navigate = useNavigate()
  const { currentUser } = useAuth()
  const { isUserOnline } = usePresence()
  // Assisted moderation: its section, and the count of messages waiting for review.
  const amAccess = server ? autoModAccess(server, currentUser?.id) : null
  const { data: automod } = useAutoModSettings(serverId, open && !!amAccess && (amAccess.canManage || amAccess.canReview))
  // The hosting plan, where the instance has them (docs/hosting-plans.md): its own section,
  // and whether the cover can be changed.
  const { data: plan } = usePlan(serverId, open && !!server?.plan)
  const coverLocked = plan?.limits.customCover === false

  const [name, setName] = useState('')
  const [description, setDescription] = useState('')
  const [iconUrl, setIconUrl] = useState<string | null>(null)
  // Cover gradient [start, end]; null = the default cover.
  const [banner, setBanner] = useState<[string, string] | null>(null)
  const [uploading, setUploading] = useState(false)
  const fileInput = useRef<HTMLInputElement>(null)

  // Start from the saved values every time the modal opens (or the server finishes loading).
  useEffect(() => {
    if (open && server) {
      setName(server.name)
      setDescription(server.description ?? '')
      setIconUrl(server.iconUrl)
      setBanner(savedBanner(server))
    }
    if (open && initialTab) setChosenTab(initialTab)
    if (!open) setChosenTab(null)
    // The saved fields, not the `server` object: a refetch with the same values
    // must not wipe what the user is typing.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, server?.id, server?.name, server?.description, server?.iconUrl, server?.bannerFrom, server?.bannerTo])

  if (!server) return null

  // The owner (or a platform admin, who has every permission).
  const isOwner = hasOwnerPowers(server, currentUser?.id)
  // Same rules as the backend: permissions add up across @everyone and every role held.
  const me = server.members?.find((m) => m.userId.toLowerCase() === currentUser?.id.toLowerCase())
  const myPermissions = isOwner ? ~0 : memberPermissions(server, me)
  const myRoleIds = me?.roleIds ?? (me?.role ? [me.role.id] : [])
  const myPositions = (server.roles ?? []).filter((r) => myRoleIds.includes(r.id)).map((r) => r.position)
  const roleAccess: RoleAccess = {
    isOwner,
    isPlatformAdmin: server.viewerIsPlatformAdmin === true,
    canManageRoles: hasPermission(myPermissions, PERMISSIONS.manageRoles),
    myPermissions,
    myTopPosition: server.viewerIsPlatformAdmin ? -2 : isOwner ? -1 : myPositions.length ? Math.min(...myPositions) : null,
  }
  const canManageServer = hasPermission(myPermissions, PERMISSIONS.manageServer)
  const canManageChannels = hasPermission(myPermissions, PERMISSIONS.manageChannels)
  const canManageEmojis = hasPermission(myPermissions, PERMISSIONS.manageEmojis)
  const canManageSounds = hasPermission(myPermissions, PERMISSIONS.manageSounds)
  // Banning and the list of bans: "manage members".
  const canManageMembers = hasPermission(myPermissions, PERMISSIONS.manageMembers)
  const activeTab: Tab = planOnly
    ? 'plan'
    : (chosenTab ?? (canManageServer ? 'profile' : roleAccess.canManageRoles ? 'roles' : canManageChannels ? 'welcome' : 'roles'))

  const saved = savedBanner(server)
  const bannerChanged = banner?.[0] !== saved?.[0] || banner?.[1] !== saved?.[1]
  const hasChanges =
    name !== server.name || description !== (server.description ?? '') || iconUrl !== server.iconUrl || bannerChanged
  const members = server.members ?? []
  const onlineCount = members.filter((m) => isUserOnline(m.userId)).length
  const roleCount = (server.roles ?? []).filter((r) => !r.isDefault).length
  const since = server.createdAt
    ? new Date(server.createdAt).toLocaleDateString(dateLocale(), { month: 'short', year: 'numeric' })
    : null

  function resetChanges() {
    setName(server!.name)
    setDescription(server!.description ?? '')
    setIconUrl(server!.iconUrl)
    setBanner(savedBanner(server!))
  }

  async function handleSave() {
    try {
      await updateServer.mutateAsync({
        serverId,
        attrs: {
          name: name.trim(),
          description,
          icon_url: iconUrl,
          // Only when touched: back to the default cover clears both colours.
          ...(bannerChanged ? { banner_from: banner?.[0] ?? null, banner_to: banner?.[1] ?? null } : {}),
        },
      })
      toast.success(t('serverSettings.saved'))
    } catch (err) {
      console.error('Failed to update server:', err)
      // The plan's refusal says why; anything else keeps the plain notice.
      const refused = parsePlanLimit(errorMessage(err))
      toast.error(t('serverSettings.saveFailed'), refused ? translateApiError(errorMessage(err), '') : undefined)
    }
  }

  async function handleIconUpload(e: React.ChangeEvent<HTMLInputElement>) {
    const file = e.target.files?.[0]
    e.target.value = ''
    if (!file) return
    setUploading(true)
    try {
      const formData = new FormData()
      formData.append('file', await optimizeImage(file))
      const res = await fetch('/api/upload', { method: 'POST', body: formData, credentials: 'include' })
      const data = await res.json().catch(() => ({}))
      if (!res.ok || !data.attachment?.url) throw new Error(data.error ?? `HTTP ${res.status}`)
      setIconUrl(data.attachment.url)
    } catch (err) {
      console.error('Failed to upload server icon:', err)
      toast.error(t('serverSettings.uploadFailed'))
    } finally {
      setUploading(false)
    }
  }

  async function handleDeleteServer() {
    if (!window.confirm(t('serverSettings.deleteConfirm', { name: server?.name }))) return
    try {
      await deleteServer.mutateAsync(serverId)
      toast.success(t('serverSettings.deleted'))
      onClose()
      navigate('/app')
    } catch (err) {
      console.error('Failed to delete server:', err)
      toast.error(t('serverSettings.deleteFailed'))
    }
  }

  function renderRailItem(tab: Tab) {
    const { label, icon } = TABS[tab]
    const badge = tab === 'automod' && amAccess?.canReview ? (automod?.open ?? 0) : 0
    return <RailKey key={tab} icon={icon} label={t(label)} active={activeTab === tab} onClick={() => setChosenTab(tab)} badge={badge} />
  }

  // Shortcut cards on the profile page, one per other section the user can open.
  const shortcuts: { tab: Tab; subtitle: string }[] = [
    ...(canManageChannels ? [{ tab: 'welcome' as Tab, subtitle: t('serverSettings.sub.welcomeTile') }] : []),
    ...(canManageEmojis ? [{ tab: 'emojis' as Tab, subtitle: t('serverSettings.sub.emojisTile') }] : []),
    ...(canManageEmojis ? [{ tab: 'stickers' as Tab, subtitle: t('serverSettings.sub.stickersTile') }] : []),
    ...(canManageSounds ? [{ tab: 'soundboard' as Tab, subtitle: t('serverSettings.sub.soundboardTile') }] : []),
    { tab: 'members', subtitle: t('serverSettings.peopleOnline', { count: members.length, online: onlineCount }) },
    { tab: 'roles', subtitle: t('serverSettings.rolesAndPermissions', { count: roleCount }) },
    { tab: 'invites', subtitle: t('serverSettings.sub.invites') },
    ...(server.plan ? [{ tab: 'plan' as Tab, subtitle: t('serverSettings.sub.planTile') }] : []),
  ]

  return (
    <Dialog.Root open={open} onOpenChange={(v) => { if (!v) onClose() }}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-50 bg-bg-primary" />
        <Dialog.Content
          // Do not focus the first menu item on open: it would show a focus ring nobody asked for.
          onOpenAutoFocus={(e) => e.preventDefault()}
          className="fixed inset-0 z-50 flex max-md:flex-col text-text-primary outline-none"
        >
          <Dialog.Title className="sr-only">{t('serverSettings.dialogTitle')}</Dialog.Title>
          <Dialog.Description className="sr-only">{t('serverSettings.dialogDescription', { name: server.name })}</Dialog.Description>

          {/* Section rail, drawn like the server list: the first section apart, close at the end.
              On phones it becomes a row across the top. */}
          <SettingsRail className="flex max-md:w-full max-md:h-16 max-md:flex-row max-md:py-0 max-md:px-3 max-md:border-r-0 max-md:border-b max-md:overflow-x-auto">
            {!planOnly && (
              <>
                {canManageServer && (
                  <>
                    {renderRailItem('profile')}
                    <RailDivider />
                  </>
                )}
                {canManageChannels && renderRailItem('welcome')}
                {canManageEmojis && renderRailItem('emojis')}
                {canManageEmojis && renderRailItem('stickers')}
                {canManageSounds && renderRailItem('soundboard')}
                {renderRailItem('members')}
                {renderRailItem('roles')}
                {renderRailItem('invites')}
                {canManageMembers && renderRailItem('bans')}
                {amAccess && (amAccess.canManage || amAccess.canReview) && renderRailItem('automod')}
              </>
            )}
            {server.plan && renderRailItem('plan')}
            <span className="flex-1" />
            <RailKey icon={X} label={t('common.closeEsc')} close />
          </SettingsRail>

          {/* Section content */}
          <div className="min-h-0 flex-1 overflow-y-auto bg-bg-primary">
            {activeTab === 'profile' && (
              <>
                <h2 className="sr-only">{t('serverSettings.tabs.profile')}</h2>
                {/* Cover: the server's two-colour gradient (the brand one by default). Its colours
                    are picked on the cover itself; the icon is changed by clicking it (below). */}
                <div
                  className={`relative ${SETTINGS_COVER} ${banner ? '' : 'bg-gradient-to-br from-[#4E3FD0] via-brand to-[#98734D]'}`}
                  style={banner ? { background: gradient(banner) } : undefined}
                >
                  {/* A plan without its own cover: the colours can't be picked (the server would refuse them). */}
                  {coverLocked && (
                    <div data-fixed-dark className="absolute top-3 right-3 md:top-4 md:right-5 flex items-center gap-1.5 rounded-xl bg-bg-rail/55 px-2.5 py-1.5 text-xs font-bold text-white backdrop-blur max-w-[calc(100%-1.5rem)]">
                      <Lock size={13} className="shrink-0" />
                      {t('serverSettings.coverLocked')}
                    </div>
                  )}
                  <div data-fixed-dark className={`absolute top-3 right-3 md:top-4 md:right-5 flex flex-wrap items-center justify-end gap-1.5 rounded-xl bg-bg-rail/55 p-1.5 backdrop-blur max-w-[calc(100%-1.5rem)] ${coverLocked ? 'hidden' : ''}`}>
                    <span className="hidden sm:block px-1.5 text-xs font-bold text-white">{t('serverSettings.coverColor')}</span>
                    {BANNER_PRESETS.map((preset) => {
                      const selected = banner?.[0] === preset[0] && banner?.[1] === preset[1]
                      return (
                        <button
                          key={preset.join()}
                          type="button"
                          onClick={() => setBanner(preset)}
                          aria-label={t('serverSettings.coverPreset', { from: preset[0], to: preset[1] })}
                          aria-pressed={selected}
                          style={{ background: gradient(preset) }}
                          className={`size-6 rounded-full transition-transform cursor-pointer ${
                            selected ? 'ring-2 ring-white ring-offset-2 ring-offset-bg-rail' : 'hover:scale-110'
                          }`}
                        />
                      )
                    })}
                    <span className="mx-0.5 h-5 w-px bg-white/25" aria-hidden="true" />
                    {/* Custom gradient: one native colour picker per end. */}
                    {[t('serverSettings.coverStart'), t('serverSettings.coverEnd')].map((label, end) => {
                      const current = (banner ?? BANNER_PRESETS[0])[end]
                      return (
                        <label
                          key={label}
                          title={label}
                          className="relative size-7 cursor-pointer rounded-lg border-2 border-white/70 hover:border-white transition-colors"
                          style={{ background: current }}
                        >
                          <input
                            type="color"
                            aria-label={label}
                            value={current.toLowerCase()}
                            onChange={(e) => {
                              const next: [string, string] = [...(banner ?? BANNER_PRESETS[0])]
                              next[end] = e.target.value.toUpperCase()
                              setBanner(next)
                            }}
                            className="absolute inset-0 size-full cursor-pointer opacity-0"
                          />
                        </label>
                      )
                    })}
                    {banner && (
                      <button
                        type="button"
                        onClick={() => setBanner(null)}
                        className="h-7 rounded-lg px-2 text-xs font-bold text-white/80 hover:bg-white/10 hover:text-white cursor-pointer"
                      >
                        {t('common.default')}
                      </button>
                    )}
                  </div>
                  {iconUrl && (
                    <button
                      type="button"
                      onClick={() => setIconUrl(null)}
                      data-fixed-dark
                      className="absolute bottom-3 right-3 md:right-5 flex h-8 items-center rounded-lg bg-bg-rail/55 px-3 text-xs font-bold text-text-danger backdrop-blur hover:bg-bg-rail/75 transition-colors cursor-pointer"
                    >
                      {t('serverSettings.removeIcon')}
                    </button>
                  )}
                  <input
                    ref={fileInput}
                    type="file"
                    accept="image/*"
                    onChange={handleIconUpload}
                    className="hidden"
                    aria-label={t('serverSettings.pickIcon')}
                  />
                </div>

                <div className={`${SETTINGS_COLUMN} pb-28`}>
                  <div className="flex items-start gap-4 md:gap-5">
                    {/* Clicking the icon picks a new one; a pencil shows on hover. */}
                    <button
                      type="button"
                      onClick={() => fileInput.current?.click()}
                      disabled={uploading}
                      title={t('serverSettings.changeIcon')}
                      aria-label={t('serverSettings.changeIcon')}
                      className="group/icon relative -mt-12 md:-mt-14 block size-24 md:size-28 shrink-0 rounded-[28px] border-[6px] border-bg-primary cursor-pointer disabled:cursor-wait outline-none focus-visible:ring-2 focus-visible:ring-brand"
                    >
                      <Avatar.Root className="flex size-full items-center justify-center overflow-hidden rounded-[22px] bg-bg-active">
                        {iconUrl && <PersonImage always src={iconUrl} alt="" className="size-full object-cover" />}
                        <Avatar.Fallback className="text-3xl font-extrabold text-white">{initials(name || server.name)}</Avatar.Fallback>
                      </Avatar.Root>
                      <span
                        className={`absolute inset-0 flex items-center justify-center rounded-[22px] bg-black/50 text-white transition-opacity ${
                          uploading ? 'opacity-100' : 'opacity-0 group-hover/icon:opacity-100 group-focus-visible/icon:opacity-100'
                        }`}
                      >
                        {uploading ? <Loader2 size={24} className="animate-spin" /> : <Pencil size={22} />}
                      </span>
                    </button>

                    <div className="min-w-0 flex-1 pt-3">
                      {/* The name is edited right in the title (the field grows with the text). */}
                      <label htmlFor="server-name" className="sr-only">{t('common.name')}</label>
                      <div className="group/name flex items-center gap-2">
                        <input
                          id="server-name"
                          value={name}
                          onChange={(e) => setName(e.target.value)}
                          maxLength={100}
                          className="[field-sizing:content] min-w-[4ch] max-w-full -ml-2 rounded-lg border border-transparent bg-transparent px-2 py-0.5 text-2xl md:text-[28px] font-extrabold text-text-primary outline-none hover:border-bg-surface focus:border-brand focus:bg-bg-rail transition-colors"
                        />
                        <Pencil size={16} className="shrink-0 text-text-muted group-focus-within/name:hidden" aria-hidden="true" />
                      </div>
                      <div className="mt-1 flex flex-wrap items-center gap-x-4 gap-y-1 text-[13px] text-text-secondary">
                        <span className="flex items-center gap-1.5">
                          <span className="size-2 rounded-full bg-success" />
                          {t('serverSettings.onlineCount', { n: onlineCount })}
                        </span>
                        <span>{t('serverSettings.membersCount', { count: members.length })}</span>
                        {since && <span>{t('serverSettings.since', { date: since })}</span>}
                      </div>
                    </div>
                  </div>

                  <div className="mt-7 grid gap-3.5 sm:grid-cols-2">
                    <div className={`sm:col-span-2 p-4 ${SETTINGS_CARD}`}>
                      <label htmlFor="server-description" className="text-sm font-extrabold text-text-primary">
                        {t('serverSettings.description')}
                      </label>
                      <p className="mt-0.5 text-xs text-text-muted">{t('serverSettings.descriptionHint')}</p>
                      <textarea
                        id="server-description"
                        rows={3}
                        value={description}
                        onChange={(e) => setDescription(e.target.value)}
                        placeholder={t('serverSettings.descriptionPlaceholder')}
                        className="mt-3 w-full px-3 py-2.5 rounded-lg bg-bg-rail text-text-primary text-sm placeholder-text-muted outline-none border border-line focus:border-brand resize-none transition-colors"
                      />
                    </div>

                    {shortcuts.map(({ tab, subtitle }) => {
                      const { label, icon: Icon, color } = TABS[tab]
                      return (
                        <button
                          key={tab}
                          type="button"
                          onClick={() => setChosenTab(tab)}
                          className={`group/tile flex items-center gap-3.5 p-4 text-left hover:border-border transition-colors cursor-pointer ${SETTINGS_CARD}`}
                        >
                          <span
                            className="flex size-10 shrink-0 items-center justify-center rounded-[10px]"
                            style={{ background: `${color}24`, color }}
                          >
                            <Icon size={19} />
                          </span>
                          <span className="min-w-0 flex-1">
                            <span className="block text-sm font-extrabold text-text-primary">{t(label)}</span>
                            <span className="block text-xs text-text-muted truncate">{subtitle}</span>
                          </span>
                          <ChevronRight size={16} className="shrink-0 text-text-muted group-hover/tile:text-text-primary" />
                        </button>
                      )
                    })}
                  </div>
                </div>

                {/* Owner only: bottom-right corner of the profile page (in the flow on phones). */}
                {isOwner && (
                  <button
                    type="button"
                    onClick={() => setChosenTab('delete')}
                    className="max-md:mx-6 max-md:mb-8 md:fixed md:bottom-6 md:right-8 flex h-10 items-center gap-2 rounded-xl bg-text-danger/10 px-4 text-sm font-bold text-text-danger hover:bg-danger hover:text-white transition-colors cursor-pointer"
                  >
                    <AlertTriangle size={16} />
                    {t('serverSettings.danger.title')}
                  </button>
                )}
              </>
            )}

            {activeTab === 'members' && (
              <MembersSettings serverId={serverId} server={server} access={roleAccess} isUserOnline={isUserOnline} />
            )}

            {activeTab === 'welcome' && <WelcomeSettings serverId={serverId} server={server} />}

            {activeTab === 'emojis' && <EmojiSettings serverId={serverId} />}
            {activeTab === 'stickers' && <StickerSettings serverId={serverId} />}
            {activeTab === 'soundboard' && <SoundboardSettings serverId={serverId} />}

            {activeTab === 'roles' && <RolesSettings serverId={serverId} server={server} access={roleAccess} />}

            {activeTab === 'invites' && (
              <>
                <SettingsHeader
                  icon={Link2}
                  color="#B9B1FF"
                  title={t('serverSettings.tabs.invites')}
                  subtitle={t('serverSettings.invites.activeLinks', { count: invites.length })}
                />
                <SettingsBody>
                  {/* Guests of other instances (docs/federation.md section 7). */}
                  {currentUser?.federation && canManageServer && <GuestsSetting server={server} />}
                  <div className={`overflow-hidden ${SETTINGS_CARD}`}>
                    <p className="px-4 pt-3 pb-2 text-[11px] font-extrabold uppercase tracking-wider text-text-muted">{t('serverSettings.invites.listTitle')}</p>
                    {invites.length === 0 ? (
                      <p className="border-t border-line py-6 text-sm text-text-muted text-center">{t('serverSettings.invites.none')}</p>
                    ) : (
                      invites.map((inv) => (
                        <div key={inv.code} className="flex items-center gap-3 border-t border-line px-4 py-3">
                          <span className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-brand/15 text-text-brand">
                            <Link2 size={17} />
                          </span>
                          <div className="min-w-0 flex-1">
                            <p className="font-mono text-sm font-semibold text-text-primary truncate">{inv.code}</p>
                            <p className="text-xs text-text-muted">
                              {inv.maxUses
                                ? t('serverSettings.invites.usesOf', { count: inv.uses, max: inv.maxUses })
                                : t('serverSettings.invites.uses', { count: inv.uses })}
                            </p>
                          </div>
                          <button
                            type="button"
                            onClick={() => deleteInvite.mutate({ serverId, code: inv.code })}
                            className="flex items-center justify-center size-8 shrink-0 rounded-lg text-text-danger hover:bg-text-danger/10 transition-colors cursor-pointer"
                            title={t('serverSettings.invites.revoke')}
                            aria-label={t('serverSettings.invites.revokeCode', { code: inv.code })}
                          >
                            <Trash2 size={16} />
                          </button>
                        </div>
                      ))
                    )}
                  </div>
                  <p className="mt-3 text-xs text-text-muted">{t('serverSettings.invites.revokeHint')}</p>
                </SettingsBody>
              </>
            )}

            {activeTab === 'plan' && server.plan && (
              <PlanSettings
                serverId={serverId}
                planName={server.plan}
                // The owner themselves: a platform admin with the owner's powers pays as a supporter.
                owner={!!currentUser && server.ownerId.toLowerCase() === currentUser.id.toLowerCase()}
              />
            )}

            {activeTab === 'bans' && canManageMembers && <BansSettings serverId={serverId} />}
            {activeTab === 'automod' && amAccess && (amAccess.canManage || amAccess.canReview) && (
              <AutoModSettings server={server} access={amAccess} onJump={onClose} />
            )}

            {activeTab === 'delete' && isOwner && (
              <>
                <SettingsHeader icon={AlertTriangle} color="#FF6B6E" title={t('serverSettings.danger.title')} subtitle={t('serverSettings.sub.danger')} />
                <SettingsBody>
                  <TransferOwnership server={server} onDone={() => setChosenTab(null)} />
                  <div className="mt-4 p-4 rounded-xl border border-text-danger/35 bg-text-danger/[0.06] space-y-3">
                    <div className="flex items-center gap-2 text-text-danger">
                      <Trash2 size={18} />
                      <p className="text-sm font-extrabold">{t('serverSettings.tabs.delete')}</p>
                      <span className="text-xs text-text-muted">· {t('serverSettings.sub.delete')}</span>
                    </div>
                    <p className="text-sm text-text-normal leading-relaxed">{t('serverSettings.danger.body', { name: server.name })}</p>
                    <button
                      type="button"
                      onClick={handleDeleteServer}
                      className="h-9 px-4 rounded-lg text-sm font-bold bg-danger hover:bg-danger-hover text-white transition-colors cursor-pointer"
                    >
                      {t('serverSettings.danger.delete', { name: server.name })}
                    </button>
                  </div>
                </SettingsBody>
              </>
            )}
          </div>

          {/* Unsaved-changes bar, only for the profile page */}
          {activeTab === 'profile' && hasChanges && (
            <div className="fixed bottom-6 left-1/2 md:left-[calc(50%+36px)] -translate-x-1/2 w-[calc(100%-2rem)] max-w-[700px] z-10 flex items-center justify-between gap-3 rounded-xl bg-bg-rail px-4 py-3 shadow-2xl border border-bg-surface">
              <span className="text-sm text-text-primary">{t('common.unsaved')}</span>
              <div className="flex shrink-0 gap-2">
                <button
                  type="button"
                  onClick={resetChanges}
                  className="h-8 px-3 rounded-lg text-sm font-semibold text-text-primary hover:underline cursor-pointer"
                >
                  {t('common.reset')}
                </button>
                <button
                  type="button"
                  onClick={handleSave}
                  disabled={updateServer.isPending || uploading || !name.trim()}
                  data-fixed-dark
                  className="h-8 px-4 rounded-lg text-sm font-bold bg-success hover:bg-success-hover text-bg-rail transition-colors cursor-pointer disabled:opacity-50"
                >
                  {t(updateServer.isPending ? 'common.saving' : 'common.saveChanges')}
                </button>
              </div>
            </div>
          )}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
