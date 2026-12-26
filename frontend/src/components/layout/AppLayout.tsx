import { useEffect } from 'react'
import { useThreadStore } from '@/stores/threadStore'
import { Outlet, useMatch, useLocation } from 'react-router-dom'
import ServerSidebar from './ServerSidebar'
import ChannelSidebar from './ChannelSidebar'
import DmSidebar from './DmSidebar'
import { ThemeEditor } from '@/components/theme/ThemeEditor'
import { TryThemeBar } from '@/components/theme/TryThemeBar'
import { useThemeStore } from '@/stores/themeStore'
import UserBar from './UserBar'
import MemberPanel from './MemberPanel'
import { SidebarResizeHandle } from './SidebarResizeHandle'
import { VoiceControlsBar } from '@/components/voice/VoiceControlsBar'
import { ConnectionBanner } from '@/components/ui/ConnectionBanner'
import { OldDesktopAppNotice } from '@/components/ui/OldDesktopAppNotice'
import { useUserNotifications } from '@/hooks/useUserNotifications'
import { usePushNotifications } from '@/hooks/usePushNotifications'
import { useUIStore } from '@/stores/uiStore'
import { useGameActivity } from '@/hooks/useGameActivity'
import { useSeedUnread } from '@/hooks/useServerActivity'
import { useUnreadBadge } from '@/hooks/useUnreadBadge'
import { UserProfileModal } from '@/components/modals/UserProfileModal'
import { FloatingLive } from '@/components/voice/FloatingLive'
import { IncomingCall } from '@/components/dm/IncomingCall'
import { resumeVoiceSession } from '@/hooks/useVoice'
import { useAuth } from '@/hooks/useAuth'
import { useE2eeSession } from '@/e2ee/useE2ee'
import { BackupPrompts } from '@/components/e2ee/BackupDialogs'
import { loadCallKeys } from '@/lib/callKeys'
import { isGuestTab } from '@/lib/guestSession'
import { GuestBar, GuestSidebar } from '@/components/federation/GuestParts'
import { Tour } from '@/components/tour/Tour'
import { maybeStartTour, useTourStore } from '@/lib/tour'
import { WhatsNew } from '@/components/WhatsNew'
import { useWhatsNewStore } from '@/lib/whatsNew'
import { PaymentReturn } from '@/components/layout/PaymentReturn'

/**
 * What belongs to the person's own account, at their home instance only: end-to-end
 * encryption, push notifications, the game they play. A guest tab (someone of another
 * instance, lib/guestSession) leaves it to their home.
 */
function HomeOnly() {
  // End-to-end encryption for this account: its device opens in the background.
  useE2eeSession(useAuth().currentUser?.id)
  usePushNotifications()
  useGameActivity()
  return null
}

export default function AppLayout() {
  const guest = isGuestTab()
  // An open thread takes the member list's place.
  const threadOpen = useThreadStore((st) => !!st.open)
  // Ctrl+R in a call: this layout only renders for a signed-in user, so go back into it here.
  useEffect(() => {
    resumeVoiceSession()
  }, [])
  // Which voice channels have a passphrase in this browser (encrypted calls).
  useEffect(() => {
    void loadCallKeys()
  }, [])
  useUserNotifications()
  useSeedUnread()
  useUnreadBadge()
  const location = useLocation()
  // My themes come from the account: the ones made on another device show up here too.
  const loadMyThemes = useThemeStore((st) => st.loadMine)
  useEffect(() => {
    void loadMyThemes()
  }, [loadMyThemes])

  const matchServer = useMatch('/app/servers/:serverId')
  const matchChannel = useMatch('/app/servers/:serverId/channels/:channelId')
  const matchConversation = useMatch('/app/dm/:conversationId')
  const serverId = matchChannel?.params.serverId ?? matchServer?.params.serverId ?? null

  const matchCalendar = useMatch('/app/calendar')
  const matchFriends = useMatch('/app/friends')
  // The calendar and the friends are pages of their own too: on phones they take the screen like
  // a chat (at /app/dm the phone shows the list of conversations instead).
  const hasActiveChat = Boolean(matchChannel || matchConversation || matchCalendar || matchFriends)

  const {
    isMobileNavOpen,
    isMobileMembersOpen,
    isMembersPanelCollapsed,
    sidebarWidth,
    closeMobileNav,
    closeMobileMembers,
  } = useUIStore()

  // The tour, by itself once per account on this device: on the home screen, a moment after it's
  // drawn (its parts are what it lights up). A guest tab is another instance's: no tour there.
  const me = useAuth().currentUser?.id
  const atHome = !hasActiveChat && !serverId
  useEffect(() => {
    if (guest || !me || !atHome) return
    const timer = window.setTimeout(() => maybeStartTour(me), 900)
    return () => window.clearTimeout(timer)
  }, [guest, me, atHome])

  // What changed, once after an update: before the tour's moment, so a new account (which gets
  // the tour) isn't told news. Anywhere in the app.
  useEffect(() => {
    if (guest || !me) return
    const timer = window.setTimeout(() => {
      if (!useTourStore.getState().open) useWhatsNewStore.getState().maybeOpen(me)
    }, 600)
    return () => window.clearTimeout(timer)
  }, [guest, me])

  // Automatically close mobile drawers on navigation
  useEffect(() => {
    closeMobileNav()
    closeMobileMembers()
  }, [location.pathname, closeMobileNav, closeMobileMembers])

  return (
    <div className="flex h-full w-full overflow-hidden relative select-none bg-bg-primary text-text-primary">
      {/* Back from the payment provider's page: confirm the payment (docs/hosting-plans.md). */}
      <PaymentReturn />
      {/* ── MOBILE BACKDROP OVERLAY (only when in active chat and drawer is opened) ── */}
      {hasActiveChat && (isMobileNavOpen || isMobileMembersOpen) && (
        <div
          onClick={() => {
            closeMobileNav()
            closeMobileMembers()
          }}
          className="fixed inset-0 bg-black/70 backdrop-blur-xs z-40 md:hidden transition-opacity"
        />
      )}

      {/* ── LEFT NAVIGATION (DESKTOP: SIDEBAR / MOBILE: FULL VIEW OR DRAWER) ── */}
      <div
        style={{ '--sidebar-w': `${sidebarWidth}px` } as React.CSSProperties}
        className={`flex-col ${
          !hasActiveChat
            ? 'flex w-full md:w-[calc(72px_+_var(--sidebar-w))] md:shrink-0 h-full relative z-10'
            : `fixed md:relative inset-y-0 left-0 z-50 flex w-[calc(100vw-48px)] max-w-[360px] md:max-w-none md:w-[calc(72px_+_var(--sidebar-w))] md:shrink-0 transition-transform duration-200 ease-out md:translate-x-0 ${
                isMobileNavOpen ? 'translate-x-0' : '-translate-x-full md:translate-x-0'
              }`
        }`}
      >
        <div className="relative flex flex-1 min-h-0">
          {/* Server icon bar (68-72px) */}
          <div
            className="theme-rail w-[72px] shrink-0 flex flex-col overflow-y-auto overflow-x-hidden bg-bg-rail border-r border-line z-10"
          >
            <ServerSidebar selectedServerId={serverId} />
          </div>

          {/* Channel / DM list sidebar */}
          <div
            className="app-sidebar flex-1 min-w-0 flex flex-col overflow-hidden bg-el-sidebar rounded-tl-[24px] md:rounded-tl-none border-r border-line shadow-2xl md:shadow-none"
          >
            <div className="flex-1 overflow-y-auto overflow-x-hidden">
              {serverId ? <ChannelSidebar serverId={serverId} /> : guest ? <GuestSidebar /> : <DmSidebar />}
            </div>
          </div>
        </div>

        {/* Voice controls + user bar: one card spanning the server bar and the channel list, like Discord.
            Behind it, both columns (and their borders) keep going down to the bottom of the screen. */}
        <div className="relative shrink-0 px-2 pb-2 pt-2">
          <div aria-hidden className="absolute inset-0 flex">
            <div className="w-[72px] shrink-0 bg-bg-rail border-r border-line" />
            <div className="flex-1 bg-el-sidebar border-r border-line" />
          </div>
          <div className="theme-panel relative overflow-hidden rounded-2xl border border-bg-surface bg-bg-primary shadow-lg">
            <VoiceControlsBar />
            <UserBar />
          </div>
        </div>

        {/* Drag handle on the right edge, full height (next to the card too) — desktop only */}
        <SidebarResizeHandle />
      </div>

      {/* ── MAIN CONTENT VIEW (HIDDEN ON MOBILE WHEN ON HOME/SERVER LIST VIEW) ── */}
      <main
        className={`pixel-stars flex-1 flex-col overflow-hidden w-full min-w-0 bg-bg-primary ${
          !hasActiveChat ? 'hidden md:flex' : 'flex'
        }`}
      >
        {guest && <GuestBar />}
        <ConnectionBanner />
        <OldDesktopAppNotice />
        <Outlet />
        {/* The backup of encrypted messages asks by itself, once (docs/e2ee.md §15). */}
        {!guest && <BackupPrompts />}
      </main>

      {/* Themes: the editor docked on the right, and the bar of a gallery theme being tried. */}
      <ThemeEditor />
      <TryThemeBar />
      <Tour />
      <WhatsNew />

      {/* ── RIGHT MEMBER PANEL (DESKTOP ASIDE & MOBILE DRAWER) ───────── */}
      {serverId && hasActiveChat && !threadOpen && (
        <aside
          data-tour="members"
          className={`theme-members fixed md:static inset-y-0 right-0 z-50 w-64 md:w-60 shrink-0 overflow-y-auto border-l border-line transition-transform duration-200 ease-out bg-bg-column ${
            isMobileMembersOpen
              ? 'translate-x-0 shadow-2xl block'
              : isMembersPanelCollapsed
              ? 'translate-x-full hidden'
              : 'translate-x-full md:translate-x-0 hidden xl:block'
          }`}
        >
          <MemberPanel serverId={serverId} />
        </aside>
      )}

      <UserProfileModal />
      <FloatingLive />
      {!guest && <IncomingCall />}
      {!guest && <HomeOnly />}
    </div>
  )
}
