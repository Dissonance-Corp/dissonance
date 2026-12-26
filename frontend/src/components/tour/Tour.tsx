import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useLocation, useNavigate } from 'react-router-dom'
import {
  AlarmClock,
  AudioLines,
  BarChart3,
  CalendarDays,
  Cast,
  Gamepad2,
  Hash,
  Headphones,
  Lock,
  MessageSquare,
  MessageSquareText,
  MessagesSquare,
  MonitorUp,
  Music,
  Palette,
  PenLine,
  Search,
  Server,
  Sparkles,
  TextSearch,
  UserPlus,
  UserRound,
  Users,
  Video,
  Volume2,
  X,
  type LucideIcon,
} from 'lucide-react'
import logo from '@/images/logo_vetorizada.png'
import { CARD_W, placeCard, stepsShown, TARGET_WAIT_MS, useTourStore, type TourFeature, type TourTarget } from '@/lib/tour'

const ICONS: Record<string, LucideIcon> = {
  welcome: Sparkles,
  home: MessageSquare,
  addFriend: UserPlus,
  search: Search,
  servers: Server,
  channels: Hash,
  voiceChannel: Volume2,
  invite: UserPlus,
  members: Users,
  call: AudioLines,
  calendar: CalendarDays,
  more: Sparkles,
  voice: Headphones,
  settings: Palette,
  me: UserRound,
  done: Sparkles,
}

const FEATURE_ICONS: Record<TourFeature, LucideIcon> = {
  screen: MonitorUp,
  draw: PenLine,
  camera: Video,
  soundboard: Music,
  callChat: MessagesSquare,
  tv: Cast,
  polls: BarChart3,
  threads: MessageSquareText,
  reminders: AlarmClock,
  messageSearch: TextSearch,
  e2ee: Lock,
  games: Gamepad2,
}

/** Room around the lit part. */
const PAD = 6

interface Box {
  x: number
  y: number
  w: number
  h: number
}

/** Where the step's part is on screen now (the first one shown, if the layout has two). */
function findTarget(target: TourTarget | null): Box | null {
  if (!target || typeof document === 'undefined') return null
  for (const el of document.querySelectorAll<HTMLElement>(`[data-tour="${target}"]`)) {
    const r = el.getBoundingClientRect()
    if (r.width > 0 && r.height > 0) {
      // Only what shows: a long channel list, or a panel at the window's edge (the members).
      const edge = 4
      const left = Math.max(r.left - PAD, edge)
      const right = Math.min(r.right + PAD, window.innerWidth - edge)
      const top = Math.max(r.top - PAD, edge)
      const bottom = Math.min(r.bottom + PAD, window.innerHeight - edge)
      return { x: left, y: top, w: Math.max(right - left, 0), h: Math.max(bottom - top, 0) }
    }
  }
  return null
}

const same = (a: Box | null, b: Box | null) =>
  a === b || (!!a && !!b && Math.abs(a.x - b.x) < 0.5 && Math.abs(a.y - b.y) < 0.5 && Math.abs(a.w - b.w) < 0.5 && Math.abs(a.h - b.h) < 0.5)

/**
 * The tour (`lib/tour`): the screen dims, a glowing cut-out slides to each part in turn, and a
 * card beside it says what it is. It goes into a server to show what lives there, and two cards
 * in the middle show what can't be pointed at (a call's tools, and more). Arrows move, Esc
 * closes; clicks on the app wait until it's over.
 */
export function Tour() {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const location = useLocation()
  const { open, step, dir, next: nextOf, back, close } = useTourStore()
  // The server it shows: the first in the rail, as it opens.
  const serverId = useMemo(
    () => (open ? (document.querySelector('[data-tour="server"]')?.getAttribute('data-server-id') ?? null) : null),
    [open],
  )
  // Which steps this time: decided as it opens, from what the screen has.
  const steps = useMemo(() => (open ? stepsShown((target) => findTarget(target) !== null, serverId !== null) : []), [open, serverId])
  const total = steps.length
  const next = useCallback(() => nextOf(total), [nextOf, total])
  const current = steps[step]
  const [box, setBox] = useState<Box | null>(null)
  const [screen, setScreen] = useState({ w: window.innerWidth, h: window.innerHeight })
  const [cardH, setCardH] = useState(220)
  const card = useRef<HTMLDivElement>(null)
  const primary = useRef<HTMLButtonElement>(null)
  const stepStarted = useRef(0)

  // The step's place: the home screen, or the server it shows.
  useEffect(() => {
    if (!open || !current?.place) return
    if (current.place === 'server' && serverId) {
      if (!location.pathname.startsWith(`/app/servers/${serverId}`)) navigate(`/app/servers/${serverId}`)
    } else if (current.place === 'home' && location.pathname !== '/app/dm' && location.pathname !== '/app') {
      navigate('/app/dm')
    }
  }, [open, current, serverId, location.pathname, navigate])

  // The part follows the layout (a resize, a page coming in, a scroll), checked every frame. A
  // part that doesn't show up in time is passed by, the way the tour was going.
  useLayoutEffect(() => {
    if (!open) return
    stepStarted.current = performance.now()
    let frame = 0
    const follow = () => {
      const found = findTarget(current?.target ?? null)
      setBox((before) => (same(before, found) ? before : found))
      setScreen((s) => (s.w === window.innerWidth && s.h === window.innerHeight ? s : { w: window.innerWidth, h: window.innerHeight }))
      if (card.current) {
        const h = card.current.offsetHeight
        setCardH((before) => (Math.abs(before - h) < 1 ? before : h))
      }
      if (current?.target && !found && performance.now() - stepStarted.current > TARGET_WAIT_MS) {
        stepStarted.current = performance.now()
        if (dir > 0) nextOf(total)
        else back()
      }
      frame = requestAnimationFrame(follow)
    }
    follow()
    return () => cancelAnimationFrame(frame)
  }, [open, current, dir, nextOf, back, total])

  const onKey = useCallback(
    (e: KeyboardEvent) => {
      if (e.key === 'Escape') close()
      else if (e.key === 'ArrowRight') next()
      else if (e.key === 'ArrowLeft') back()
      else return
      e.preventDefault()
      e.stopPropagation()
    },
    [close, next, back],
  )

  useEffect(() => {
    if (!open) return
    window.addEventListener('keydown', onKey, true)
    return () => window.removeEventListener('keydown', onKey, true)
  }, [open, onKey])

  // The main key takes the focus at each step (Enter and Space move on).
  useEffect(() => {
    if (open) primary.current?.focus({ preventScroll: true })
  }, [open, step])

  if (!open || !current) return null

  const first = step === 0
  const last = step === total - 1
  const middle = current.target === null
  // A part not on screen yet (a page coming in): nothing lit, the card in the middle meanwhile.
  const lit = middle ? null : box
  const place = placeCard(lit, screen.w, screen.h, cardH)
  const Icon = ICONS[current.id] ?? Sparkles
  const spot = lit ?? { x: screen.w / 2, y: screen.h / 2, w: 0, h: 0 }
  const features = current.features ?? []
  const centerW = Math.min(features.length ? 560 : 440, screen.w - 24)
  const wide = !lit && place.sheet === null
  // Its part isn't on screen yet (a server's page coming in): only the dim, until it shows (or
  // the step is passed by), so the card never flashes in the middle first.
  const waiting = current.target !== null && !box

  return (
    <div className="fixed inset-0 z-[100]" data-testid="tour" data-step={current.id}>
      {/* Clicks on the app wait until the tour is over. */}
      <div className="absolute inset-0" aria-hidden />

      {/* The cut-out: everything else dims; its ring glows in the theme's color. */}
      <div
        aria-hidden
        className="tour-move pointer-events-none fixed"
        style={{
          left: spot.x,
          top: spot.y,
          width: spot.w,
          height: spot.h,
          borderRadius: lit ? 14 : 999,
          boxShadow: lit
            ? '0 0 0 2px var(--color-brand), 0 0 32px 6px color-mix(in srgb, var(--color-brand) 45%, transparent), 0 0 0 9999px rgb(4 5 9 / 0.68)'
            : '0 0 0 9999px rgb(4 5 9 / 0.72)',
        }}
      />
      {lit && (
        <div
          aria-hidden
          className="tour-move tour-ring pointer-events-none fixed"
          style={{ left: lit.x - 5, top: lit.y - 5, width: lit.w + 10, height: lit.h + 10, borderRadius: 18, border: '2px solid var(--color-brand)' }}
        />
      )}

      <div
        ref={card}
        role="dialog"
        aria-modal="true"
        aria-labelledby="tour-title"
        aria-describedby="tour-body"
        aria-hidden={waiting || undefined}
        className="tour-move fixed transition-opacity duration-200"
        style={{
          ...(place.sheet
            ? { left: 12, right: 12, top: place.top }
            : wide
              ? { left: (screen.w - centerW) / 2, top: place.top, width: centerW }
              : { left: place.left, top: place.top, width: CARD_W }),
          opacity: waiting ? 0 : 1,
          pointerEvents: waiting ? 'none' : undefined,
        }}
      >
        <div key={current.id} className="tour-in overflow-hidden rounded-2xl border border-border bg-bg-primary text-text-primary shadow-2xl">
          {middle && (
            // The middle cards: the logo (welcome, end) or the step's icon over a glow of the theme's color.
            <div
              className={`relative flex items-center justify-center ${features.length ? 'h-20' : 'h-28'}`}
              style={{ background: 'radial-gradient(120% 140% at 50% 0%, color-mix(in srgb, var(--color-brand) 55%, transparent), transparent 70%)' }}
            >
              {features.length ? (
                <span className="flex h-12 w-12 items-center justify-center rounded-2xl bg-brand text-white shadow-lg">
                  <Icon size={24} />
                </span>
              ) : (
                <img src={logo} alt="" className="h-16 w-16 object-contain drop-shadow-lg" />
              )}
            </div>
          )}
          <div className={middle ? 'px-6 pb-5 pt-1' : 'p-5'}>
            <div className="flex items-center gap-3">
              {!middle && (
                <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-brand text-white shadow-md">
                  <Icon size={20} />
                </span>
              )}
              <div className="min-w-0 flex-1">
                <p className="text-[11px] font-extrabold uppercase tracking-wider text-text-brand">{t('tour.step', { n: step + 1, total })}</p>
                <h2 id="tour-title" className={`font-extrabold leading-snug ${middle ? 'text-xl' : 'text-base'}`}>
                  {t(`tour.${current.id}.title`)}
                </h2>
              </div>
              {!last && (
                <button
                  type="button"
                  onClick={close}
                  title={t('tour.skip')}
                  aria-label={t('tour.skip')}
                  className="self-start rounded-lg p-1.5 text-text-muted hover:bg-bg-surface hover:text-text-primary cursor-pointer"
                >
                  <X size={16} />
                </button>
              )}
            </div>
            <p id="tour-body" className="mt-2 text-sm leading-relaxed text-text-secondary">
              {t(`tour.${current.id}.body`)}
            </p>

            {features.length > 0 && (
              <ul className="mt-4 grid grid-cols-2 gap-2 sm:grid-cols-3" data-testid="tour-features">
                {features.map((f, i) => {
                  const FeatureIcon = FEATURE_ICONS[f]
                  return (
                    <li
                      key={f}
                      className="tour-in rounded-xl border border-line bg-bg-secondary p-3"
                      style={{ animationDelay: `${60 + i * 45}ms`, animationFillMode: 'both' }}
                    >
                      <span className="flex h-8 w-8 items-center justify-center rounded-lg bg-brand/15 text-text-brand">
                        <FeatureIcon size={16} />
                      </span>
                      <p className="mt-2 text-[13px] font-bold leading-tight text-text-primary">{t(`tour.feature.${f}.title`)}</p>
                      <p className="mt-0.5 text-[11px] leading-snug text-text-muted">{t(`tour.feature.${f}.body`)}</p>
                    </li>
                  )
                })}
              </ul>
            )}

            {/* How far along: one bar per step. */}
            <div className="mt-4 flex gap-1" aria-hidden>
              {steps.map((s, i) => (
                <span key={s.id} className={`h-1 flex-1 rounded-full transition-colors duration-300 ${i <= step ? 'bg-brand' : 'bg-bg-surface'}`} />
              ))}
            </div>

            <div className="mt-4 flex items-center gap-2">
              {first ? (
                <button type="button" onClick={close} className="h-9 rounded-lg px-3 text-sm font-semibold text-text-secondary hover:bg-bg-surface hover:text-text-primary cursor-pointer">
                  {t('tour.later')}
                </button>
              ) : (
                !last && (
                  <button type="button" onClick={close} className="h-9 rounded-lg px-3 text-sm font-semibold text-text-muted hover:bg-bg-surface hover:text-text-primary cursor-pointer">
                    {t('tour.skip')}
                  </button>
                )
              )}
              <span className="flex-1" />
              {!first && !last && (
                <button type="button" onClick={back} className="h-9 rounded-lg px-3 text-sm font-semibold text-text-secondary hover:bg-bg-surface hover:text-text-primary cursor-pointer">
                  {t('tour.back')}
                </button>
              )}
              <button
                ref={primary}
                type="button"
                onClick={next}
                className="h-9 rounded-lg bg-brand px-4 text-sm font-bold text-white shadow-md transition-colors hover:bg-brand-hover cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-brand/60 focus-visible:ring-offset-2 focus-visible:ring-offset-bg-primary"
              >
                {t(first ? 'tour.start' : last ? 'tour.finish' : 'tour.next')}
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  )
}
