/**
 * The front page's "everything that comes with it" section: a bento of what Dissonance does beyond
 * the four chapters. Two large cards carry their own small animation (the in-game overlay opening on
 * Ctrl+Tab, a message being decrypted); the rest are short cards whose titles and texts are the
 * guided tour's own (tour.feature.*), so the site and the app describe a feature the same way.
 * A light follows the pointer across the grid (fine pointers only).
 */

import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { AudioLines, BellRing, ChartColumn, Gamepad2, MessageSquareText, MessagesSquare, Search, ShieldCheck, Video } from 'lucide-react'

const reducedMotion = () => typeof window !== 'undefined' && !!window.matchMedia?.('(prefers-reduced-motion: reduce)').matches

export default function Features() {
  const { t } = useTranslation()
  const gridRef = useRef<HTMLDivElement>(null)

  // The light that follows the pointer: one listener on the grid, each card reads its own offset.
  useEffect(() => {
    const grid = gridRef.current
    if (!grid || reducedMotion() || !window.matchMedia?.('(hover: hover) and (pointer: fine)').matches) return
    let frame = 0
    const onMove = (e: PointerEvent) => {
      cancelAnimationFrame(frame)
      frame = requestAnimationFrame(() => {
        grid.querySelectorAll<HTMLElement>('.home-card').forEach((card) => {
          const r = card.getBoundingClientRect()
          card.style.setProperty('--cx', `${e.clientX - r.left}px`)
          card.style.setProperty('--cy', `${e.clientY - r.top}px`)
        })
      })
    }
    grid.addEventListener('pointermove', onMove)
    return () => {
      cancelAnimationFrame(frame)
      grid.removeEventListener('pointermove', onMove)
    }
  }, [])

  const small: { icon: ReactNode; key: string }[] = [
    { icon: <Video size={20} />, key: 'camera' },
    { icon: <AudioLines size={20} />, key: 'soundboard' },
    { icon: <MessagesSquare size={20} />, key: 'callChat' },
    { icon: <ChartColumn size={20} />, key: 'polls' },
    { icon: <MessageSquareText size={20} />, key: 'threads' },
    { icon: <BellRing size={20} />, key: 'reminders' },
    { icon: <Search size={20} />, key: 'messageSearch' },
    { icon: <Gamepad2 size={20} />, key: 'games' },
  ]

  return (
    <section id="funcionalidades" className="scroll-mt-16 px-5 py-28 sm:px-8 sm:py-36" aria-labelledby="features-title">
      <div className="mx-auto max-w-[90rem]">
        <div className="grid gap-6 lg:grid-cols-[1fr_auto] lg:items-end">
          <h2 id="features-title" className="home-display reveal text-[clamp(2.6rem,7vw,6.5rem)] uppercase text-balance">
            {t('site.features.title')}
          </h2>
          <p className="reveal max-w-sm text-lg text-text-secondary lg:pb-3 lg:text-right" style={{ '--delay': '0.1s' } as CSSProperties}>
            {t('site.features.lead')}
          </p>
        </div>

        <div ref={gridRef} className="mt-14 grid grid-cols-2 gap-3 lg:grid-cols-4">
          <article className="home-card reveal col-span-2 flex flex-col lg:row-span-2">
            <div className="flex items-center gap-3">
              <span className="home-card-icon"><Gamepad2 size={20} /></span>
              <span className="home-mono rounded-full border border-white/10 px-2.5 py-1 text-[10px] text-text-secondary">{t('site.feature.desktop')}</span>
            </div>
            <h3 className="home-display mt-6 text-3xl sm:text-4xl">{t('site.feature.overlay.title')}</h3>
            <p className="mt-3 max-w-md text-text-secondary">{t('site.feature.overlay.body')}</p>
            <OverlayDemo />
          </article>

          {small.slice(0, 4).map((f, i) => (
            <SmallCard key={f.key} icon={f.icon} title={t(`tour.feature.${f.key}.title`)} body={t(`tour.feature.${f.key}.body`)} delay={0.05 * (i + 1)} />
          ))}

          <article className="home-card reveal col-span-2 flex flex-col lg:row-span-2 lg:col-start-3 lg:row-start-3">
            <span className="home-card-icon"><ShieldCheck size={20} /></span>
            <h3 className="home-display mt-6 text-3xl sm:text-4xl">{t('tour.feature.e2ee.title')}</h3>
            <p className="mt-3 max-w-md text-text-secondary">{t('site.feature.e2ee.body')}</p>
            <CipherDemo text={t('site.feature.e2ee.sample')} />
          </article>

          {small.slice(4).map((f, i) => (
            <SmallCard key={f.key} icon={f.icon} title={t(`tour.feature.${f.key}.title`)} body={t(`tour.feature.${f.key}.body`)} delay={0.05 * (i + 1)} />
          ))}
        </div>
      </div>
    </section>
  )
}

function SmallCard({ icon, title, body, delay }: { icon: ReactNode; title: string; body: string; delay: number }) {
  return (
    <article className="home-card reveal flex flex-col gap-4" style={{ '--delay': `${delay}s` } as CSSProperties}>
      <span className="home-card-icon">{icon}</span>
      <div>
        <h3 className="text-lg font-bold">{title}</h3>
        <p className="mt-1.5 text-sm leading-relaxed text-text-secondary">{body}</p>
      </div>
    </article>
  )
}

/** Keycaps pressed in a loop and the overlay panel that opens over a game. Decorative. */
function OverlayDemo() {
  const { t } = useTranslation()
  return (
    <div className="home-overlay-demo relative mt-8 flex flex-1 items-end overflow-hidden rounded-2xl border border-white/8 p-5" aria-hidden="true">
      <div className="home-overlay-panel absolute right-4 top-4 w-[min(15rem,60%)] rounded-xl border border-white/10 bg-bg-rail/85 p-3 backdrop-blur">
        <div className="flex items-center gap-2 text-[11px] font-bold text-text-secondary">
          <span className="size-1.5 rounded-full bg-success" /> Raid de quinta
        </div>
        <div className="mt-2.5 flex -space-x-1.5">
          {['bg-warning', 'bg-success', 'bg-text-link', 'bg-brand'].map((c, i) => (
            <span key={c} className={`size-6 rounded-full border-2 border-bg-rail ${c} ${i === 1 ? 'ring-2 ring-success' : ''}`} />
          ))}
        </div>
        <div className="mt-3 space-y-1.5">
          <span className="block h-2 w-4/5 rounded-full bg-white/12" />
          <span className="block h-2 w-3/5 rounded-full bg-white/8" />
        </div>
      </div>
      <div className="flex items-center gap-2">
        <kbd className="home-key home-key-a">{t('site.key.ctrl')}</kbd>
        <span className="text-text-muted">+</span>
        <kbd className="home-key home-key-b">{t('site.key.tab')}</kbd>
      </div>
    </div>
  )
}

const GLYPHS = 'ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz0123456789+/='

/** A message that scrambles into ciphertext and resolves back, letter by letter. Static with reduced motion. */
function CipherDemo({ text }: { text: string }) {
  const [shown, setShown] = useState(text)
  const ref = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (reducedMotion()) return
    const el = ref.current
    let timer = 0
    let visible = true
    const io = typeof IntersectionObserver !== 'undefined' ? new IntersectionObserver(([e]) => (visible = e.isIntersecting)) : null
    if (el && io) io.observe(el)
    let phase = 0 // 0..1 scrambling up, then resolving
    let dir = 1
    let hold = 0
    const tick = () => {
      if (visible) {
        if (hold > 0) hold--
        else {
          phase += dir * 0.04
          if (phase >= 1) { phase = 1; dir = -1; hold = 18 }
          if (phase <= 0) { phase = 0; dir = 1; hold = 40 }
        }
        const chars = [...text]
        const cut = Math.round(chars.length * phase)
        setShown(chars.map((c, i) => (i < cut && c !== ' ' ? GLYPHS[(Math.random() * GLYPHS.length) | 0] : c)).join(''))
      }
      timer = window.setTimeout(tick, 60)
    }
    timer = window.setTimeout(tick, 600)
    return () => {
      window.clearTimeout(timer)
      io?.disconnect()
    }
  }, [text])

  return (
    <div ref={ref} className="mt-8 flex flex-1 flex-col justify-end gap-3" aria-hidden="true">
      <div className="max-w-sm self-start rounded-2xl rounded-bl-md border border-white/8 bg-white/[0.04] px-4 py-3 font-mono text-sm text-text-primary">{shown}</div>
      <div className="home-mono flex items-center gap-2 text-[10px] text-text-brand">
        <ShieldCheck size={12} /> E2EE · MLS
      </div>
    </div>
  )
}
