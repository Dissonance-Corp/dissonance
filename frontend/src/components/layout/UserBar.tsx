import { lazy, Suspense, useState, useEffect } from 'react'
import { Mic, MicOff, Headphones, Settings, Smile, ChevronDown, Radio, Moon, BellOff, EyeOff, Compass, Sparkles, type LucideIcon } from 'lucide-react'
import { useNavigate } from 'react-router-dom'
import { useTourStore } from '@/lib/tour'
import { useWhatsNewStore } from '@/lib/whatsNew'
import { useAuth, type CurrentUser } from '@/hooks/useAuth'
import { useVoice } from '@/hooks/useVoice'
import { getStatusLabel, getStatusColor, usePresenceStore } from '@/stores/presenceStore'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import * as Popover from '@radix-ui/react-popover'
// The settings load when first opened: they are a large part of the app nobody needs to start.
const UserSettingsModal = lazy(() => import('@/components/modals/UserSettingsModal').then((m) => ({ default: m.UserSettingsModal })))
import { StatusBadge } from '@/components/ui/StatusBadge'
import { useTranslation } from 'react-i18next'

interface StatusOption {
  value: CurrentUser['status']
  label: string
  desc: string
  color: string
  icon: LucideIcon
}

// Labels and descriptions are translation keys.
const STATUS_OPTIONS: StatusOption[] = [
  { value: 'online', label: 'status.online', desc: 'userbar.desc.online', color: '#35C98A', icon: Radio },
  { value: 'away', label: 'status.away', desc: 'userbar.desc.away', color: '#F4B942', icon: Moon },
  { value: 'dnd', label: 'status.dnd', desc: 'userbar.desc.dnd', color: '#F04747', icon: BellOff },
  { value: 'invisible', label: 'status.invisible', desc: 'userbar.desc.invisible', color: '#858B98', icon: EyeOff },
]

const DEFAULT_BANNER = '#5865f2'

/**
 * Bottom-left bar showing the current user's avatar, name, status, and audio controls.
 */
export default function UserBar() {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const { currentUser, updateStatus } = useAuth()
  const { isMuted, isDeafened, toggleMute, toggleDeafen } = useVoice()
  const [settingsOpen, setSettingsOpen] = useState(false)
  const [popoverOpen, setPopoverOpen] = useState(false)
  // What others see right now: the server turns an "online" choice into "away" while every
  // session of ours is idle. The selected card below stays the choice itself.
  const liveStatus = usePresenceStore((s) => (currentUser ? s.onlineUsers[currentUser.id.toLowerCase()]?.status : undefined))
  const [customStatus, setCustomStatus] = useState(
    () => (typeof window !== 'undefined' ? localStorage.getItem('dissonance-custom-status') || '' : '')
  )

  useEffect(() => {
    function handleCustomStatusChange() {
      setCustomStatus(localStorage.getItem('dissonance-custom-status') || '')
    }
    window.addEventListener('storage', handleCustomStatusChange)
    window.addEventListener('dissonance-custom-status-updated', handleCustomStatusChange)
    return () => {
      window.removeEventListener('storage', handleCustomStatusChange)
      window.removeEventListener('dissonance-custom-status-updated', handleCustomStatusChange)
    }
  }, [])

  // Draft of the recado typed in the status menu; reset to the saved one whenever the menu opens.
  const [recado, setRecado] = useState(customStatus)
  useEffect(() => {
    if (popoverOpen) setRecado(customStatus)
  }, [popoverOpen, customStatus])

  if (!currentUser) return null

  function saveRecado() {
    const next = recado.trim()
    if (next === customStatus) return
    // Same storage and event as "Minha Conta", so every place showing the recado updates.
    localStorage.setItem('dissonance-custom-status', next)
    window.dispatchEvent(new Event('dissonance-custom-status-updated'))
  }

  const bannerColor = currentUser.bannerColor || localStorage.getItem('dissonance-banner-color') || DEFAULT_BANNER
  const currentStatus = currentUser.status || 'online'
  const shownStatus = currentStatus === 'online' && liveStatus === 'away' ? 'away' : currentStatus
  const statusColor = getStatusColor(shownStatus)
  const statusLabel = getStatusLabel(shownStatus)
  const subtitle = customStatus ? customStatus : statusLabel

  async function handleSelectStatus(status: CurrentUser['status']) {
    try {
      await updateStatus(status)
      setPopoverOpen(false)
    } catch (err) {
      console.error('Failed to change status:', err)
    }
  }

  return (
    <Popover.Root open={popoverOpen} onOpenChange={setPopoverOpen}>
    {/* The menu is anchored to the whole bar (not just the name), so it lines up with the card. */}
    <Popover.Anchor asChild>
    <div
      // 64px plus its top border (box-content), so with the card's border it lines up with the
      // 66px message box and the voice room's bottom bar on the right.
      className="shrink-0 box-content h-16 pl-2.5 pr-2 flex items-center justify-between gap-2 border-t border-bg-surface first:border-t-0 select-none"
    >
      {/* Avatar + name: opens the status menu */}
        <Popover.Trigger asChild>
          <button
            title={t('userbar.menu')}
            data-tour="me"
            className="group flex items-center gap-2.5 flex-1 min-w-0 p-1 -ml-1 rounded-xl hover:bg-bg-hover/50 transition-colors cursor-pointer text-left"
          >
            <div className="relative shrink-0">
              <Avatar.Root className="theme-avatar w-9 h-9 rounded-[10px] overflow-hidden block bg-bg-surface">
                <PersonImage
                  src={currentUser.avatarUrl ?? undefined}
                  alt={currentUser.displayName}
                  className="w-full h-full object-cover"
                />
                <Avatar.Fallback
                  className="w-full h-full flex items-center justify-center text-xs font-bold text-white bg-brand"
                >
                  {currentUser.displayName[0]?.toUpperCase()}
                </Avatar.Fallback>
              </Avatar.Root>
              <StatusBadge color={statusColor} surface="var(--color-bg-primary)" label={`${t('settings.account.status')}: ${statusLabel}`} userId={currentUser.id} />
            </div>
            <div className="flex flex-col min-w-0 leading-tight">
              <span className="text-sm font-bold truncate text-text-primary">
                {currentUser.displayName}
              </span>
              <span className="text-xs truncate text-text-muted">
                {subtitle}
              </span>
            </div>
            {/* At the end of the button, so it doesn't jump with the name's length */}
            <ChevronDown
              size={14}
              className="ml-auto mr-1.5 shrink-0 text-text-muted transition-transform duration-200 ease-out group-data-[state=open]:rotate-180"
            />
          </button>
        </Popover.Trigger>

        <Popover.Portal>
          <Popover.Content
            side="top"
            align="start"
            sideOffset={10}
            // The bar sits inside the card's 1px border: step out by it on each side, so the
            // menu has exactly the card's edges and width.
            alignOffset={-1}
            // Don't drop the cursor into the recado field just for opening the menu.
            onOpenAutoFocus={(e) => e.preventDefault()}
            className="z-50 w-[calc(var(--radix-popper-anchor-width)+2px)] rounded-2xl shadow-2xl bg-bg-primary border border-bg-surface overflow-hidden outline-none text-text-primary animate-in fade-in slide-in-from-bottom-2 duration-150"
          >
            {/* Cover in the profile's banner colour */}
            <div className="h-16 w-full" style={{ background: bannerColor }} />

            <div className="px-3.5 pb-3.5">
              {/* Square photo with the status mark, name and e-mail */}
              <div className="flex items-start gap-2.5">
                <div className="relative shrink-0 -mt-7">
                  <Avatar.Root className="w-14 h-14 rounded-2xl border-4 border-bg-primary overflow-hidden block bg-bg-surface">
                    <PersonImage
                      src={currentUser.avatarUrl ?? undefined}
                      alt={currentUser.displayName}
                      className="w-full h-full object-cover"
                    />
                    <Avatar.Fallback className="w-full h-full flex items-center justify-center text-lg font-extrabold text-white bg-brand">
                      {currentUser.displayName[0]?.toUpperCase()}
                    </Avatar.Fallback>
                  </Avatar.Root>
                  <StatusBadge color={statusColor} surface="var(--color-bg-primary)" size="lg" userId={currentUser.id} />
                </div>
                <div className="min-w-0 pt-1.5">
                  <p className="text-[15px] font-extrabold text-text-primary truncate">{currentUser.displayName}</p>
                  <p className="text-[11px] text-text-muted truncate">{currentUser.email ?? (currentUser.username ? `@${currentUser.username}` : '')}</p>
                </div>
              </div>

              {/* Recado, edited right here (saved on Enter or when leaving the field) */}
              <label className="mt-3 flex items-center gap-2 h-9 px-2.5 rounded-[9px] bg-bg-rail border border-line focus-within:border-brand transition-colors">
                <Smile size={15} className="text-text-muted shrink-0" />
                <input
                  value={recado}
                  onChange={(e) => setRecado(e.target.value)}
                  onBlur={saveRecado}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') e.currentTarget.blur()
                  }}
                  maxLength={128}
                  placeholder={t('userbar.notePlaceholder')}
                  aria-label={t('settings.account.note')}
                  className="min-w-0 flex-1 bg-transparent text-xs text-text-primary placeholder-text-muted outline-none"
                />
              </label>

              {/* The four statuses as cards; the current one takes its colour */}
              <p className="mt-3.5 mb-2 text-[10px] font-extrabold uppercase tracking-wider text-text-muted">{t('settings.account.status')}</p>
              <div className="grid grid-cols-2 gap-2">
                {STATUS_OPTIONS.map((opt) => {
                  const isSelected = currentStatus === opt.value
                  const Icon = opt.icon
                  return (
                    <button
                      key={opt.value}
                      onClick={() => handleSelectStatus(opt.value)}
                      aria-pressed={isSelected}
                      className={`flex flex-col gap-1.5 p-2.5 rounded-xl border-[1.5px] text-left transition-colors cursor-pointer ${
                        isSelected ? '' : 'border-line bg-bg-column hover:border-border'
                      }`}
                      style={isSelected ? { borderColor: opt.color, background: `${opt.color}1F` } : undefined}
                    >
                      <span
                        className="flex size-7 items-center justify-center rounded-lg"
                        style={{ background: `${opt.color}29`, color: opt.color }}
                      >
                        <Icon size={15} strokeWidth={2.2} />
                      </span>
                      <span className="text-xs font-extrabold text-text-primary">{t(opt.label)}</span>
                      <span className="text-[10px] leading-snug text-text-muted">{t(opt.desc)}</span>
                    </button>
                  )
                })}
              </div>

              <button
                onClick={() => {
                  setPopoverOpen(false)
                  setSettingsOpen(true)
                }}
                className="mt-3 w-full flex items-center gap-2 h-9 px-2.5 rounded-[9px] bg-bg-surface text-xs font-bold text-text-normal hover:bg-bg-active hover:text-white transition-colors cursor-pointer text-left"
              >
                <Settings size={15} className="text-text-secondary" />
                <span>{t('userbar.profileSettings')}</span>
              </button>
              {/* The tour of the app's main parts, again (`components/tour/Tour`). */}
              <button
                onClick={() => {
                  setPopoverOpen(false)
                  navigate('/app/dm')
                  // After the home screen is drawn, so its parts can be lit.
                  window.setTimeout(() => useTourStore.getState().start(currentUser.id), 250)
                }}
                data-testid="tour-retake"
                className="mt-1.5 w-full flex items-center gap-2 h-9 px-2.5 rounded-[9px] bg-bg-surface text-xs font-bold text-text-normal hover:bg-bg-active hover:text-white transition-colors cursor-pointer text-left"
              >
                <Compass size={15} className="text-text-secondary" />
                <span>{t('tour.retake')}</span>
              </button>
              <button
                onClick={() => {
                  setPopoverOpen(false)
                  useWhatsNewStore.getState().open()
                }}
                data-testid="whats-new-open"
                className="mt-1.5 w-full flex items-center gap-2 h-9 px-2.5 rounded-[9px] bg-bg-surface text-xs font-bold text-text-normal hover:bg-bg-active hover:text-white transition-colors cursor-pointer text-left"
              >
                <Sparkles size={15} className="text-text-secondary" />
                <span>{t('whatsNew.title')}</span>
              </button>
            </div>
          </Popover.Content>
        </Popover.Portal>

      {/* Right controls, grouped in one pill: mic, headphones, settings */}
      <div className="flex items-center gap-0.5 shrink-0 p-[3px] rounded-xl bg-bg-surface">
        <div className="hidden md:flex items-center gap-0.5" data-tour="voice">
          <ControlButton
            label={t(isMuted ? 'userbar.unmute' : 'userbar.mute')}
            onClick={toggleMute}
            active={isMuted}
          >
            {isMuted ? <MicOff size={18} className="text-danger" /> : <Mic size={18} />}
          </ControlButton>

          <ControlButton
            label={t(isDeafened ? 'userbar.undeafen' : 'userbar.deafen')}
            onClick={toggleDeafen}
            active={isDeafened}
          >
            <Headphones size={18} className={isDeafened ? 'text-danger' : ''} />
          </ControlButton>
        </div>

        <button
          onClick={() => setSettingsOpen(true)}
          data-tour="settings"
          title={t('userbar.userSettings')}
          aria-label={t('userbar.userSettings')}
          className="w-8 h-8 flex items-center justify-center rounded-[9px] text-text-secondary hover:text-text-primary hover:bg-bg-hover transition-colors cursor-pointer"
        >
          <Settings size={18} />
        </button>
      </div>

      {settingsOpen && (
        <Suspense fallback={null}>
          <UserSettingsModal open onClose={() => setSettingsOpen(false)} />
        </Suspense>
      )}
    </div>
    </Popover.Anchor>
    </Popover.Root>
  )
}

function ControlButton({
  label,
  onClick,
  active = false,
  children,
}: {
  label: string
  onClick: () => void
  active?: boolean
  children: React.ReactNode
}) {
  return (
    <button
      onClick={onClick}
      aria-label={label}
      title={label}
      className={`theme-key w-8 h-8 flex items-center justify-center rounded-[9px] transition-colors cursor-pointer ${
        active
          ? 'text-danger bg-danger/15 hover:bg-danger/25'
          : 'text-text-secondary hover:text-text-primary hover:bg-bg-hover'
      }`}
    >
      {children}
    </button>
  )
}
