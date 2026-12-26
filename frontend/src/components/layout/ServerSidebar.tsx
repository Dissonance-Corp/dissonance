import { useRef, useState } from 'react'
import { useMatch, useNavigate } from 'react-router-dom'
import { useAuth } from '@/hooks/useAuth'
import { useCalendarStore } from '@/stores/calendarStore'
import { newsCount } from '@/lib/calendar'
import * as Dialog from '@radix-ui/react-dialog'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import * as Popover from '@radix-ui/react-popover'
import { Plus, Compass, MessageSquare, MicOff, HeadphoneOff, EyeOff, CalendarDays, House, Globe, ExternalLink, Inbox, Ellipsis, type LucideIcon } from 'lucide-react'
import { guestSession, rememberJoinAsked } from '@/lib/guestSession'
import { foreignInvite, useFederationConnections } from '@/hooks/useFederation'
import { useServers, useCreateServer, useJoinServer, type Server } from '@/hooks/useServers'
import { useInstance } from '@/hooks/useInstance'
import { useMessagingStore } from '@/stores/messagingStore'
import { usePendingRequests } from '@/hooks/useFriends'
import { useServerActivity } from '@/hooks/useServerActivity'
import { usePresence } from '@/hooks/usePresence'
import { serversWithVoiceActivity, voiceChannelsByServer } from '@/lib/serverActivity'
import { useVoiceStore } from '@/stores/voiceStore'
import { translateApiError, errorMessage } from '@/lib/apiErrors'
import { useTranslation } from 'react-i18next'
import { useRail } from '@/hooks/useRail'
import { RailDms } from './RailDms'
import { RailList } from './RailList'
import { InboxPanel } from '@/components/inbox/InboxPanel'
import { WowStatusMenuItem, WowStatusPanel, WowStatusWatcher } from '@/components/wow/WowStatusRailButton'
import { useInboxStore } from '@/stores/inboxStore'

interface Props {
  selectedServerId: string | null
}

export default function ServerSidebar({ selectedServerId }: Props) {
  const { t } = useTranslation()
  const { data: servers = [] } = useServers()
  // My order and folders.
  const { items: railItems, save: saveRail } = useRail()
  const navigate = useNavigate()
  const unread = useMessagingStore((s) => s.unread)
  const channelToServer = useMessagingStore((s) => s.channelToServer)
  const { data: pendingRequests } = usePendingRequests()
  const pendingFriendsCount = pendingRequests?.incoming?.length || 0
  const { data: activity } = useServerActivity()
  const { onlineUsers } = usePresence()
  const voiceActive = serversWithVoiceActivity(voiceChannelsByServer(activity), onlineUsers)
  // The server whose voice room we are in, or are (re)connecting to.
  const myVoiceServerId = useVoiceStore((s) => (s.isConnected || s.isConnecting ? s.activeServerId : null))
  const myCallState = useVoiceStore((s): MyCall =>
    s.isConnecting ? 'connecting' : s.isScreenSharing ? 'live' : 'voice'
  )
  const myAudio = useVoiceStore((s): MyAudio => (s.isDeafened ? 'deafened' : s.isMuted ? 'muted' : 'on'))

  const serverUnread = (serverId: string) =>
    Object.entries(unread).reduce((acc, [chId, count]) => (channelToServer[chId] === serverId ? acc + count : acc), 0)

  const totalDmUnread = Object.entries(unread).reduce((acc, [id, count]) => {
    return !channelToServer[id] ? acc + count : acc
  }, 0)

  const totalHomeBadge = totalDmUnread + pendingFriendsCount
  const onCalendar = Boolean(useMatch('/app/calendar'))
  const { currentUser } = useAuth()
  const calendarNews = useCalendarStore((s) => newsCount(Object.values(s.events), currentUser?.id, s.lastSeen))
  const guest = guestSession()
  const { data: connections = [] } = useFederationConnections()

  return (
    <nav
      className="flex flex-col items-center gap-2 py-3 w-full min-h-full select-none"
      aria-label={t('rail.servers')}
    >
      {guest ? (
        // A guest tab (lib/guestSession): DMs, friends and the calendar are at home.
        <GuestHomeButton homeWeb={guest.homeWeb} domain={guest.homeDomain} />
      ) : (
        <RailMenu
          homeActive={!selectedServerId && !onCalendar}
          homeBadge={totalHomeBadge}
          onCalendar={onCalendar}
          calendarNews={onCalendar ? 0 : calendarNews}
        />
      )}

      <div className="w-8 h-[2px] mx-auto rounded my-0.5 bg-line" />

      {/* Server list: my order and folders */}
      <RailList
        items={railItems}
        servers={servers}
        selectedServerId={selectedServerId}
        unreadOf={serverUnread}
        onChange={saveRail}
        renderServer={(s) => (
          <ServerIcon
            server={s}
            unreadCount={serverUnread(s.id)}
            hasVoice={Boolean(voiceActive[s.id])}
            myCall={s.id === myVoiceServerId ? myCallState : null}
            myAudio={myAudio}
            active={s.id === selectedServerId}
            onClick={() => navigate(`/app/servers/${s.id}`)}
          />
        )}
      />

      {/* Other instances I visit as a guest: each opens in a tab of its own (docs/federation.md 7.4). */}
      {connections.length > 0 && (
        <>
          <div className="w-8 h-[2px] mx-auto rounded my-0.5 bg-line" />
          <div role="group" aria-label={t('rail.otherInstances')} className="flex flex-col items-center gap-2 w-full">
            {connections.map((c) => (
              <OtherInstanceButton key={c.domain} domain={c.domain} name={c.name} />
            ))}
          </div>
        </>
      )}

      <div className="w-8 h-[2px] mx-auto rounded my-0.5 bg-line" />

      {/* Add server (a guest can only join one of this instance's, by invite) */}
      <AddServerButton joinOnly={!!guest} />

      {/* Explore Compass */}
      {!guest && (
        <ActionButton
          label={t('rail.explore')}
          icon={<Compass size={20} />}
        />
      )}

      {/* The last people who wrote to me (DMs are at home). */}
      {!guest && <RailDms />}
    </nav>
  )
}

const MENU_ITEM =
  'flex w-full h-8 cursor-pointer select-none items-center gap-2.5 rounded-lg px-2.5 text-[12.5px] font-semibold outline-none hover:bg-bg-rail focus-visible:bg-bg-rail'

/**
 * The rail's top key (⋯), so the servers start higher: a menu with the DMs, the inbox, the
 * calendar and WoW Forever's status (with its setting on). The inbox and WoW open their panel
 * in the menu's place. The key's badge: all their badges together.
 */
function RailMenu({ homeActive, homeBadge, onCalendar, calendarNews }: { homeActive: boolean; homeBadge: number; onCalendar: boolean; calendarNews: number }) {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const [open, setOpen] = useState(false)
  const [panel, setPanel] = useState<'menu' | 'inbox' | 'wow'>('menu')
  const inboxUnread = useInboxStore((s) => s.unread)
  const anchor = useRef<HTMLDivElement>(null)
  const go = (path: string) => {
    setOpen(false)
    navigate(path)
  }
  const row = (icon: LucideIcon, label: string, badge: number, testId: string, onClick: () => void, tone = 'bg-danger') => {
    const Icon = icon
    return (
      <button type="button" role="menuitem" onClick={onClick} data-testid={testId} className={MENU_ITEM}>
        <Icon size={16} className="shrink-0 text-text-muted" />
        <span className="flex-1 truncate text-left">{label}</span>
        {badge > 0 && (
          <span className={`min-w-4 h-4 px-1 rounded-[5px] ${tone} text-white text-[9px] font-extrabold leading-none tabular-nums flex items-center justify-center`}>
            {badge > 99 ? '99+' : badge}
          </span>
        )}
      </button>
    )
  }
  return (
    <>
      <WowStatusWatcher />
      <Popover.Root open={open} onOpenChange={setOpen}>
        <Popover.Anchor asChild>
          {/* The tour lights the key up for the DMs and for the calendar, both in its menu. */}
          <div ref={anchor} className="w-full" data-tour="calendar">
            <HomePillButton
              active={open || homeActive || onCalendar}
              badgeCount={homeBadge + inboxUnread + calendarNews}
              onClick={() => {
                setPanel('menu')
                setOpen((o) => !o)
              }}
              icon={Ellipsis}
              label={t('rail.menu')}
              testId="rail-menu"
              tour="home"
            />
          </div>
        </Popover.Anchor>
        <Popover.Portal>
          <Popover.Content
            side="right"
            align="start"
            sideOffset={10}
            collisionPadding={8}
            // A click on the key itself toggles it (onClick), not "outside, so close".
            onInteractOutside={(e) => {
              if (anchor.current?.contains(e.target as Node)) e.preventDefault()
            }}
            className={`z-50 rounded-xl border border-border bg-bg-surface text-text-primary shadow-2xl ${
              panel === 'menu' ? 'w-56 p-1.5' : panel === 'wow' ? 'w-72 p-4' : ''
            }`}
          >
            {panel === 'inbox' ? (
              <InboxPanel onClose={() => setOpen(false)} />
            ) : panel === 'wow' ? (
              <WowStatusPanel onClose={() => setOpen(false)} />
            ) : (
              <div role="menu" aria-label={t('rail.menu')}>
                {row(MessageSquare, t('dm.title'), homeBadge, 'rail-home', () => go('/app/dm'))}
                {/* Mentions, replies, reminders, calendar and friends. */}
                {row(Inbox, t('inbox.title'), inboxUnread, 'rail-inbox', () => setPanel('inbox'))}
                {/* What the date polls I voted on scheduled. */}
                {row(CalendarDays, t('calendar.title'), calendarNews, 'rail-calendar', () => go('/app/calendar'), 'bg-brand')}
                <WowStatusMenuItem onOpen={() => setPanel('wow')} className={MENU_ITEM} />
              </div>
            )}
          </Popover.Content>
        </Popover.Portal>
      </Popover.Root>
    </>
  )
}

function HomePillButton({
  active,
  badgeCount,
  onClick,
  icon: Icon = MessageSquare,
  label,
  badgeTone = 'danger',
  testId,
  tour,
}: {
  active: boolean
  badgeCount: number
  onClick: () => void
  icon?: LucideIcon
  label?: string
  badgeTone?: 'danger' | 'brand'
  testId?: string
  /** What the tour lights up here (`lib/tour`). */
  tour?: string
}) {
  const { t } = useTranslation()
  const name = label ?? t('dm.title')
  return (
    <div className="relative group flex items-center justify-center w-full">
      {/* Sliding white indicator pill */}
      <span
        className={`absolute left-0 w-1 bg-white rounded-r transition-all duration-200 ${
          active
            ? 'h-10 opacity-100'
            : badgeCount > 0
            ? 'h-2 opacity-100 group-hover:h-5'
            : 'h-2 opacity-0 group-hover:opacity-100 group-hover:h-5'
        }`}
      />
      <button
        onClick={onClick}
        title={name}
        aria-label={name}
        data-testid={testId}
        data-tour={tour}
        className={`theme-tile relative w-12 h-12 flex items-center justify-center transition-all duration-200 cursor-pointer ${
          active
            ? 'rounded-[10px] bg-brand text-white'
            : 'rounded-[10px] bg-bg-surface text-text-secondary hover:bg-brand hover:text-white'
        }`}
      >
        {Icon === MessageSquare ? (
          <MessageSquare size={22} className={active ? 'fill-current text-white' : 'fill-text-secondary/40 text-text-secondary'} />
        ) : (
          <Icon size={22} className={active ? 'text-white' : 'text-text-secondary group-hover:text-white'} />
        )}

        {/* Unread notification badge bubble */}
        {badgeCount > 0 && (
          <span className={`absolute -bottom-1 -right-1 min-w-4 h-4 px-[3px] pb-0.5 rounded-[5px] ${badgeTone === 'brand' ? 'bg-brand' : 'bg-danger'} text-white text-[9px] font-extrabold leading-none tabular-nums flex items-center justify-center border-2 border-bg-rail shadow animate-in fade-in zoom-in duration-150`}>
            {badgeCount > 99 ? '99+' : badgeCount}
          </span>
        )}
      </button>
    </div>
  )
}

/**
 * The voice channel icon (same bars as the channel list), cropped to the bars so they sit
 * exactly in the middle of the badge.
 */
function VoiceBars() {
  return (
    <svg width={12} height={11} viewBox="14 20 84 80" fill="currentColor" aria-hidden className="block">
      <rect x="14" y="44" width="12" height="32" rx="6" />
      <rect x="38" y="20" width="12" height="80" rx="6" />
      <rect x="62" y="36" width="12" height="48" rx="6" />
      <rect x="86" y="28" width="12" height="64" rx="6" />
    </svg>
  )
}

/** Our microphone and headphones in the call. */
type MyAudio = 'on' | 'muted' | 'deafened'

// Translation keys of what our audio adds to the call label.
const MY_AUDIO_LABEL: Record<MyAudio, string> = { on: '', muted: 'rail.micOff', deafened: 'rail.audioOff' }

/** A line running around a small rounded square: our call is still (re)connecting. */
function LoadingSquare() {
  return (
    <svg viewBox="0 0 10 10" className="block w-full h-full" aria-hidden>
      <rect x="1" y="1" width="8" height="8" rx="2" fill="none" stroke="#3B3E47" strokeWidth="2" />
      <rect
        x="1"
        y="1"
        width="8"
        height="8"
        rx="2"
        fill="none"
        stroke="#B5BAC3"
        strokeWidth="2"
        strokeLinecap="round"
        pathLength={100}
        strokeDasharray="35 65"
      >
        <animate attributeName="stroke-dashoffset" from="100" to="0" dur="1s" repeatCount="indefinite" />
      </rect>
    </svg>
  )
}

/** Our own call on a server: in it, sharing the screen, or still (re)connecting. */
type MyCall = 'voice' | 'live' | 'connecting'

const MY_CALL_PILL: Record<MyCall, string> = {
  voice: 'bg-success shadow-[0_0_10px_rgba(53,201,138,0.55)]',
  live: 'bg-danger shadow-[0_0_10px_rgba(240,71,71,0.6)]',
  connecting: 'bg-border animate-pulse',
}
const MY_CALL_SQUARE: Record<MyCall, string> = {
  voice: 'bg-success',
  live: 'bg-danger',
  // Dark square with a line running around it (see LoadingSquare).
  connecting: 'bg-bg-rail',
}
// Translation keys.
const MY_CALL_LABEL: Record<MyCall, string> = {
  voice: 'rail.inVoice',
  live: 'rail.live',
  connecting: 'rail.connecting',
}

/** "Você está…" → "você está…", for the middle of a sentence. */
const lowerFirst = (s: string) => s.charAt(0).toLocaleLowerCase() + s.slice(1)

function ServerIcon({
  server,
  unreadCount,
  hasVoice,
  myCall,
  myAudio,
  active,
  onClick,
}: {
  server: Server
  unreadCount: number
  hasVoice: boolean
  /** We are in a voice room of this server: green pill and square (red while live; grey pill and a loading square while connecting). */
  myCall: MyCall | null
  /** Our microphone / headphones in that call: the square grows and shows the crossed mic / headphones. */
  myAudio: MyAudio
  active: boolean
  onClick: () => void
}) {
  const { t } = useTranslation()
  const inMyCall = myCall !== null
  // Mic / audio off shows on the square, except while connecting (the loading square wins).
  const audioOff = myCall !== null && myCall !== 'connecting' && myAudio !== 'on'
  return (
    <div className="relative group flex items-center justify-center w-full">
      {/* Sliding indicator pill: white, or glowing green (red while we are live) on the server of our call */}
      {inMyCall ? (
        <span
          data-testid="server-my-call-indicator"
          data-state={myCall}
          className={`absolute left-0 w-1.5 rounded-r transition-all duration-200 ${MY_CALL_PILL[myCall]} ${
            active ? 'h-10' : 'h-[26px] group-hover:h-8'
          }`}
        />
      ) : (
        <span
          className={`absolute left-0 w-1 bg-white rounded-r transition-all duration-200 ${
            active
              ? 'h-10 opacity-100'
              : unreadCount > 0
              ? 'h-2 opacity-100 group-hover:h-5'
              : 'h-2 opacity-0 group-hover:opacity-100 group-hover:h-5'
          }`}
        />
      )}
      <button
        onClick={onClick}
        title={myCall ? `${server.name} — ${lowerFirst(t(MY_CALL_LABEL[myCall]))}` : hasVoice ? `${server.name} — ${lowerFirst(t('rail.someoneInVoice'))}` : server.name}
        aria-label={server.name}
        data-tour="server"
        data-server-id={server.id}
        aria-current={active ? 'page' : undefined}
        className={`theme-tile relative w-12 h-12 flex items-center justify-center transition-all duration-200 cursor-pointer overflow-visible ${
          active
            ? 'rounded-[10px] bg-brand text-white'
            : 'rounded-[10px] bg-bg-surface text-text-secondary hover:bg-brand hover:text-white'
        }`}
      >
        <Avatar.Root className="w-full h-full rounded-[inherit] overflow-hidden flex items-center justify-center bg-transparent">
          <PersonImage src={server.iconUrl ?? undefined} alt={server.name} className="w-full h-full object-cover" />
          <Avatar.Fallback className="w-full h-full flex items-center justify-center text-sm font-bold tracking-wide text-current bg-transparent select-none">
            {server.name.split(' ').map(w => w[0]).slice(0, 3).join('').toUpperCase()}
          </Avatar.Fallback>
        </Avatar.Root>

        {/* Our call on this server: green square, a line running around it while connecting; while
            live the AO VIVO tag below says it (the square only comes back for a muted mic). */}
        {myCall && (myCall !== 'live' || audioOff) && (
          <span
            role="img"
            aria-label={t(MY_CALL_LABEL[myCall]) + (audioOff ? `, ${t(MY_AUDIO_LABEL[myAudio])}` : '')}
            data-testid="server-call-indicator"
            data-state={myCall}
            data-audio={audioOff ? myAudio : undefined}
            className={`absolute flex items-center justify-center rounded-[5px] border-[3px] border-bg-rail shadow ${
              audioOff ? 'w-5 h-5 -top-1.5 -right-1.5' : 'w-4 h-4 -top-1 -right-1'
            } ${MY_CALL_SQUARE[myCall]}`}
          >
            {myCall === 'connecting' && <LoadingSquare />}
            {audioOff && myAudio === 'muted' && <MicOff size={11} strokeWidth={3} className="text-bg-rail" aria-hidden />}
            {audioOff && myAudio === 'deafened' && <HeadphoneOff size={11} strokeWidth={3} className="text-bg-rail" aria-hidden />}
          </span>
        )}

        {/* We are sharing our screen here: the same AO VIVO tag as in the voice list */}
        {myCall === 'live' && (
          <span
            data-testid="server-live-tag"
            className="absolute left-1/2 -bottom-1 -translate-x-1/2 px-1 pt-[2px] pb-[2.5px] rounded-[4px] bg-danger border-2 border-bg-rail text-white text-[7.5px] font-black tracking-[0.04em] leading-none whitespace-nowrap"
          >
            {t('sidebar.live')}
          </span>
        )}

        {/* Someone is connected to a voice channel of this server */}
        {hasVoice && !inMyCall && (
          <span
            role="img"
            aria-label={t('rail.someoneInVoice')}
            data-testid="server-voice-indicator"
            className="absolute -top-1.5 -right-1.5 w-[22px] h-5 rounded-[6px] bg-bg-hover flex items-center justify-center border-[3px] border-bg-rail shadow text-text-primary"
          >
            <VoiceBars />
          </span>
        )}

        {/* A platform admin inside without being seen: a reminder to leave when done. */}
        {server.hidden && (
          <span
            role="img"
            aria-label={t('rail.insideHidden')}
            title={t('rail.insideHidden')}
            data-testid="server-hidden-indicator"
            className="absolute -bottom-1 -left-1 w-5 h-5 rounded-[6px] bg-bg-hover flex items-center justify-center border-[3px] border-bg-rail shadow text-text-primary"
          >
            <EyeOff size={10} strokeWidth={2.5} aria-hidden />
          </span>
        )}

        {/* Unread notification badge bubble (also shown on the open server: it only counts the other channels).
            While live the AO VIVO tag takes the bottom, so it goes to a free top corner. */}
        {unreadCount > 0 && (
          <span
            data-testid="server-unread-badge"
            className={`absolute ${
              myCall !== 'live' ? '-bottom-1 -right-1' : audioOff ? '-top-1 -left-1' : '-top-1 -right-1'
            } min-w-4 h-4 px-[3px] pb-0.5 rounded-[5px] bg-danger text-white text-[9px] font-extrabold leading-none tabular-nums flex items-center justify-center border-2 border-bg-rail shadow animate-in fade-in zoom-in duration-150`}
          >
            {unreadCount > 99 ? '99+' : unreadCount}
          </span>
        )}
      </button>
    </div>
  )
}

/** In a guest tab: back to the person's home instance, where their DMs and friends are. */
function GuestHomeButton({ homeWeb, domain }: { homeWeb: string; domain: string }) {
  const { t } = useTranslation()
  const label = t('guest.backHome', { domain })
  return (
    <div className="relative group flex items-center justify-center w-full">
      <span className="absolute left-0 w-1 bg-white rounded-r transition-all duration-200 h-2 opacity-0 group-hover:opacity-100 group-hover:h-5" />
      <a
        href={`${homeWeb}/app`}
        title={label}
        aria-label={label}
        data-testid="rail-guest-home"
        className="theme-tile relative w-12 h-12 flex items-center justify-center rounded-[10px] bg-bg-surface text-text-secondary hover:bg-brand hover:text-white transition-all duration-200"
      >
        <House size={22} />
      </a>
    </div>
  )
}

/** Another instance I visit as a guest: its own web app, in a new tab, through my home. */
function OtherInstanceButton({ domain, name }: { domain: string; name: string | null }) {
  const { t } = useTranslation()
  const label = t('rail.otherInstance', { name: name || domain })
  const initials = (name || domain).replace(/[^\p{L}\p{N} ]/gu, ' ').split(' ').filter(Boolean).map((w) => w[0]).slice(0, 2).join('').toUpperCase()
  return (
    <div className="relative group flex items-center justify-center w-full">
      <span className="absolute left-0 w-1 bg-white rounded-r transition-all duration-200 h-2 opacity-0 group-hover:opacity-100 group-hover:h-5" />
      <a
        href={`/app/federation/go?${new URLSearchParams({ to: domain })}`}
        target="_blank"
        rel="noopener noreferrer"
        title={label}
        aria-label={label}
        data-testid="rail-other-instance"
        className="theme-tile relative w-12 h-12 flex items-center justify-center rounded-[10px] bg-bg-surface text-text-secondary text-sm font-bold hover:bg-brand hover:text-white transition-all duration-200"
      >
        {initials || <Globe size={20} />}
        <span className="absolute -bottom-1 -right-1 w-5 h-5 rounded-[6px] bg-bg-hover flex items-center justify-center border-[3px] border-bg-rail text-text-primary">
          <ExternalLink size={9} strokeWidth={2.5} aria-hidden />
        </span>
      </a>
    </div>
  )
}

function ActionButton({ label, icon }: { label: string; icon: React.ReactNode }) {
  return (
    <div className="relative group flex items-center justify-center w-full">
      <span className="absolute left-0 w-1 bg-white rounded-r transition-all duration-200 h-2 opacity-0 group-hover:opacity-100 group-hover:h-5" />
      <button
        title={label}
        aria-label={label}
        className="theme-tile theme-action relative w-12 h-12 rounded-[10px] bg-bg-surface text-text-success flex items-center justify-center transition-colors duration-200 hover:bg-success hover:text-white cursor-pointer"
      >
        {icon}
      </button>
    </div>
  )
}

function AddServerButton({ joinOnly = false }: { joinOnly?: boolean }) {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)
  const first = joinOnly ? 'join' : 'choose'
  const [mode, setMode] = useState<'choose' | 'create' | 'join'>(first)

  return (
    <Dialog.Root open={open} onOpenChange={(v) => { setOpen(v); if (!v) setMode(first) }}>
      <Dialog.Trigger asChild>
        <div className="relative group flex items-center justify-center w-full">
          <span className="absolute left-0 w-1 bg-white rounded-r transition-all duration-200 h-2 opacity-0 group-hover:opacity-100 group-hover:h-5" />
          <button
            title={t('rail.addServer')}
            aria-label={t('rail.addServer')}
            data-tour="servers"
            className="theme-tile theme-action relative w-12 h-12 rounded-[10px] bg-bg-surface text-text-success flex items-center justify-center transition-colors duration-200 hover:bg-success hover:text-white cursor-pointer"
          >
            <Plus size={22} />
          </button>
        </div>
      </Dialog.Trigger>

      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-40 bg-black/70 backdrop-blur-xs" />
        <Dialog.Content
          className="fixed z-50 top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 w-full max-w-md rounded-xl p-6 shadow-2xl bg-bg-surface border border-border text-text-primary outline-none"
        >
          {mode === 'choose' && <ChooseMode onCreate={() => setMode('create')} onJoin={() => setMode('join')} />}
          {mode === 'create' && <CreateServerForm onDone={() => setOpen(false)} />}
          {mode === 'join' && <JoinServerForm onDone={() => setOpen(false)} />}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}

function ChooseMode({ onCreate, onJoin }: { onCreate: () => void; onJoin: () => void }) {
  const { t } = useTranslation()
  return (
    <div className="text-center">
      <Dialog.Title className="text-xl font-bold mb-1 text-text-primary">
        {t('rail.createTitle')}
      </Dialog.Title>
      <p className="text-sm mb-6 text-text-muted">
        {t('rail.chooseHint')}
      </p>
      <div className="flex flex-col gap-3">
        <button
          onClick={onCreate}
          className="w-full py-3 rounded-lg font-semibold text-sm transition-all bg-brand hover:bg-brand-hover text-white cursor-pointer shadow-md"
        >
          {t('rail.createMine')}
        </button>
        <button
          onClick={onJoin}
          className="w-full py-3 rounded-lg font-semibold text-sm border border-border bg-bg-primary text-text-primary hover:bg-bg-hover transition-all cursor-pointer"
        >
          <Compass size={16} className="inline mr-2 text-text-success" />
          {t('rail.joinWithInvite')}
        </button>
      </div>
    </div>
  )
}

function CreateServerForm({ onDone }: { onDone: () => void }) {
  const { t } = useTranslation()
  const [name, setName] = useState('')
  const [error, setError] = useState('')
  const createServer = useCreateServer()
  const navigate = useNavigate()
  // Where hosting is charged, a new server can start with a trial of the paid plan
  // (docs/hosting-plans.md). It is offered ticked; the owner may start on the free plan.
  const trialDays = useInstance().data?.trialDays ?? null
  const [trial, setTrial] = useState(true)

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault()
    if (!name.trim()) { setError(t('rail.nameRequired')); return }
    try {
      const server = await createServer.mutateAsync({ name: name.trim(), ...(trialDays ? { trial } : {}) })
      onDone()
      navigate(`/app/servers/${server.id}`)
    } catch (err) {
      setError(translateApiError(errorMessage(err), t('rail.createFailed')))
    }
  }

  return (
    <form onSubmit={handleSubmit}>
      <Dialog.Title className="text-xl font-bold mb-1 text-text-primary">
        {t('rail.createButton')}
      </Dialog.Title>
      <p className="text-sm mb-4 text-text-muted">
        {t('rail.nameHint')}
      </p>
      <label className="block text-xs font-bold uppercase tracking-wider mb-1.5 text-text-muted">
        {t('rail.serverName')}
      </label>
      <input
        value={name}
        onChange={(e) => { setName(e.target.value); setError('') }}
        placeholder={t('rail.serverNamePlaceholder')}
        className="w-full px-3 py-2 rounded-lg text-sm outline-none mb-1 bg-bg-primary text-text-primary border border-border focus:border-brand transition-all"
        autoFocus
        maxLength={100}
      />
      {error && <p className="text-xs mb-3 text-danger font-semibold">{error}</p>}
      {trialDays && (
        <label className="mt-3 flex cursor-pointer items-start gap-2.5 rounded-lg border border-border bg-bg-primary px-3 py-2.5">
          <input
            type="checkbox"
            checked={trial}
            onChange={(e) => setTrial(e.target.checked)}
            className="mt-0.5 size-4 shrink-0 cursor-pointer accent-brand"
          />
          <span className="min-w-0">
            <span className="block text-sm font-semibold text-text-primary">{t('rail.trialOption', { days: trialDays })}</span>
            <span className="block text-xs text-text-muted">{t('rail.trialHint')}</span>
          </span>
        </label>
      )}
      <button
        type="submit"
        disabled={createServer.isPending}
        className="w-full mt-4 py-2.5 rounded-lg font-semibold text-sm transition-all bg-brand hover:bg-brand-hover text-white disabled:opacity-50 cursor-pointer shadow-md"
      >
        {createServer.isPending ? t('common.creating') : t('rail.createButton')}
      </button>
    </form>
  )
}

function JoinServerForm({ onDone }: { onDone: () => void }) {
  const { t } = useTranslation()
  const [code, setCode] = useState('')
  const [error, setError] = useState('')
  const join = useJoinServer()
  const navigate = useNavigate()

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault()
    const raw = code.trim().replace(/\/+$/, '').split('/').pop() ?? ''
    if (!raw) { setError(t('rail.inviteRequired')); return }
    // An invite of another instance: its server opens there, as a guest, through my home
    // (docs/federation.md 7.4). From a guest tab, through the home too.
    const foreign = foreignInvite(code)
    if (foreign) {
      const q = new URLSearchParams({ to: foreign.host, join: foreign.code })
      const home = guestSession()?.homeWeb ?? ''
      // The person asked here: the home's page may join without asking again (same origin only).
      if (!home) rememberJoinAsked(foreign.host, foreign.code)
      window.open(`${home}/app/federation/go?${q}`, '_blank', 'noopener,noreferrer')
      onDone()
      return
    }
    try {
      const server = await join.mutateAsync(raw)
      onDone()
      navigate(`/app/servers/${server.id}`)
    } catch (err) {
      setError(translateApiError(errorMessage(err), t('rail.inviteInvalid')))
    }
  }

  return (
    <form onSubmit={handleSubmit}>
      <Dialog.Title className="text-xl font-bold mb-1 text-text-primary">
        {t('rail.joinTitle')}
      </Dialog.Title>
      <p className="text-sm mb-4 text-text-muted">
        {t('rail.joinHint')}
      </p>
      <label className="block text-xs font-bold uppercase tracking-wider mb-1.5 text-text-muted">
        {t('rail.inviteLabel')}
      </label>
      <input
        value={code}
        onChange={(e) => { setCode(e.target.value); setError('') }}
        placeholder="https://www.dissonance.com.br/app/invite/aBcDeF"
        className="w-full px-3 py-2 rounded-lg text-sm outline-none mb-1 bg-bg-primary text-text-primary border border-border focus:border-brand transition-all"
        autoFocus
      />
      {error && <p className="text-xs mb-2 text-danger font-semibold">{error}</p>}
      <button
        type="submit"
        disabled={join.isPending}
        className="w-full mt-4 py-2.5 rounded-lg font-semibold text-sm transition-all bg-brand hover:bg-brand-hover text-white disabled:opacity-50 cursor-pointer shadow-md"
      >
        {t(join.isPending ? 'rail.joining' : 'rail.joinButton')}
      </button>
    </form>
  )
}
