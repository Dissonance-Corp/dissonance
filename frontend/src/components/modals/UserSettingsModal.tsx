/**
 * UserSettingsModal — full-screen user settings in the "Ficha" style, like the server
 * settings: a rail of icons on the left (on phones, a list of sections, one section at
 * a time), "Minha conta" as the profile card itself, the other sections under a tinted
 * header in the shared settings column.
 */

import { Fragment, useCallback, useState, useRef, useEffect } from 'react'
import { TwoFactorSettings } from '@/components/settings/TwoFactorSettings'
import { useNavigate } from 'react-router-dom'
import * as Dialog from '@radix-ui/react-dialog'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import {
  X,
  Camera,
  LogOut,
  User,
  Mic,
  Palette,
  Shield,
  ChevronLeft,
  ChevronRight,
  ChevronDown,
  Gamepad2,
  Pencil,
  Trash2,
  Headphones,
  MonitorSmartphone, Ban, Languages, Volume2,
  type LucideIcon,
} from 'lucide-react'
import { useQueryClient } from '@tanstack/react-query'
import { useAuth, type CurrentUser } from '@/hooks/useAuth'
import { toast } from '@/stores/toastStore'
import { AvatarCropDialog } from './AvatarCropDialog'
import { clearGameHistory } from '@/hooks/useUserProfile'
import { getDesktopBridge } from '@/lib/gameActivity'
import { DrawOnLiveSettings, VoiceProcessingSettings } from '@/components/settings/VoiceProcessingSettings'
import { AppearanceSettings } from '@/components/settings/AppearanceSettings'
import { ProfileFileSettings } from '@/components/settings/ProfileFileSettings'
import { useAudioSettingsStore } from '@/stores/audioSettingsStore'
import { canPickOutput, useAudioDevices, type AudioDevice } from '@/lib/audioDevices'
import { LanguageSettings } from '@/components/settings/LanguageSettings'
import { SessionsSettings } from '@/components/settings/SessionsSettings'
import { BlockedSettings } from '@/components/settings/BlockedSettings'
import { SoundSettings, SOUNDS_COLOR } from '@/components/settings/SoundSettings'
import { WowForeverIcon } from '@/components/wow/WowIcons'
import { SESSIONS_COLOR } from '@/lib/sessions'
import { useTranslation } from 'react-i18next'
import { SettingsBody, SettingsHeader, SETTINGS_CARD, SETTINGS_COLUMN, SETTINGS_COVER } from '@/components/settings/SettingsPage'
import { FederatedNotifications } from '@/components/settings/FederatedNotifications'
import { RailDivider, RailKey, SettingsRail } from '@/components/settings/SettingsRail'
import { StatusBadge } from '@/components/ui/StatusBadge'
import { optimizeImage } from '@/lib/imageOptimize'
import { canCrop } from '@/lib/avatarCrop'
import { checkUploadSizes, uploadFailureMessage } from '@/lib/uploadLimits'
import { isTeam } from '@/lib/platformRoles'
import { isGuestTab } from '@/lib/guestSession'

interface Props {
  open: boolean
  onClose: () => void
}

type Tab = 'account' | 'sessions' | 'blocked' | 'appearance' | 'voice' | 'sounds' | 'games' | 'language'

// Labels are translation keys (settings.tabs.*), read with t() where drawn.
const TABS: Record<Tab, { label: string; icon: LucideIcon; color: string }> = {
  account: { label: 'settings.tabs.account', icon: User, color: '#7667F5' },
  sessions: { label: 'settings.tabs.sessions', icon: MonitorSmartphone, color: SESSIONS_COLOR },
  blocked: { label: 'settings.tabs.blocked', icon: Ban, color: '#F23F43' },
  appearance: { label: 'settings.tabs.appearance', icon: Palette, color: '#F4B942' },
  voice: { label: 'settings.tabs.voice', icon: Mic, color: '#35C98A' },
  sounds: { label: 'settings.tabs.sounds', icon: Volume2, color: SOUNDS_COLOR },
  games: { label: 'settings.tabs.games', icon: Gamepad2, color: '#28A9F5' },
  language: { label: 'settings.tabs.language', icon: Languages, color: '#B9B1FF' },
}
// Admin (for the team) comes right after the account; the desktop app has the same order.
const ALL_TABS: Tab[] = ['account', 'appearance', 'voice', 'sounds', 'games', 'language', 'blocked', 'sessions']
// A guest tab (someone of another instance, lib/guestSession): the account is at their home.
const GUEST_TABS: Tab[] = ['appearance', 'voice', 'language']

const DEFAULT_BANNER = '#5865f2'
const BIO_MAX = 300
const BANNER_COLORS = ['#5865f2', '#eb459e', '#57f287', '#fee75c', '#ed4245', '#1e1f22', '#3ba55d', '#00a8fc']

const STATUS_DOT: Record<CurrentUser['status'], string> = {
  online: '#35C98A',
  away: '#F4B942',
  dnd: '#F23F43',
  invisible: '#858B98',
  offline: '#858B98',
}


/** On/off switch used across the sections. */
function Switch({ checked, label, onClick }: { checked: boolean; label: string; onClick: () => void }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      onClick={onClick}
      className={`relative shrink-0 w-10 h-6 rounded-full transition-colors cursor-pointer ${checked ? 'bg-success' : 'bg-border'}`}
    >
      <span className={`absolute top-0.5 left-0.5 w-5 h-5 rounded-full bg-white transition-transform ${checked ? 'translate-x-4' : ''}`} />
    </button>
  )
}

const FIELD = 'w-full px-3 py-2.5 rounded-lg bg-bg-rail text-text-primary text-sm placeholder-text-muted outline-none border border-line focus:border-brand transition-colors'
const CARD_TITLE = 'text-sm font-extrabold text-text-primary'

/** One device picker of "Voz & Vídeo": the system's default first, then every device. */
function DeviceSelect({
  id,
  label,
  icon: Icon,
  defaultLabel,
  devices,
  value,
  disabled,
  onChange,
}: {
  id: string
  label: string
  icon: typeof Mic
  defaultLabel: string
  devices: AudioDevice[]
  value: string | null
  disabled?: boolean
  onChange: (deviceId: string | null) => void
}) {
  // A device that was unplugged: the system's default plays meanwhile, and it comes back when plugged in.
  const shown = value && devices.some((d) => d.id === value) ? value : ''
  return (
    <div className={`p-4 ${SETTINGS_CARD}`}>
      <label htmlFor={id} className={CARD_TITLE}>{label}</label>
      <div className="relative mt-3">
        <Icon size={15} className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-text-muted" />
        <select
          id={id}
          value={shown}
          disabled={disabled}
          onChange={(e) => onChange(e.target.value || null)}
          className={`${FIELD} appearance-none pl-9 pr-10 cursor-pointer disabled:cursor-not-allowed disabled:opacity-60`}
        >
          <option value="">{defaultLabel}</option>
          {devices.map((d) => (
            <option key={d.id} value={d.id}>{d.label}</option>
          ))}
        </select>
        <ChevronDown size={16} className="absolute right-3 top-1/2 -translate-y-1/2 text-text-muted pointer-events-none" />
      </div>
    </div>
  )
}

/** Which microphone and which speaker the calls use (kept in this browser, applied at once). */
function AudioDeviceSettings() {
  const { t } = useTranslation()
  const fallback = useCallback(
    (kind: 'audioinput' | 'audiooutput', n: number) =>
      t(kind === 'audioinput' ? 'settings.voice.unnamedMic' : 'settings.voice.unnamedSpeaker', { n }),
    [t]
  )
  const { inputs, outputs, blocked } = useAudioDevices(fallback)
  const inputDeviceId = useAudioSettingsStore((s) => s.inputDeviceId)
  const outputDeviceId = useAudioSettingsStore((s) => s.outputDeviceId)
  const update = useAudioSettingsStore((s) => s.update)
  return (
    <>
      <div className="grid gap-3.5 sm:grid-cols-2">
        <DeviceSelect
          id="voice-input"
          label={t('settings.voice.inputDevice')}
          icon={Mic}
          defaultLabel={t('settings.voice.defaultMic')}
          devices={inputs}
          value={inputDeviceId}
          onChange={(id) => update({ inputDeviceId: id })}
        />
        <DeviceSelect
          id="voice-output"
          label={t('settings.voice.outputDevice')}
          icon={Headphones}
          defaultLabel={t('settings.voice.defaultSpeaker')}
          devices={canPickOutput() ? outputs : []}
          value={outputDeviceId}
          disabled={!canPickOutput()}
          onChange={(id) => update({ outputDeviceId: id })}
        />
      </div>
      {blocked && <p className="mt-2 text-xs text-text-muted">{t('settings.voice.devicesBlocked')}</p>}
    </>
  )
}
const CARD_HINT = 'mt-0.5 text-xs text-text-muted leading-relaxed'

export function UserSettingsModal({ open, onClose }: Props) {
  const { t } = useTranslation()
  const { currentUser, logout, updateUser } = useAuth()
  const queryClient = useQueryClient()
  const guest = isGuestTab()
  const TAB_ORDER = guest ? GUEST_TABS : ALL_TABS
  const signOutLabel = guest ? t('guest.leave') : t('settings.signOut')
  const [activeTab, setActiveTab] = useState<Tab>(guest ? 'appearance' : 'account')
  // On small screens the modal shows either the section list or one section (like Discord mobile).
  const [mobileShowContent, setMobileShowContent] = useState(false)
  const navigate = useNavigate()
  const [displayName, setDisplayName] = useState(currentUser?.displayName ?? '')
  const [status, setStatus] = useState<CurrentUser['status']>(currentUser?.status ?? 'online')
  const [avatarUrl, setAvatarUrl] = useState(currentUser?.avatarUrl ?? '')
  const [customStatus, setCustomStatus] = useState(() => localStorage.getItem('dissonance-custom-status') || '')
  const [bannerColor, setBannerColor] = useState(() => currentUser?.bannerColor || localStorage.getItem('dissonance-banner-color') || DEFAULT_BANNER)
  const [bio, setBio] = useState(currentUser?.bio ?? '')
  const [saving, setSaving] = useState(false)
  const [saveSuccess, setSaveSuccess] = useState(false)
  const fileInputRef = useRef<HTMLInputElement>(null)
  // The photo just picked, being adjusted.
  const [cropping, setCropping] = useState<File | null>(null)

  useEffect(() => {
    if (open) setMobileShowContent(false)
  }, [open])

  useEffect(() => {
    if (currentUser) {
      setDisplayName(currentUser.displayName)
      setStatus(currentUser.status || 'online')
      setAvatarUrl(currentUser.avatarUrl ?? '')
      setCustomStatus(localStorage.getItem('dissonance-custom-status') || '')
      setBannerColor(currentUser.bannerColor || localStorage.getItem('dissonance-banner-color') || DEFAULT_BANNER)
      setBio(currentUser.bio ?? '')
    }
  }, [currentUser, open])

  if (!currentUser) return null

  const hasChanges =
    displayName !== currentUser.displayName ||
    status !== currentUser.status ||
    avatarUrl !== (currentUser.avatarUrl ?? '') ||
    customStatus !== (localStorage.getItem('dissonance-custom-status') || '') ||
    bannerColor !== (currentUser.bannerColor || localStorage.getItem('dissonance-banner-color') || DEFAULT_BANNER) ||
    bio !== (currentUser.bio ?? '')

  function handleAvatarPick(e: React.ChangeEvent<HTMLInputElement>) {
    const file = e.target.files?.[0]
    // The same file can be picked again after a cancel.
    e.target.value = ''
    if (!file) return
    if (canCrop(file)) return setCropping(file)
    const [rejected] = checkUploadSizes([file]).rejected
    if (rejected) return toast.error(t('upload.tooBigTitle'), rejected.message)
    void uploadAvatar(file).catch(() => undefined)
  }

  /** Uploads the photo (saved with the rest of the profile). Says why when it fails, and throws. */
  async function uploadAvatar(file: File) {
    try {
      const formData = new FormData()
      formData.append('file', await optimizeImage(file))
      const res = await fetch('/api/upload', { method: 'POST', body: formData, credentials: 'include' })
      const text = await res.text()
      if (!res.ok) throw new Error(uploadFailureMessage(res.status, text, file.name))
      const { attachment } = JSON.parse(text) as { attachment: { url: string } }
      setAvatarUrl(attachment.url)
    } catch (err) {
      console.error('Failed to upload avatar:', err)
      toast.error(t('upload.failedTitle'), err instanceof Error ? err.message : undefined)
      throw err
    }
  }

  async function handleSave() {
    setSaving(true)
    setSaveSuccess(false)
    try {
      await updateUser({
        displayName,
        status,
        avatarUrl: avatarUrl || null,
        bio,
        bannerColor,
      })
      localStorage.setItem('dissonance-custom-status', customStatus)
      localStorage.setItem('dissonance-banner-color', bannerColor)
      window.dispatchEvent(new Event('dissonance-custom-status-updated'))
      setSaveSuccess(true)
      toast.success(t('settings.account.saved'))
      setTimeout(() => setSaveSuccess(false), 2500)
    } catch (err) {
      console.error('Failed to update profile:', err)
      toast.error(t('settings.account.saveFailed'))
    } finally {
      setSaving(false)
    }
  }

  function openTab(tab: Tab) {
    setActiveTab(tab)
    setMobileShowContent(true)
  }

  function openAdmin() {
    onClose()
    navigate('/app/admin')
  }

  // Leaving the account is easy to tap by mistake (it is the last row on a phone): ask first.
  function signOut() {
    if (!window.confirm(guest ? t('guest.leaveConfirm') : t('settings.signOutConfirm'))) return
    onClose()
    logout()
  }

  // Phone list row.
  const listRow = 'flex items-center gap-3 w-full px-3 py-3.5 rounded-xl text-base font-semibold transition-colors cursor-pointer text-left'

  return (
    <Dialog.Root open={open} onOpenChange={(v) => { if (!v) onClose() }}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[70] bg-bg-primary flex select-none overflow-hidden text-text-primary">
          <Dialog.Content
            className="flex w-full h-full outline-none"
            aria-describedby={undefined}
            onOpenAutoFocus={(e) => e.preventDefault()}
          >
            <Dialog.Title className="sr-only">{t('settings.dialogTitle')}</Dialog.Title>

            {/* Desktop: rail drawn like the server list — "Minha Conta" apart, sign out and close at the end. */}
            <SettingsRail className="hidden md:flex">
              {TAB_ORDER.map((tab, i) => {
                const { label, icon } = TABS[tab]
                return (
                  <Fragment key={tab}>
                    <RailKey icon={icon} label={t(label)} active={activeTab === tab} onClick={() => openTab(tab)} />
                    {i === 0 && <RailDivider />}
                    {i === 0 && isTeam(currentUser.role) && (
                      <RailKey icon={Shield} label={t('settings.admin')} tone="brand" onClick={openAdmin} />
                    )}
                  </Fragment>
                )
              })}
              <span className="flex-1" />
              <RailKey icon={LogOut} label={signOutLabel} tone="danger" onClick={signOut} />
              <RailKey icon={X} label={t('settings.close')} close />
            </SettingsRail>

            {/* Phone: full-screen list of sections. */}
            <div
              className={`${mobileShowContent ? 'hidden' : 'flex'} md:hidden w-full flex-col bg-bg-column pt-[max(1rem,env(safe-area-inset-top))] overflow-y-auto`}
            >
              <div className="flex items-center justify-between px-4 pb-3">
                <h1 className="text-xl font-extrabold">{t('settings.title')}</h1>
                <Dialog.Close asChild>
                  <button className="w-10 h-10 rounded-xl bg-bg-surface text-text-secondary flex items-center justify-center cursor-pointer" aria-label={t('common.close')}>
                    <X size={20} />
                  </button>
                </Dialog.Close>
              </div>
              <div className="space-y-1 px-4 pb-[max(1.5rem,env(safe-area-inset-bottom))]">
                {TAB_ORDER.map((tab, i) => {
                  const { label, icon: Icon, color } = TABS[tab]
                  return (
                    <Fragment key={tab}>
                      <button type="button" onClick={() => openTab(tab)} className={`${listRow} text-text-normal hover:bg-bg-surface`}>
                        <span className="flex size-9 shrink-0 items-center justify-center rounded-[10px]" style={{ background: `${color}24`, color }}>
                          <Icon size={18} />
                        </span>
                        <span className="flex-1">{t(label)}</span>
                        <ChevronRight size={18} className="text-text-muted" />
                      </button>
                      {i === 0 && isTeam(currentUser.role) && (
                        <button type="button" onClick={openAdmin} className={`${listRow} text-text-brand hover:bg-brand/10`}>
                          <span className="flex size-9 shrink-0 items-center justify-center rounded-[10px] bg-brand/15">
                            <Shield size={18} />
                          </span>
                          {t('settings.admin')}
                        </button>
                      )}
                    </Fragment>
                  )
                })}
                <div className="py-2"><div className="h-px bg-line" /></div>
                <button type="button" onClick={signOut} className={`${listRow} text-text-danger hover:bg-text-danger/10`}>
                  <span className="flex size-9 shrink-0 items-center justify-center rounded-[10px] bg-text-danger/10">
                    <LogOut size={18} />
                  </span>
                  {signOutLabel}
                </button>
              </div>
            </div>

            {/* Section content (phone: one section at a time). */}
            <div className={`${mobileShowContent ? 'block' : 'hidden'} md:block flex-1 min-w-0 overflow-y-auto bg-bg-primary text-text-primary`}>
              {/* Phone header: back + section title */}
              <div className="md:hidden sticky top-0 z-10 flex items-center gap-2 bg-bg-column/95 backdrop-blur px-2 pt-[max(0.5rem,env(safe-area-inset-top))] pb-2 border-b border-line">
                <button
                  onClick={() => setMobileShowContent(false)}
                  className="w-10 h-10 rounded-xl flex items-center justify-center text-text-secondary cursor-pointer"
                  aria-label={t('common.back')}
                >
                  <ChevronLeft size={24} />
                </button>
                <h1 className="flex-1 text-lg font-extrabold truncate">{t(TABS[activeTab].label)}</h1>
                <Dialog.Close asChild>
                  <button className="w-10 h-10 rounded-xl flex items-center justify-center text-text-secondary cursor-pointer" aria-label={t('common.close')}>
                    <X size={20} />
                  </button>
                </Dialog.Close>
              </div>

              {activeTab === 'account' && (
                <>
                  <h2 className="sr-only">{t('settings.tabs.account')}</h2>
                  {/* Cover in the banner colour; the colour swatches sit on it. */}
                  <div className={`relative ${SETTINGS_COVER}`} style={{ background: bannerColor }}>
                    <div data-fixed-dark className="absolute top-3 right-3 md:top-4 md:right-5 flex items-center gap-1.5 rounded-xl bg-bg-rail/55 p-1.5 backdrop-blur">
                      <span className="hidden sm:block px-1.5 text-xs font-bold text-white">{t('settings.account.bannerColor')}</span>
                      {BANNER_COLORS.map((c) => (
                        <button
                          key={c}
                          type="button"
                          aria-label={t('settings.account.bannerColorOf', { color: c })}
                          aria-pressed={bannerColor === c}
                          onClick={() => setBannerColor(c)}
                          style={{ background: c }}
                          className={`size-6 rounded-full transition-transform cursor-pointer ${
                            bannerColor === c ? 'ring-2 ring-white ring-offset-2 ring-offset-bg-rail' : 'hover:scale-110'
                          }`}
                        />
                      ))}
                    </div>
                  </div>

                  <div className={`${SETTINGS_COLUMN} pb-28`}>
                    <div className="flex items-start gap-4 md:gap-5">
                      {/* Clicking the photo picks a new one. */}
                      <button
                        type="button"
                        onClick={() => fileInputRef.current?.click()}
                        aria-label={t('settings.account.changePhoto')}
                        title={t('settings.account.changePhoto')}
                        className="group/avatar relative -mt-12 md:-mt-14 block size-24 md:size-28 shrink-0 rounded-[28px] border-[6px] border-bg-primary cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-brand"
                      >
                        <Avatar.Root className="flex size-full items-center justify-center overflow-hidden rounded-[22px] bg-brand">
                          <PersonImage always src={avatarUrl || currentUser.avatarUrl} alt={displayName} className="size-full object-cover" />
                          <Avatar.Fallback className="text-3xl font-extrabold text-white">{displayName[0]?.toUpperCase() ?? '?'}</Avatar.Fallback>
                        </Avatar.Root>
                        <span className="absolute inset-0 flex items-center justify-center rounded-[22px] bg-black/50 text-white opacity-0 transition-opacity group-hover/avatar:opacity-100 group-focus-visible/avatar:opacity-100">
                          <Camera size={22} />
                        </span>
                        <StatusBadge color={STATUS_DOT[status]} surface="var(--color-bg-primary)" size="xl" userId={currentUser.id} />
                      </button>
                      <input ref={fileInputRef} type="file" accept="image/*" className="hidden" onChange={handleAvatarPick} />

                      <div className="min-w-0 flex-1 pt-3">
                        {/* The name is edited right in the title (the field grows with the text). */}
                        <label htmlFor="user-display-name" className="sr-only">{t('settings.account.displayName')}</label>
                        <div className="group/name flex items-center gap-2">
                          <input
                            id="user-display-name"
                            value={displayName}
                            onChange={(e) => setDisplayName(e.target.value)}
                            className="[field-sizing:content] min-w-[4ch] max-w-full -ml-2 rounded-lg border border-transparent bg-transparent px-2 py-0.5 text-2xl md:text-[28px] font-extrabold text-text-primary outline-none hover:border-bg-surface focus:border-brand focus:bg-bg-rail transition-colors"
                          />
                          <Pencil size={16} className="shrink-0 text-text-muted group-focus-within/name:hidden" aria-hidden="true" />
                        </div>
                        <p className="mt-1 truncate text-[13px] text-text-secondary">{currentUser.email ?? (currentUser.username ? `@${currentUser.username}` : '')}</p>
                      </div>
                    </div>

                    <div className="mt-7 grid gap-3.5 sm:grid-cols-2">
                      <div className={`p-4 ${SETTINGS_CARD}`}>
                        <label htmlFor="user-custom-status" className={CARD_TITLE}>{t('settings.account.note')}</label>
                        <p className={CARD_HINT}>{t('settings.account.noteHint')}</p>
                        <input
                          id="user-custom-status"
                          value={customStatus}
                          onChange={(e) => setCustomStatus(e.target.value)}
                          placeholder={t('settings.account.notePlaceholder')}
                          className={`mt-3 ${FIELD}`}
                        />
                      </div>

                      <div className={`p-4 ${SETTINGS_CARD}`}>
                        <label htmlFor="user-status" className={CARD_TITLE}>{t('settings.account.status')}</label>
                        <p className={CARD_HINT}>{t('settings.account.statusHint')}</p>
                        <div className="relative mt-3">
                          <span className="pointer-events-none absolute left-3 top-1/2 size-2.5 -translate-y-1/2 rounded-[3px]" style={{ background: STATUS_DOT[status] }} />
                          <select
                            id="user-status"
                            value={status}
                            onChange={(e) => setStatus(e.target.value as CurrentUser['status'])}
                            className={`${FIELD} appearance-none pl-8 pr-10 cursor-pointer`}
                          >
                            <option value="online">{t('status.online')}</option>
                            <option value="away">{t('status.away')}</option>
                            <option value="dnd">{t('status.dnd')}</option>
                            <option value="invisible">{t('status.invisible')}</option>
                          </select>
                          <ChevronDown size={16} className="absolute right-3 top-1/2 -translate-y-1/2 text-text-muted pointer-events-none" />
                        </div>
                      </div>

                      <div className={`sm:col-span-2 p-4 ${SETTINGS_CARD}`}>
                        <div className="flex items-baseline justify-between gap-3">
                          <label htmlFor="user-bio" className={CARD_TITLE}>{t('settings.account.bio')}</label>
                          <span className="text-[11px] text-text-muted">{bio.length}/{BIO_MAX}</span>
                        </div>
                        <textarea
                          id="user-bio"
                          value={bio}
                          onChange={(e) => setBio(e.target.value.slice(0, BIO_MAX))}
                          rows={3}
                          maxLength={BIO_MAX}
                          placeholder={t('settings.account.bioPlaceholder')}
                          className={`mt-3 ${FIELD} resize-none`}
                        />
                      </div>

                      <div className={`sm:col-span-2 flex items-center justify-between gap-4 p-4 ${SETTINGS_CARD}`}>
                        <div className="min-w-0">
                          <p className={CARD_TITLE}>{t('settings.account.nudges')}</p>
                          <p className={CARD_HINT}>{t('settings.account.nudgesHint')}</p>
                        </div>
                        <Switch
                          checked={currentUser.allowNudges !== false}
                          label={t('settings.account.allowNudges')}
                          onClick={async () => {
                            const next = currentUser.allowNudges === false
                            await updateUser({ allowNudges: next })
                            queryClient.invalidateQueries({ queryKey: ['friends'] })
                            toast.success(t(next ? 'settings.account.nudgesOn' : 'settings.account.nudgesOff'))
                          }}
                        />
                      </div>

                      {/* Friend requests from people of other instances (docs/federation.md section 8). */}
                      {currentUser.federation && (
                        <div className={`sm:col-span-2 flex items-center justify-between gap-4 p-4 ${SETTINGS_CARD}`}>
                          <div className="min-w-0">
                            <p className={CARD_TITLE}>{t('settings.account.federatedRequests')}</p>
                            <p className={CARD_HINT}>{t('settings.account.federatedRequestsHint')}</p>
                          </div>
                          <Switch
                            checked={currentUser.federatedRequests !== false}
                            label={t('settings.account.federatedRequests')}
                            onClick={async () => {
                              const next = currentUser.federatedRequests === false
                              await updateUser({ federatedRequests: next })
                              toast.success(t(next ? 'settings.account.federatedRequestsOn' : 'settings.account.federatedRequestsOff'))
                            }}
                          />
                        </div>
                      )}

                      {/* Status shown to friends on other instances (docs/federation.md section 10). */}
                      {currentUser.federation && (
                        <div className={`sm:col-span-2 flex items-center justify-between gap-4 p-4 ${SETTINGS_CARD}`}>
                          <div className="min-w-0">
                            <p className={CARD_TITLE}>{t('settings.account.federatedPresence')}</p>
                            <p className={CARD_HINT}>{t('settings.account.federatedPresenceHint')}</p>
                          </div>
                          <Switch
                            checked={currentUser.federatedPresence !== false}
                            label={t('settings.account.federatedPresence')}
                            onClick={async () => {
                              const next = currentUser.federatedPresence === false
                              await updateUser({ federatedPresence: next })
                              toast.success(t(next ? 'settings.account.federatedPresenceOn' : 'settings.account.federatedPresenceOff'))
                            }}
                          />
                        </div>
                      )}

                      {/* Mentions on instances they visit (docs/federation.md section 10). */}
                      {currentUser.federation && <FederatedNotifications />}

                      <TwoFactorSettings account={currentUser.username || currentUser.email || currentUser.displayName} />
                    </div>
                  </div>

                  {/* Save changes bar */}
                  {hasChanges && (
                    <div className="fixed left-4 right-4 bottom-[max(1rem,env(safe-area-inset-bottom))] md:left-[calc(50%+36px)] md:right-auto md:-translate-x-1/2 md:bottom-6 md:w-[calc(100%-8rem)] md:max-w-[700px] p-3.5 rounded-xl bg-bg-rail flex items-center justify-between gap-3 shadow-2xl border border-bg-surface animate-in fade-in slide-in-from-bottom-2 z-20">
                      <span className="text-sm text-text-primary">{t('common.unsaved')}</span>
                      <div className="flex shrink-0 gap-2">
                        <button
                          onClick={() => {
                            setDisplayName(currentUser.displayName)
                            setStatus(currentUser.status)
                            setAvatarUrl(currentUser.avatarUrl ?? '')
                            setBio(currentUser.bio ?? '')
                            setBannerColor(currentUser.bannerColor || localStorage.getItem('dissonance-banner-color') || DEFAULT_BANNER)
                          }}
                          className="h-8 px-3 rounded-lg text-sm font-semibold text-text-primary hover:underline cursor-pointer"
                        >
                          {t('common.reset')}
                        </button>
                        <button
                          onClick={handleSave}
                          disabled={saving || !displayName.trim()}
                          data-fixed-dark
                          className="h-8 px-4 rounded-lg text-sm font-bold bg-success hover:bg-success-hover text-bg-rail transition-colors cursor-pointer disabled:opacity-50"
                        >
                          {t(saving ? 'common.saving' : saveSuccess ? 'common.saved' : 'common.saveChanges')}
                        </button>
                      </div>
                    </div>
                  )}
                </>
              )}

              {activeTab === 'appearance' && (
                <>
                  <SettingsHeader icon={Palette} color="#F4B942" title={t('settings.tabs.appearance')} subtitle={t('settings.appearance.subtitle')} />
                  <SettingsBody>
                    <AppearanceSettings onCloseSettings={onClose} />
                    <ProfileFileSettings />

                    {/* Twemoji's graphics license (CC-BY 4.0) asks for this credit. */}
                    <p className="mt-6 text-[11px] leading-relaxed text-text-muted">{t('settings.creditsText')}</p>
                  </SettingsBody>
                </>
              )}

              {activeTab === 'voice' && (
                <>
                  <SettingsHeader icon={Mic} color="#35C98A" title={t('settings.tabs.voice')} subtitle={t('settings.voice.subtitle')} />
                  <SettingsBody>
                    <AudioDeviceSettings />
                    <div className="mt-3.5 space-y-3.5">
                      <VoiceProcessingSettings />
                      <DrawOnLiveSettings />
                    </div>
                  </SettingsBody>
                </>
              )}

              {activeTab === 'sounds' && <SoundSettings />}

              {activeTab === 'language' && <LanguageSettings />}

              {activeTab === 'sessions' && <SessionsSettings />}

              {activeTab === 'blocked' && <BlockedSettings />}

              {activeTab === 'games' && (
                <>
                  <SettingsHeader icon={Gamepad2} color="#28A9F5" title={t('settings.tabs.games')} subtitle={t('settings.games.subtitle')} />
                  <SettingsBody>
                    <div className="space-y-3.5">
                      <div className={`flex items-center justify-between gap-4 p-4 ${SETTINGS_CARD}`}>
                        <div className="min-w-0">
                          <p className={CARD_TITLE}>{t('settings.games.show')}</p>
                          <p className={CARD_HINT}>{t('settings.games.showHint')}</p>
                        </div>
                        <Switch
                          checked={currentUser.showGameActivity === true}
                          label={t('settings.games.showAria')}
                          onClick={async () => {
                            const next = currentUser.showGameActivity !== true
                            await updateUser({ showGameActivity: next })
                            toast.success(t(next ? 'settings.games.on' : 'settings.games.off'))
                          }}
                        />
                      </div>

                      <div className={`flex items-center justify-between gap-4 p-4 ${SETTINGS_CARD}`}>
                        <div className="flex min-w-0 items-center gap-3">
                          <WowForeverIcon size={32} className="shrink-0" />
                          <div className="min-w-0">
                            <p className={CARD_TITLE}>{t('settings.games.wowStatus')}</p>
                            <p className={CARD_HINT}>{t('settings.games.wowStatusHint')}</p>
                          </div>
                        </div>
                        <Switch
                          checked={currentUser.showWowStatus === true}
                          label={t('settings.games.wowStatusAria')}
                          onClick={async () => {
                            const next = currentUser.showWowStatus !== true
                            await updateUser({ showWowStatus: next })
                            toast.success(t(next ? 'settings.games.wowStatusOn' : 'settings.games.wowStatusOff'))
                          }}
                        />
                      </div>

                      <div className={`p-4 ${SETTINGS_CARD}`}>
                        <p className="text-xs font-extrabold uppercase tracking-wider text-text-muted">{t('settings.games.howItWorks')}</p>
                        <ul className="mt-2.5 space-y-1.5 text-[13px] text-text-secondary leading-relaxed list-disc pl-4">
                          <li>{t('settings.games.how1')}</li>
                          <li>{t('settings.games.how2')}</li>
                          <li>{t('settings.games.how3')}</li>
                        </ul>
                        {!getDesktopBridge() && (
                          <p className="mt-3 rounded-lg bg-warning/10 px-3 py-2 text-xs text-text-warning">
                            {t('settings.games.browserNote')}
                          </p>
                        )}
                      </div>

                      <div className={`flex items-center justify-between gap-4 p-4 ${SETTINGS_CARD}`}>
                        <div className="min-w-0">
                          <p className={CARD_TITLE}>{t('settings.games.history')}</p>
                          <p className={CARD_HINT}>{t('settings.games.historyHint')}</p>
                        </div>
                        <button
                          type="button"
                          onClick={async () => {
                            try {
                              await clearGameHistory()
                              queryClient.invalidateQueries({ queryKey: ['profile'] })
                              toast.success(t('settings.games.cleared'))
                            } catch {
                              toast.error(t('settings.games.clearFailed'))
                            }
                          }}
                          className="flex h-9 shrink-0 items-center gap-1.5 rounded-lg bg-text-danger/10 px-3 text-sm font-bold text-text-danger hover:bg-danger hover:text-white transition-colors cursor-pointer"
                        >
                          <Trash2 size={15} />
                          {t('settings.games.clearHistory')}
                        </button>
                      </div>
                    </div>
                  </SettingsBody>
                </>
              )}
            </div>
          </Dialog.Content>
        </Dialog.Overlay>
      </Dialog.Portal>
      {cropping && (
        <AvatarCropDialog
          file={cropping}
          onCancel={() => setCropping(null)}
          onApply={async (photo) => {
            await uploadAvatar(photo)
            setCropping(null)
          }}
          onUnreadable={() => {
            setCropping(null)
            toast.error(t('settings.account.crop.failed'))
          }}
        />
      )}
    </Dialog.Root>
  )
}
