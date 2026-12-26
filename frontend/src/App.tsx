import { lazy, Suspense } from 'react'
import { BrowserRouter, Routes, Route, Navigate } from 'react-router-dom'
import { AuthProvider } from '@/hooks/useAuth'
import ProtectedRoute from '@/components/layout/ProtectedRoute'
import { ToastContainer } from '@/components/ui/ToastContainer'
import { QuickSwitcher } from '@/components/modals/QuickSwitcher'
import { DesktopTitleBar } from '@/components/layout/DesktopTitleBar'
import AppLayout from '@/components/layout/AppLayout'
import ChannelPage from '@/pages/ChannelPage'
import DmPage from '@/pages/DmPage'
import FriendsPage from '@/pages/FriendsPage'
import WelcomePage from '@/pages/WelcomePage'

// Pages outside the app shell: downloaded only when the route is visited, so the first load
// carries less. (The layout, channel and DM pages stay eager: they render inside the shell.)
const LandingPage = lazy(() => import('@/pages/LandingPage'))
const InvitePage = lazy(() => import('@/pages/InvitePage'))
const ResetPasswordPage = lazy(() => import('@/pages/ResetPasswordPage'))
const AdminPage = lazy(() => import('@/pages/AdminPage'))
const CalendarPage = lazy(() => import('@/pages/CalendarPage'))
const GuestArrivePage = lazy(() => import('@/pages/GuestArrivePage'))
const FederationGoPage = lazy(() => import('@/pages/FederationGoPage'))

/** Same background as the app while a lazy page downloads (no text: nothing to translate). */
function PageFallback() {
  return <div className="h-full bg-[var(--color-bg-primary)]" />
}

export default function App() {
  return (
    <BrowserRouter>
      <AuthProvider>
        {/* Everything lives under /app (Vite `base`); the site root is a 404. */}
        <Suspense fallback={<PageFallback />}>
          <Routes>
            {/* Public */}
            <Route path="/app/invite/:code" element={<InvitePage />} />
            {/* Public: reached from the e-mailed link, with or without a session. */}
            <Route path="/app/reset-password" element={<ResetPasswordPage />} />
            {/* Federation (docs/federation.md 7.4): someone of another instance arrives as a
                guest; and, at home, the page that sends the person to another instance. */}
            <Route path="/app/guest" element={<GuestArrivePage />} />
            <Route
              path="/app/federation/go"
              element={
                <ProtectedRoute guest={<LandingPage />} guestHere>
                  <FederationGoPage />
                </ProtectedRoute>
              }
            />

            {/* /app is the landing page for guests and the app once signed in */}
            <Route
              path="/app"
              element={
                <ProtectedRoute guest={<LandingPage />}>
                  <AppLayout />
                </ProtectedRoute>
              }
            >
              <Route index element={<WelcomePage />} />
              <Route path="servers/:serverId" element={<WelcomePage />} />
              <Route path="servers/:serverId/channels/:channelId" element={<ChannelPage />} />
              <Route path="dm" element={<DmPage />} />
              <Route path="dm/:conversationId" element={<DmPage />} />
              <Route path="friends" element={<FriendsPage />} />
              <Route path="calendar" element={<CalendarPage />} />
            </Route>

            {/* Admin — requires admin role */}
            <Route
              path="/app/admin"
              element={
                <ProtectedRoute requireAdmin>
                  <AdminPage />
                </ProtectedRoute>
              }
            />

            <Route path="*" element={<Navigate to="/app" replace />} />
          </Routes>
        </Suspense>
        <ToastContainer />
        <QuickSwitcher />
        <DesktopTitleBar />
      </AuthProvider>
    </BrowserRouter>
  )
}
