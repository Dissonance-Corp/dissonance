/**
 * The site's front page (the domain root, `home.html`): what Dissonance is, and the download
 * buttons. Always dark like the sign-in page.
 *
 * Art direction, "open signal": oversized grotesk type, mono indexes, the logo's glitch slice and a
 * live waveform. A full-screen opening with the call floating in depth, a marquee, four chapters
 * told beside one sticky picture (stacked on phones), downloads as editorial rows, and a closing
 * with the D growing as it scrolls in. The illustrations are drawn with plain elements (a call, a
 * live with a drawing on it, a chat, an invite), not screenshots, so they stay sharp and follow the
 * app's colors. Motion is CSS (src/home/home.css) plus small observers; with reduced motion
 * everything is still and visible.
 */

import { useCallback, useEffect, useRef, useState, type AnchorHTMLAttributes, type CSSProperties, type PointerEvent as ReactPointerEvent, type ReactNode, type RefObject } from 'react'
import { useTranslation } from 'react-i18next'
import { ArrowRight, ArrowUpRight, Download, Globe, Lock, MessageSquare, Mic, MonitorPlay } from 'lucide-react'
import { dateLocale } from '@/i18n'
import { detectPlatform, latestFile, megabytes, type DownloadFile, type FileKey, type Platform } from '@/lib/downloads'
import '../home/home.css'
// Real screenshots of the app (demo accounts on a local server; the invite code is masked).
import shotApp from '../home/shots/app-live.webp'
import shotVoice from '../home/shots/voice.webp'
import shotLive from '../home/shots/live.webp'
import shotChat from '../home/shots/chat.webp'
import shotInvite from '../home/shots/invite.webp'
import Features from '../home/Features'

const APP = '/app/'

const SYSTEM_NAME: Record<Platform, string> = {
  windows: 'Windows',
  linux: 'Linux',
  mac: 'macOS',
  android: 'Android',
  ios: 'iOS',
  other: '',
}

const reducedMotion = () => typeof window !== 'undefined' && !!window.matchMedia?.('(prefers-reduced-motion: reduce)').matches
const finePointer = () => typeof window !== 'undefined' && !!window.matchMedia?.('(hover: hover) and (pointer: fine)').matches

/** The D of the logo, its middle slice stuttering now and then (the app's update screen does the same). */
function GlitchMark({ className = '' }: { className?: string }) {
  const d = 'M27 24 H49 A26 26 0 0 1 49 76 H27 Z M38 35 H49 A15 15 0 0 1 49 65 H38 Z'
  return (
    <svg viewBox="0 0 100 100" className={className} aria-hidden="true">
      <defs>
        <clipPath id="gm-top"><rect width="100" height="43" /></clipPath>
        <clipPath id="gm-mid"><rect y="43" width="100" height="14" /></clipPath>
        <clipPath id="gm-bot"><rect y="57" width="100" height="43" /></clipPath>
      </defs>
      <g transform="translate(-4.5 0)">
        <path clipPath="url(#gm-top)" fill="white" fillRule="evenodd" d={d} />
        <g className="glitch-slice">
          <path clipPath="url(#gm-mid)" fill="currentColor" fillRule="evenodd" d={d} />
        </g>
        <path clipPath="url(#gm-bot)" fill="white" fillRule="evenodd" d={d} />
      </g>
    </svg>
  )
}

function LogoTile({ size = 'size-9' }: { size?: string }) {
  return (
    <span className={`${size} inline-flex shrink-0 items-center justify-center rounded-[22%] bg-linear-to-br from-brand to-brand-hover text-white/70`}>
      <GlitchMark className="size-[86%]" />
    </span>
  )
}

function useLatest(key: FileKey) {
  const [file, setFile] = useState<DownloadFile | null | undefined>(undefined)
  useEffect(() => {
    let alive = true
    void latestFile(key).then((f) => alive && setFile(f))
    return () => {
      alive = false
    }
  }, [key])
  return file
}

/** Marks `.reveal` elements under `root` with `data-in` once they scroll into view. */
function useReveal(root: RefObject<HTMLElement | null>) {
  useEffect(() => {
    const el = root.current
    if (!el || typeof IntersectionObserver === 'undefined') return
    const io = new IntersectionObserver(
      (entries) => {
        for (const e of entries) {
          if (e.isIntersecting) {
            e.target.setAttribute('data-in', '')
            io.unobserve(e.target)
          }
        }
      },
      { rootMargin: '0px 0px -12% 0px', threshold: 0.12 },
    )
    el.querySelectorAll('.reveal').forEach((n) => io.observe(n))
    return () => io.disconnect()
  }, [root])
}

/** A button that leans toward the pointer (fine pointers only). */
function Magnetic({ children, className = '', ...rest }: AnchorHTMLAttributes<HTMLAnchorElement> & { children: ReactNode }) {
  const ref = useRef<HTMLAnchorElement>(null)
  const onMove = useCallback((e: ReactPointerEvent<HTMLAnchorElement>) => {
    const el = ref.current
    if (!el || e.pointerType !== 'mouse' || reducedMotion()) return
    const r = el.getBoundingClientRect()
    el.style.setProperty('--tx', `${(e.clientX - (r.left + r.width / 2)) * 0.25}px`)
    el.style.setProperty('--ty', `${(e.clientY - (r.top + r.height / 2)) * 0.35}px`)
  }, [])
  const onLeave = useCallback(() => {
    ref.current?.style.setProperty('--tx', '0px')
    ref.current?.style.setProperty('--ty', '0px')
  }, [])
  return (
    <a ref={ref} onPointerMove={onMove} onPointerLeave={onLeave} className={`home-magnetic ${className}`} {...rest}>
      {children}
    </a>
  )
}

/**
 * The main button: the download for this computer, or the web app where there is no app. A browser
 * doesn't tell an Apple Silicon Mac from an Intel one, so on a Mac it goes to the row with both.
 */
function PrimaryAction({ platform, windows, mac, linux, big = false }: { platform: Platform; windows?: DownloadFile | null; mac?: DownloadFile | null; linux?: DownloadFile | null; big?: boolean }) {
  const { t } = useTranslation()
  const file = platform === 'windows' ? windows : platform === 'mac' ? mac : platform === 'linux' ? linux : null
  const cls = `flex items-center justify-center gap-3 rounded-full bg-white font-bold text-bg-rail cursor-pointer hover:shadow-[0_0_0_6px_rgb(118_103_245/0.35)] ${big ? 'h-16 px-9 text-lg' : 'h-14 px-7 text-base'}`
  if (file) {
    return (
      <Magnetic href={platform === 'mac' ? '#baixar' : file.url} className={cls} data-testid="hero-download">
        <Download size={20} aria-hidden />
        {t('site.hero.download', { system: SYSTEM_NAME[platform] })}
      </Magnetic>
    )
  }
  return (
    <Magnetic href={APP} className={cls} data-testid="hero-open">
      <Globe size={20} aria-hidden />
      {t('site.hero.openBrowser')}
    </Magnetic>
  )
}

/** Splits a headline into words that rise one after another (languages without spaces rise as one). */
function Words({ text, start = 0, step = 0.08, still = false }: { text: string; start?: number; step?: number; still?: boolean }) {
  const words = text.split(' ')
  return (
    <>
      {words.map((w, i) => (
        <span key={i}>
          <span className="home-word">
            <span className={still ? 'home-still' : undefined} style={{ '--delay': `${start + i * step}s` } as CSSProperties}>
              {w}
            </span>
          </span>
          {i < words.length - 1 ? ' ' : ''}
        </span>
      ))}
    </>
  )
}

const WAVE = Array.from({ length: 64 }, (_, i) => ({
  h: 0.18 + 0.82 * Math.abs(Math.sin(i * 0.37) * Math.cos(i * 0.11)),
  d: -((i * 0.137) % 1.6),
}))

export default function HomePage() {
  const { t } = useTranslation()
  const [platform] = useState(() => detectPlatform())
  const [motion] = useState(() => !reducedMotion())
  const windows = useLatest('windows')
  const macArm = useLatest('macArm')
  const macIntel = useLatest('macIntel')
  const mac = macArm || macIntel
  const linuxDeb = useLatest('linuxDeb')
  const linuxTar = useLatest('linuxTar')
  const locale = dateLocale()
  const hasApp = (platform === 'windows' && windows) || (platform === 'mac' && mac) || (platform === 'linux' && linuxDeb)
  const noAppFor = ((platform === 'mac' && macArm === null && macIntel === null) || platform === 'ios' || platform === 'android') && SYSTEM_NAME[platform]

  const rootRef = useRef<HTMLDivElement>(null)
  const heroRef = useRef<HTMLElement>(null)
  const tiltRef = useRef<HTMLDivElement>(null)
  const [solidHeader, setSolidHeader] = useState(false)
  useReveal(rootRef)

  // Header turns solid once the page leaves the top.
  useEffect(() => {
    const onScroll = () => setSolidHeader(window.scrollY > 24)
    onScroll()
    window.addEventListener('scroll', onScroll, { passive: true })
    return () => window.removeEventListener('scroll', onScroll)
  }, [])

  // Hero: the glow follows the pointer and the call tilts toward it (desktop, motion allowed).
  useEffect(() => {
    const hero = heroRef.current
    if (!hero || !motion || !finePointer()) return
    let frame = 0
    const onMove = (e: PointerEvent) => {
      cancelAnimationFrame(frame)
      frame = requestAnimationFrame(() => {
        const r = hero.getBoundingClientRect()
        const x = (e.clientX - r.left) / r.width
        const y = (e.clientY - r.top) / r.height
        hero.style.setProperty('--mx', `${x * 100}%`)
        hero.style.setProperty('--my', `${y * 100}%`)
        tiltRef.current?.style.setProperty('--ry', `${(x - 0.5) * 12}deg`)
        tiltRef.current?.style.setProperty('--rx', `${(0.5 - y) * 9}deg`)
      })
    }
    hero.addEventListener('pointermove', onMove)
    return () => {
      cancelAnimationFrame(frame)
      hero.removeEventListener('pointermove', onMove)
    }
  }, [motion])

  const chapters = [
    { icon: <Mic size={20} />, title: t('site.voice.title'), text: t('site.voice.text'), art: <Shot src={shotVoice} width={1200} height={900} alt={t('site.shot.voice')} /> },
    { icon: <MonitorPlay size={20} />, title: t('site.live.title'), text: t('site.live.text'), art: <Shot src={shotLive} width={1200} height={673} alt={t('site.shot.live')} /> },
    { icon: <MessageSquare size={20} />, title: t('site.chat.title'), text: t('site.chat.text'), art: <Shot src={shotChat} width={1200} height={513} alt={t('site.shot.chat')} /> },
    { icon: <Lock size={20} />, title: t('site.private.title'), text: t('site.private.text'), art: <Shot src={shotInvite} width={900} height={835} alt={t('site.shot.invite')} bare className="max-w-[440px]" /> },
  ]

  return (
    <div ref={rootRef} data-fixed-dark data-motion={motion ? '' : undefined} className="home home-grain min-h-[100dvh] overflow-x-clip text-text-primary">
      <a href="#recursos" className="sr-only focus:not-sr-only focus:fixed focus:left-4 focus:top-4 focus:z-50 focus:rounded-full focus:bg-white focus:px-4 focus:py-2 focus:text-bg-rail">
        {t('site.nav.features')}
      </a>

      {/* Header */}
      <header data-solid={solidHeader ? '' : undefined} className="home-header fixed inset-x-0 top-0 z-40">
        <div className="mx-auto flex h-16 max-w-[90rem] items-center gap-6 px-[max(1.25rem,env(safe-area-inset-left))] sm:px-8">
          <a href="/" className="flex items-center gap-2.5" aria-label="Dissonance">
            <LogoTile size="size-8" />
            <span className="home-display text-xl tracking-tight">Dissonance</span>
          </a>
          <nav className="home-mono ml-auto hidden items-center gap-8 text-xs text-text-secondary sm:flex">
            <a href="#recursos" className="transition-colors hover:text-text-primary">{t('site.nav.features')}</a>
            <a href="#funcionalidades" className="transition-colors hover:text-text-primary">{t('site.nav.more')}</a>
            <a href="#baixar" className="transition-colors hover:text-text-primary">{t('site.nav.download')}</a>
          </nav>
          <a href={APP} className="ml-auto flex h-10 items-center gap-1.5 rounded-full border border-white/15 px-5 text-sm font-bold transition-colors hover:bg-white hover:text-bg-rail sm:ml-0">
            {t('site.nav.signIn')}
            <ArrowUpRight size={15} aria-hidden />
          </a>
        </div>
      </header>

      {/* Hero */}
      <section ref={heroRef} className="home-hero relative flex min-h-[100svh] flex-col pt-16">
        <div className="mx-auto grid w-full max-w-[90rem] flex-1 items-center gap-12 px-5 py-12 sm:px-8 lg:grid-cols-[1.15fr_1fr] lg:gap-6">
          <div className="relative z-10">
            <p className="home-mono home-fade-in flex items-center gap-2.5 text-xs text-text-brand" style={{ '--delay': '0.1s' } as CSSProperties}>
              <span className="size-2 rounded-full bg-danger shadow-[0_0_12px_2px_rgb(240_71_71/0.7)]" aria-hidden />
              {t('site.mock.live')}
            </p>
            <h1 className="home-display home-title mt-6 text-[clamp(3.1rem,9.6vw,9.5rem)] uppercase text-balance">
              <Words text={t('site.hero.title')} start={0.15} />
              {motion && (
                <span className="home-title-glitch" aria-hidden="true">
                  <Words text={t('site.hero.title')} still />
                </span>
              )}
            </h1>
            <p className="home-fade-in mt-8 max-w-xl text-lg leading-relaxed text-text-secondary sm:text-xl" style={{ '--delay': '0.7s' } as CSSProperties}>
              {t('site.hero.lead')}
            </p>
            <div className="home-fade-in mt-10 flex flex-col gap-3 sm:flex-row sm:items-center" style={{ '--delay': '0.85s' } as CSSProperties}>
              <PrimaryAction platform={platform} windows={windows} mac={mac} linux={linuxDeb} />
              {hasApp && (
                <a href={APP} className="group flex h-14 items-center justify-center gap-2 rounded-full px-6 text-base font-bold text-text-primary transition-colors hover:text-text-brand">
                  {t('site.hero.openBrowser')}
                  <ArrowRight size={18} className="transition-transform group-hover:translate-x-1" aria-hidden />
                </a>
              )}
            </div>
            {noAppFor && <p className="mt-4 text-sm text-text-muted">{t('site.hero.noInstaller', { system: noAppFor })}</p>}
          </div>

          <div className="home-stage home-fade-in relative flex justify-center lg:justify-end" style={{ '--delay': '0.45s' } as CSSProperties}>
            <div className="home-parallax w-full max-w-[600px]">
              <div className={motion ? 'home-float' : ''}>
                <div ref={tiltRef} className="home-tilt">
                  <Shot src={shotApp} width={1600} height={778} alt={t('site.shot.app')} eager className="max-w-[720px]" />
                </div>
              </div>
            </div>
          </div>
        </div>

        <div className="relative mx-auto w-full max-w-[90rem] px-5 pb-6 sm:px-8" aria-hidden="true">
          <div className="home-wave">
            {WAVE.map((b, i) => (
              <span key={i} style={{ '--h': b.h.toFixed(2), '--d': `${b.d.toFixed(2)}s` } as CSSProperties} />
            ))}
          </div>
          <div className="mt-5 flex items-center justify-between">
            <span className="home-mono text-[10px] text-text-muted">dissonance.com.br</span>
            <span className="home-scroll-cue" />
            <span className="home-mono text-[10px] text-text-muted">01 — 04</span>
          </div>
        </div>
      </section>

      {/* Marquee: the four promises, passing by */}
      <div className="home-marquee overflow-hidden border-y border-white/8 py-6" aria-hidden="true">
        <div className="home-marquee-track">
          {[0, 1].map((copy) => (
            <div key={copy} className="flex shrink-0 items-center">
              {chapters.map((c) => (
                <span key={c.title} className="home-display flex items-center gap-8 pr-8 text-[clamp(1.6rem,3.6vw,3.2rem)] uppercase text-white/85">
                  {c.title}
                  <GlitchMark className="size-[1.1em] text-text-brand" />
                </span>
              ))}
            </div>
          ))}
        </div>
      </div>

      <main id="recursos" className="scroll-mt-16">
        <Story chapters={chapters} />

        <Features />

        {/* Downloads */}
        <section id="baixar" className="scroll-mt-16 px-5 py-28 sm:px-8 sm:py-36">
          <div className="mx-auto max-w-[90rem]">
            <div className="grid gap-6 lg:grid-cols-[1fr_auto] lg:items-end">
              <h2 className="home-display reveal text-[clamp(2.8rem,8vw,7.5rem)] uppercase">{t('site.download.title')}</h2>
              <p className="reveal max-w-sm text-lg text-text-secondary lg:pb-4 lg:text-right" style={{ '--delay': '0.1s' } as CSSProperties}>
                {t('site.download.lead')}
              </p>
            </div>
            <div className="mt-14 border-t border-white/10">
              <DownloadRow index="A" name="Windows" hint={t('site.download.windowsHint')} files={[{ label: t('site.download.get'), file: windows }]} locale={locale} current={platform === 'windows'} />
              <DownloadRow
                index="B"
                name="macOS"
                hint={t('site.download.macHint')}
                files={[{ label: 'Apple Silicon', file: macArm }, { label: 'Intel', file: macIntel }]}
                locale={locale}
                current={platform === 'mac'}
              />
              <DownloadRow
                index="C"
                name="Linux"
                hint={t('site.download.linuxHint')}
                files={[{ label: '.deb', file: linuxDeb }, { label: '.tar.gz', file: linuxTar }]}
                locale={locale}
                current={platform === 'linux'}
              />
              <div
                className="home-row reveal grid gap-5 border-b border-white/10 px-1 py-8 sm:px-4 md:grid-cols-[4rem_1fr_1.2fr_17rem] md:items-center"
                data-current={platform === 'android' || platform === 'ios' ? '' : undefined}
              >
                <span className="home-mono hidden text-xs text-text-muted md:block">D</span>
                <h3 className="home-display flex items-center gap-3 text-4xl sm:text-5xl">
                  {t('site.download.browser')}
                </h3>
                <p className="text-sm text-text-secondary">{t('site.download.browserHint')}</p>
                <a href={APP} className="flex h-12 items-center justify-center gap-2 rounded-full bg-white px-6 md:justify-self-end text-sm font-bold text-bg-rail transition-transform hover:-translate-y-0.5">
                  {t('site.hero.openBrowser')}
                  <ArrowRight size={16} aria-hidden />
                </a>
              </div>
            </div>
          </div>
        </section>

        {/* Closing call */}
        <section className="home-hero relative overflow-hidden px-5 pb-32 pt-20 text-center sm:px-8">
          <div className="home-mark-grow mx-auto flex size-[min(46vw,15rem)] items-center justify-center rounded-[22%] bg-linear-to-br from-brand to-brand-hover text-white/70 shadow-[0_40px_120px_rgb(118_103_245/0.45)]">
            <GlitchMark className="size-[86%]" />
          </div>
          <h2 className="home-display reveal mt-14 text-[clamp(3rem,11vw,10rem)] uppercase">{t('site.cta.title')}</h2>
          <p className="reveal mx-auto mt-6 max-w-xl text-lg text-text-secondary sm:text-xl" style={{ '--delay': '0.1s' } as CSSProperties}>
            {t('site.cta.text')}
          </p>
          <div className="reveal mt-12 flex justify-center" style={{ '--delay': '0.2s' } as CSSProperties}>
            <PrimaryAction platform={platform} windows={windows} mac={mac} linux={linuxDeb} big />
          </div>
        </section>
      </main>

      <footer className="border-t border-white/8 px-5 py-10 sm:px-8">
        <div className="mx-auto flex max-w-[90rem] flex-wrap items-center gap-x-4 gap-y-3 text-sm text-text-muted">
          <LogoTile size="size-7" />
          <span className="home-display text-lg text-text-primary">Dissonance</span>
          <span className="home-mono text-[11px]">{t('site.footer.tagline')}</span>
          <a href={APP} className="ml-auto flex items-center gap-1.5 font-semibold text-text-secondary transition-colors hover:text-text-primary">
            {t('site.nav.signIn')}
            <ArrowUpRight size={15} aria-hidden />
          </a>
        </div>
        <GameCredits />
      </footer>
    </div>
  )
}

type Chapter = { icon: ReactNode; title: string; text: string; art: ReactNode }

/**
 * Four chapters. On wide screens the picture stays pinned on the left and changes with the
 * chapter in the middle of the viewport; on narrow screens each chapter carries its own picture.
 */
function Story({ chapters }: { chapters: Chapter[] }) {
  const [active, setActive] = useState(0)
  const refs = useRef<(HTMLElement | null)[]>([])

  useEffect(() => {
    if (typeof IntersectionObserver === 'undefined') return
    const io = new IntersectionObserver(
      (entries) => {
        for (const e of entries) {
          if (e.isIntersecting) setActive(Number((e.target as HTMLElement).dataset.index))
        }
      },
      { rootMargin: '-45% 0px -45% 0px' },
    )
    refs.current.forEach((el) => el && io.observe(el))
    return () => io.disconnect()
  }, [])

  const total = String(chapters.length).padStart(2, '0')
  return (
    <div className="relative mx-auto max-w-[90rem] px-5 sm:px-8 lg:grid lg:grid-cols-[1.1fr_1fr] lg:gap-16">
      {/* Pinned picture (wide screens) */}
      <div className="sticky top-0 hidden h-[100dvh] items-center lg:flex">
        <div className="relative flex h-[min(70vh,560px)] w-full items-center justify-center">
          {chapters.map((c, i) => (
            <div key={c.title} className="home-art absolute inset-0 flex items-center justify-center" data-active={i === active ? '' : undefined}>
              {c.art}
            </div>
          ))}
          <div className="absolute -bottom-4 left-0 flex w-full items-center gap-4">
            <span className="home-mono text-xs text-text-secondary tabular-nums">
              {String(active + 1).padStart(2, '0')} / {total}
            </span>
            <div className="flex flex-1 gap-2">
              {chapters.map((c, i) => (
                <span key={c.title} className="home-tick h-0.5 flex-1 rounded-full bg-white/15" data-active={i <= active ? '' : undefined} />
              ))}
            </div>
          </div>
        </div>
      </div>

      {/* Chapters */}
      <div>
        {chapters.map((c, i) => (
          <section
            key={c.title}
            ref={(el) => {
              refs.current[i] = el
            }}
            data-index={i}
            data-active={i === active ? '' : undefined}
            className="home-chapter flex flex-col justify-center gap-10 py-20 lg:min-h-[100dvh] lg:py-0"
          >
            <div className="reveal flex justify-center lg:hidden">
              {c.art}
            </div>
            <div>
              <div className="reveal flex items-center gap-4">
                <span className="home-display home-chapter-index text-[clamp(4rem,9vw,8rem)] tabular-nums">{String(i + 1).padStart(2, '0')}</span>
                <span className="inline-flex size-11 items-center justify-center rounded-full border border-white/12 text-text-brand">{c.icon}</span>
              </div>
              <h2 className="home-display reveal mt-6 text-[clamp(2.2rem,4.6vw,4.4rem)] text-balance" style={{ '--delay': '0.08s' } as CSSProperties}>
                {c.title}
              </h2>
              <p className="reveal mt-6 max-w-lg text-lg leading-relaxed text-text-secondary" style={{ '--delay': '0.16s' } as CSSProperties}>
                {c.text}
              </p>
            </div>
          </section>
        ))}
      </div>
    </div>
  )
}

function DownloadRow({
  index,
  name,
  hint,
  files,
  locale,
  current,
}: {
  index: string
  name: string
  hint: string
  files: { label: string; file: DownloadFile | null | undefined }[]
  locale: string
  current: boolean
}) {
  const { t } = useTranslation()
  const shown = files.find((f) => f.file)?.file
  return (
    <article
      className="home-row reveal grid gap-5 border-b border-white/10 px-1 py-8 sm:px-4 md:grid-cols-[4rem_1fr_1.2fr_17rem] md:items-center"
      data-current={current ? '' : undefined}
      data-testid={`download-${name.toLowerCase()}`}
    >
      <span className="home-mono hidden text-xs text-text-muted md:block">{index}</span>
      <h3 className="home-display flex items-center gap-3 text-4xl sm:text-5xl">
        {name}
        {current && <span className="size-2.5 rounded-full bg-brand shadow-[0_0_14px_3px_rgb(118_103_245/0.7)]" aria-hidden />}
      </h3>
      <div>
        <p className="text-sm text-text-secondary">{hint}</p>
        <p className="home-mono mt-2 text-[11px] text-text-muted tabular-nums">
          {shown ? t('site.download.version', { version: shown.version, size: megabytes(shown.size, locale) }) : shown === null || files.every((f) => f.file === null) ? t('site.download.unavailable') : ' '}
        </p>
      </div>
      <div className="flex gap-2 md:justify-end">
        {files.map(({ label, file }) =>
          file ? (
            <a key={label} href={file.url} className="flex h-12 flex-1 items-center justify-center gap-2 rounded-full bg-brand px-6 text-sm font-bold text-white transition-colors hover:bg-brand-hover md:flex-none">
              <Download size={16} aria-hidden />
              {label}
            </a>
          ) : (
            <span key={label} className="flex h-12 flex-1 items-center justify-center rounded-full border border-white/10 px-6 text-sm font-bold text-text-muted md:flex-none" aria-disabled="true">
              {label}
            </span>
          ),
        )}
      </div>
    </article>
  )
}

// ---------------------------------------------------------------------------
// Screenshots
// ---------------------------------------------------------------------------

/**
 * A screenshot of the app in a thin window frame (`bare`: no frame, for a dialog that has its own).
 * Width and height are the file's, so the page keeps its place while the picture loads.
 */
function Shot({
  src,
  alt,
  width,
  height,
  eager = false,
  bare = false,
  className = '',
}: {
  src: string
  alt: string
  width: number
  height: number
  eager?: boolean
  bare?: boolean
  className?: string
}) {
  const img = (
    <img
      src={src}
      alt={alt}
      width={width}
      height={height}
      loading={eager ? 'eager' : 'lazy'}
      decoding="async"
      fetchPriority={eager ? 'high' : 'auto'}
      className={`block h-auto w-full ${bare ? 'rounded-2xl' : ''}`}
    />
  )
  if (bare) return <figure className={`home-shot w-full shadow-[0_40px_100px_rgba(0,0,0,.6)] ${className}`}>{img}</figure>
  return (
    <figure
      className={`home-shot w-full max-w-[600px] overflow-hidden rounded-2xl border border-white/10 bg-bg-rail shadow-[0_40px_100px_rgba(0,0,0,.6),0_0_0_1px_rgba(118,103,245,.08)] ${className}`}
    >
      <div className="flex h-7 items-center gap-1.5 border-b border-white/5 px-3" aria-hidden="true">
        <span className="size-2.5 rounded-full bg-white/15" />
        <span className="size-2.5 rounded-full bg-white/15" />
        <span className="size-2.5 rounded-full bg-white/15" />
      </div>
      <div className="home-shot-img overflow-hidden">{img}</div>
    </figure>
  )
}

/**
 * The game screenshots are other people's work under free licenses: who made them, under which
 * license, and that they were changed (CC BY-SA 3.0 asks for all three). Names and licenses are
 * proper names, so only the sentence around them is translated.
 */
function GameCredits() {
  const { t } = useTranslation()
  const link = 'underline decoration-white/20 underline-offset-2 hover:text-text-secondary'
  const [before, middle, after] = t('site.footer.credits', { zeroad: '@@zeroad@@', veloren: '@@veloren@@' }).split(/@@zeroad@@|@@veloren@@/)
  return (
    <p className="mx-auto mt-6 max-w-[90rem] text-xs leading-relaxed text-text-muted">
      {before}
      <a className={link} href="https://commons.wikimedia.org/wiki/File:0_A.D._alpha_25_-_playing_as_Spartans.jpg" rel="noopener" target="_blank">
        0 A.D. (Wildfire Games, CC BY-SA 3.0)
      </a>
      {middle}
      <a className={link} href="https://commons.wikimedia.org/wiki/File:Veloren_Savannah_Screenshot.jpg" rel="noopener" target="_blank">
        Veloren (Veloren Project, GPL 3.0)
      </a>
      {after}
    </p>
  )
}
