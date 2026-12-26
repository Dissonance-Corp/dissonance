import { useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import * as DropdownMenu from '@radix-ui/react-dropdown-menu'
import * as Dialog from '@radix-ui/react-dialog'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import {
  Check,
  Copy,
  Download,
  Globe,
  Lock,
  MoreHorizontal,
  Palette,
  Pencil,
  Plus,
  Search,
  Sparkles,
  Trash2,
  Upload,
  Users,
} from 'lucide-react'
import { dateLocale } from '@/i18n'
import { useAuth } from '@/hooks/useAuth'
import { isPlatformAdmin } from '@/lib/platformRoles'
import { customKey, customThemeId, isCustomTheme, useThemeStore } from '@/stores/themeStore'
import { useThemeEditorStore, type ThemeDraft } from '@/stores/themeEditorStore'
import { adoptTheme, useThemeTryStore } from '@/stores/themeTryStore'
import { fromFile, themesApi, toFile, ThemeApiError, type CustomTheme, type GallerySort } from '@/lib/themesApi'
import { THEME_LIST, type ThemeInfo } from '@/theme/themeList'
import { ALL_TOKENS } from '@/theme/tokens'
import { draftFromBuiltin, draftFromCustom, draftFromSource, randomSource } from '@/theme/drafts'
import { ThemePreview } from '@/components/theme/ThemePreview'
import { toast } from '@/stores/toastStore'
import type { Base } from '@/theme/colorMath'

const CONTENT =
  'z-[90] min-w-[208px] rounded-[14px] border border-bg-surface bg-bg-column p-1.5 text-text-normal shadow-[0_18px_44px_rgba(0,0,0,0.6)] outline-none'
const ITEM =
  'flex h-8 cursor-pointer select-none items-center gap-2.5 rounded-lg px-2.5 text-[12.5px] font-semibold outline-none data-[highlighted]:bg-bg-surface'
const DANGER = `${ITEM} text-text-danger data-[highlighted]:bg-text-danger/12`
const LABEL = 'mb-3 text-xs font-extrabold uppercase tracking-wider text-text-muted'

function compact(n: number) {
  return new Intl.NumberFormat(dateLocale(), { notation: 'compact' }).format(n)
}

/** Saves a theme as a file (browser download; the desktop app's too). */
function download(theme: CustomTheme) {
  const blob = new Blob([JSON.stringify(toFile(theme), null, 2)], { type: 'application/json' })
  const url = URL.createObjectURL(blob)
  const a = document.createElement('a')
  a.href = url
  a.download = `${theme.name.replace(/[^\p{L}\p{N}-]+/gu, '-').toLowerCase() || 'tema'}.dissonance-theme.json`
  a.click()
  window.setTimeout(() => URL.revokeObjectURL(url), 1000)
}

function errorText(t: (k: string) => string, e: unknown) {
  const code = e instanceof ThemeApiError ? e.code : 'unknown'
  if (code === 'too_many_themes') return t('themes.error.tooMany')
  if (code === 'invalid_theme') return t('themes.error.invalid')
  return t('themes.error.save')
}

function SelectedMark({ on }: { on: boolean }) {
  return (
    <span className={`flex size-4 shrink-0 items-center justify-center rounded-full ${on ? 'bg-brand text-white' : 'border-2 border-border'}`}>
      {on && <Check size={11} strokeWidth={3.5} />}
    </span>
  )
}

/** "Publish to the community": what others will see, said plainly before it goes out. */
function PublishDialog({ theme, onClose }: { theme: CustomTheme; onClose: () => void }) {
  const { t } = useTranslation()
  const { currentUser } = useAuth()
  const [name, setName] = useState(theme.name)
  const [description, setDescription] = useState(theme.description ?? '')
  const [busy, setBusy] = useState(false)

  async function publish() {
    setBusy(true)
    try {
      const saved = await themesApi.update(theme.id, { name: name.trim() || theme.name, description: description.trim() || null, published: true })
      useThemeStore.getState().putCustom(saved)
      toast.success(t('themes.published', { name: saved.name }))
      onClose()
    } catch (e) {
      toast.error(errorText(t, e))
    } finally {
      setBusy(false)
    }
  }

  return (
    <Dialog.Root open onOpenChange={(o) => !o && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[95] bg-black/70" />
        <Dialog.Content className="fixed left-1/2 top-1/2 z-[96] w-[min(28rem,calc(100vw-2rem))] -translate-x-1/2 -translate-y-1/2 rounded-2xl border border-border bg-bg-primary p-5 shadow-2xl">
          <Dialog.Title className="flex items-center gap-2 text-base font-extrabold text-text-primary">
            <Globe size={18} className="text-text-brand" />
            {t('themes.publishTitle')}
          </Dialog.Title>
          <Dialog.Description className="mt-1 text-xs leading-relaxed text-text-muted">
            {t('themes.publishHint', { name: currentUser?.displayName ?? '' })}
          </Dialog.Description>
          <ThemePreview colors={theme.colors} radius={theme.radius} className="mt-4 h-28" />
          <label className="mt-4 block">
            <span className="mb-1 block text-[11px] font-semibold text-text-secondary">{t('themes.editor.name')}</span>
            <input value={name} maxLength={40} onChange={(e) => setName(e.target.value)} className="w-full rounded-lg border border-line bg-bg-field px-3 py-2 text-sm text-text-primary outline-none focus:border-brand" />
          </label>
          <label className="mt-3 block">
            <span className="mb-1 block text-[11px] font-semibold text-text-secondary">{t('themes.editor.description')}</span>
            <textarea
              value={description}
              maxLength={200}
              rows={2}
              onChange={(e) => setDescription(e.target.value)}
              placeholder={t('themes.editor.descriptionPlaceholder')}
              className="w-full resize-none rounded-lg border border-line bg-bg-field px-3 py-2 text-xs text-text-primary outline-none focus:border-brand"
            />
          </label>
          <div className="mt-5 flex justify-end gap-2">
            <button type="button" onClick={onClose} className="h-9 rounded-lg px-3 text-xs font-semibold text-text-secondary hover:bg-bg-hover cursor-pointer">
              {t('common.cancel')}
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => void publish()}
              data-testid="theme-publish-confirm"
              className="h-9 rounded-lg bg-brand px-4 text-xs font-bold text-white hover:bg-brand-hover disabled:opacity-60 cursor-pointer"
            >
              {t('themes.publish')}
            </button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}

/** A custom theme's card: mine (edit, publish, export, delete) or one from the community I use. */
function CustomCard({ theme, onEdit }: { theme: CustomTheme; onEdit: (draft: ThemeDraft, id?: string | null) => void }) {
  const { t } = useTranslation()
  const current = useThemeStore((s) => s.theme)
  const selected = current === customKey(theme.id)
  const [publishing, setPublishing] = useState(false)
  const [confirmDelete, setConfirmDelete] = useState(false)

  async function unpublish() {
    try {
      useThemeStore.getState().putCustom(await themesApi.update(theme.id, { published: false }))
      toast.info(t('themes.unpublished', { name: theme.name }))
    } catch (e) {
      toast.error(errorText(t, e))
    }
  }

  async function remove() {
    try {
      if (theme.mine) await themesApi.remove(theme.id)
      useThemeStore.getState().removeCustom(theme.id)
    } catch (e) {
      toast.error(errorText(t, e))
    }
    setConfirmDelete(false)
  }

  return (
    <div className={`group relative rounded-xl border-2 bg-bg-column p-2.5 transition-colors ${selected ? 'border-brand' : 'border-line hover:border-border'}`} data-testid="custom-theme-card">
      <button type="button" onClick={() => useThemeStore.getState().setTheme(customKey(theme.id))} aria-pressed={selected} className="block w-full text-left cursor-pointer">
        <ThemePreview colors={theme.colors} radius={theme.radius} className="h-24" />
        <p className="mt-2.5 flex items-center gap-2 px-0.5 text-sm font-extrabold text-text-primary">
          <SelectedMark on={selected} />
          <span className="truncate">{theme.name}</span>
        </p>
        <p className="mt-1 flex items-center gap-1 px-0.5 text-[11px] text-text-muted">
          {theme.mine ? (
            theme.published ? (
              <>
                <Globe size={11} /> {t('themes.publishedUses', { count: theme.uses })}
              </>
            ) : (
              <>
                <Lock size={11} /> {t('themes.private')}
              </>
            )
          ) : (
            <>
              <Users size={11} /> <span className="truncate">{t('themes.by', { name: theme.author?.name ?? '' })}</span>
            </>
          )}
        </p>
      </button>

      <DropdownMenu.Root>
        <DropdownMenu.Trigger asChild>
          <button
            type="button"
            aria-label={t('themes.actions', { name: theme.name })}
            className="absolute right-4 top-4 flex size-7 items-center justify-center rounded-lg bg-black/45 text-white opacity-0 backdrop-blur-sm transition-opacity group-hover:opacity-100 focus-visible:opacity-100 data-[state=open]:opacity-100 cursor-pointer"
          >
            <MoreHorizontal size={16} />
          </button>
        </DropdownMenu.Trigger>
        <DropdownMenu.Portal>
          <DropdownMenu.Content align="end" className={CONTENT}>
            {theme.mine && (
              <DropdownMenu.Item className={ITEM} onSelect={() => onEdit(draftFromCustom(theme), theme.id)}>
                <Pencil size={15} className="text-text-muted" /> {t('themes.edit')}
              </DropdownMenu.Item>
            )}
            <DropdownMenu.Item className={ITEM} onSelect={() => onEdit(draftFromCustom(theme, t('themes.copyOf', { name: theme.name }).slice(0, 40)), null)}>
              <Copy size={15} className="text-text-muted" /> {t('themes.duplicate')}
            </DropdownMenu.Item>
            <DropdownMenu.Item className={ITEM} onSelect={() => download(theme)}>
              <Download size={15} className="text-text-muted" /> {t('themes.export')}
            </DropdownMenu.Item>
            {theme.mine &&
              (theme.published ? (
                <DropdownMenu.Item className={ITEM} onSelect={() => void unpublish()}>
                  <Lock size={15} className="text-text-muted" /> {t('themes.unpublish')}
                </DropdownMenu.Item>
              ) : (
                <DropdownMenu.Item className={ITEM} onSelect={() => setPublishing(true)} data-testid="theme-publish">
                  <Globe size={15} className="text-text-muted" /> {t('themes.publish')}
                </DropdownMenu.Item>
              ))}
            <DropdownMenu.Separator className="mx-1 my-1.5 h-px bg-line" />
            <DropdownMenu.Item className={DANGER} onSelect={() => setConfirmDelete(true)}>
              <Trash2 size={15} /> {t(theme.mine ? 'themes.delete' : 'themes.removeFromMine')}
            </DropdownMenu.Item>
          </DropdownMenu.Content>
        </DropdownMenu.Portal>
      </DropdownMenu.Root>

      {confirmDelete && (
        <div className="absolute inset-0 flex flex-col items-center justify-center gap-2 rounded-[10px] bg-bg-column/95 p-3 text-center">
          <p className="text-xs font-semibold text-text-primary">{t(theme.mine ? (theme.published ? 'themes.deletePublishedConfirm' : 'themes.deleteConfirm') : 'themes.removeConfirm')}</p>
          <div className="flex gap-2">
            <button type="button" onClick={() => setConfirmDelete(false)} className="h-8 rounded-lg px-3 text-xs font-semibold text-text-secondary hover:bg-bg-hover cursor-pointer">
              {t('common.back')}
            </button>
            <button type="button" onClick={() => void remove()} className="h-8 rounded-lg bg-danger px-3 text-xs font-bold text-white hover:bg-danger-hover cursor-pointer">
              {t(theme.mine ? 'themes.delete' : 'themes.removeFromMine')}
            </button>
          </div>
        </div>
      )}
      {publishing && <PublishDialog theme={theme} onClose={() => setPublishing(false)} />}
    </div>
  )
}

function BuiltinCard({ info, onCopy }: { info: ThemeInfo; onCopy: () => void }) {
  const { t } = useTranslation()
  const current = useThemeStore((s) => s.theme)
  const selected = current === info.id
  return (
    <div className={`group relative rounded-xl border-2 bg-bg-column p-2.5 transition-colors ${selected ? 'border-brand' : 'border-line hover:border-border'}`}>
      <button type="button" onClick={() => useThemeStore.getState().setTheme(info.id)} aria-pressed={selected} className="block w-full text-left cursor-pointer">
        <ThemePreview colors={info.colors} radius={info.radius} className="h-24" />
        <p className="mt-2.5 flex items-center gap-2 px-0.5 text-sm font-extrabold text-text-primary">
          <SelectedMark on={selected} />
          <span className="truncate">{t(`settings.appearance.themes.${info.id}`)}</span>
        </p>
      </button>
      <button
        type="button"
        onClick={onCopy}
        title={t('themes.customize')}
        aria-label={t('themes.customizeNamed', { name: t(`settings.appearance.themes.${info.id}`) })}
        className="absolute right-4 top-4 flex size-7 items-center justify-center rounded-lg bg-black/45 text-white opacity-0 backdrop-blur-sm transition-opacity group-hover:opacity-100 focus-visible:opacity-100 cursor-pointer"
      >
        <Pencil size={14} />
      </button>
    </div>
  )
}

/** Mine: the app's themes, my own and the community ones I use, a new one, import. */
/** A new theme, from the theme on screen: a custom one's copy, or the app theme's colors. */
function draftFromScreen(theme: string, custom: Record<string, CustomTheme>, name: string): ThemeDraft {
  const id = isCustomTheme(theme) ? customThemeId(theme) : null
  const from = id ? custom[id] : null
  const info = THEME_LIST.find((x) => x.id === theme)
  return from ? draftFromCustom(from, name) : info ? draftFromBuiltin(info, name) : draftFromSource('dark', randomSource(), name)
}

function MyThemes({ startEditor }: { startEditor: (draft: ThemeDraft, id?: string | null) => void }) {
  const { t } = useTranslation()
  const custom = useThemeStore((s) => s.customThemes)
  const theme = useThemeStore((s) => s.theme)
  const fileRef = useRef<HTMLInputElement>(null)
  const list = Object.values(custom).sort((a, b) => (b.updatedAt ?? '').localeCompare(a.updatedAt ?? ''))
  const mine = list.filter((x) => x.mine)
  const used = list.filter((x) => !x.mine)

  function create() {
    startEditor(draftFromScreen(theme, custom, t('themes.newName')), null)
  }

  async function importFile(file: File) {
    const body = fromFile(await file.text(), ALL_TOKENS)
    if (!body) {
      toast.error(t('themes.importFailed'))
      return
    }
    try {
      const saved = await themesApi.create(body)
      useThemeStore.getState().putCustom(saved)
      useThemeStore.getState().setTheme(customKey(saved.id))
      toast.success(t('themes.imported', { name: saved.name }))
    } catch (e) {
      toast.error(errorText(t, e))
    }
  }

  return (
    <>
      <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
        <p className={LABEL.replace('mb-3 ', '')}>{t('themes.yours')}</p>
        <div className="flex gap-2">
          <input
            ref={fileRef}
            type="file"
            accept="application/json,.json"
            className="hidden"
            onChange={(e) => {
              const f = e.target.files?.[0]
              if (f) void importFile(f)
              e.target.value = ''
            }}
          />
          <button type="button" onClick={() => fileRef.current?.click()} className="flex h-8 items-center gap-1.5 rounded-lg bg-bg-surface px-3 text-xs font-semibold text-text-primary hover:bg-bg-hover cursor-pointer">
            <Upload size={14} /> {t('themes.import')}
          </button>
        </div>
      </div>
      <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-4">
        <button
          type="button"
          onClick={create}
          data-testid="theme-create"
          className="flex min-h-[10.5rem] flex-col items-center justify-center gap-2 rounded-xl border-2 border-dashed border-border bg-bg-column/50 p-3 text-center text-text-secondary transition-colors hover:border-brand hover:text-text-primary cursor-pointer"
        >
          <span className="flex size-10 items-center justify-center rounded-xl bg-brand/15 text-text-brand">
            <Plus size={20} />
          </span>
          <span className="text-sm font-extrabold">{t('themes.create')}</span>
          <span className="text-[11px] text-text-muted">{t('themes.createHint')}</span>
        </button>
        {mine.map((x) => (
          <CustomCard key={x.id} theme={x} onEdit={startEditor} />
        ))}
      </div>

      {used.length > 0 && (
        <>
          <p className={`${LABEL} mt-6`}>{t('themes.fromCommunity')}</p>
          <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-4">
            {used.map((x) => (
              <CustomCard key={x.id} theme={x} onEdit={startEditor} />
            ))}
          </div>
        </>
      )}

      <p className={`${LABEL} mt-6`}>{t('themes.builtin')}</p>
      <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-5">
        {THEME_LIST.map((info) => (
          <BuiltinCard key={info.id} info={info} onCopy={() => startEditor(draftFromBuiltin(info, t('themes.myVersion', { name: t(`settings.appearance.themes.${info.id}`) }).slice(0, 40)), null)} />
        ))}
      </div>
    </>
  )
}

/**
 * "Share a theme of yours", over the gallery: publishing lives on my themes' cards, so it is
 * said (and offered) here too. Built-in themes are everyone's already; mine that are private
 * can go out from here, and with none, a new one starts.
 */
function ShareBanner({ startEditor }: { startEditor: (draft: ThemeDraft, id?: string | null) => void }) {
  const { t } = useTranslation()
  const custom = useThemeStore((s) => s.customThemes)
  const theme = useThemeStore((s) => s.theme)
  const [publishing, setPublishing] = useState<CustomTheme | null>(null)
  const mine = Object.values(custom).filter((x) => x.mine)
  const unpublished = mine.filter((x) => !x.published).sort((a, b) => (b.updatedAt ?? '').localeCompare(a.updatedAt ?? ''))
  const button = 'flex h-8 shrink-0 items-center gap-1.5 rounded-lg bg-brand px-3 text-xs font-bold text-white hover:bg-brand-hover cursor-pointer'

  return (
    <div className="mb-4 flex flex-wrap items-center gap-3 rounded-xl border border-line bg-bg-column p-3.5" data-testid="theme-share">
      <span className="flex size-9 shrink-0 items-center justify-center rounded-xl bg-brand/15 text-text-brand">
        <Globe size={18} />
      </span>
      <div className="min-w-[12rem] flex-1">
        <p className="text-sm font-extrabold text-text-primary">{t('themes.shareTitle')}</p>
        <p className="mt-0.5 text-xs leading-relaxed text-text-muted">
          {t(mine.length === 0 ? 'themes.shareHintEmpty' : unpublished.length === 0 ? 'themes.allPublished' : 'themes.shareHint')}
        </p>
      </div>
      {unpublished.length > 0 ? (
        <DropdownMenu.Root>
          <DropdownMenu.Trigger asChild>
            <button type="button" className={button} data-testid="theme-share-publish">
              <Globe size={14} /> {t('themes.publishOne')}
            </button>
          </DropdownMenu.Trigger>
          <DropdownMenu.Portal>
            <DropdownMenu.Content align="end" className={CONTENT}>
              {unpublished.map((x) => (
                <DropdownMenu.Item key={x.id} className={ITEM} onSelect={() => setPublishing(x)}>
                  <Lock size={15} className="text-text-muted" /> <span className="truncate">{x.name}</span>
                </DropdownMenu.Item>
              ))}
            </DropdownMenu.Content>
          </DropdownMenu.Portal>
        </DropdownMenu.Root>
      ) : (
        mine.length === 0 && (
          <button type="button" className={button} onClick={() => startEditor(draftFromScreen(theme, custom, t('themes.newName')), null)}>
            <Plus size={14} /> {t('themes.create')}
          </button>
        )
      )}
      {publishing && <PublishDialog theme={publishing} onClose={() => setPublishing(null)} />}
    </div>
  )
}

/**
 * The community gallery: search, dark/light, most used or newest; try or use. Trying one
 * closes Settings, so it shows on the whole app, with a bar to keep it or go back.
 */
function Gallery({ onCloseSettings, startEditor }: { onCloseSettings: () => void; startEditor: (draft: ThemeDraft, id?: string | null) => void }) {
  const { t } = useTranslation()
  const { currentUser } = useAuth()
  const current = useThemeStore((s) => s.theme)
  const trying = useThemeTryStore((s) => s.trying)
  const [sort, setSort] = useState<GallerySort>('popular')
  const [base, setBase] = useState<Base | null>(null)
  const [q, setQ] = useState('')
  const [query, setQuery] = useState('')
  const [page, setPage] = useState(1)
  const [items, setItems] = useState<CustomTheme[]>([])
  const [more, setMore] = useState(false)
  const [state, setState] = useState<'loading' | 'ready' | 'error'>('loading')
  const admin = isPlatformAdmin(currentUser?.role)

  // Typing settles before asking.
  useEffect(() => {
    const timer = window.setTimeout(() => setQuery(q), 300)
    return () => window.clearTimeout(timer)
  }, [q])

  useEffect(() => {
    setPage(1)
  }, [sort, base, query])

  useEffect(() => {
    let alive = true
    setState('loading')
    themesApi
      .gallery({ sort, base, q: query, page })
      .then((r) => {
        if (!alive) return
        setItems((prev) => (page === 1 ? r.themes : [...prev, ...r.themes]))
        setMore(r.more)
        setState('ready')
      })
      .catch(() => alive && setState('error'))
    return () => {
      alive = false
    }
  }, [sort, base, query, page])

  async function takeDown(theme: CustomTheme) {
    try {
      await themesApi.remove(theme.id)
      setItems((prev) => prev.filter((x) => x.id !== theme.id))
      toast.info(t('themes.takenDown', { name: theme.name }))
    } catch (e) {
      toast.error(errorText(t, e))
    }
  }

  const chip = (on: boolean) =>
    `h-8 rounded-full px-3 text-xs font-bold transition-colors cursor-pointer ${on ? 'bg-brand text-white' : 'bg-bg-surface text-text-secondary hover:text-text-primary'}`

  return (
    <div data-testid="theme-gallery">
      <ShareBanner startEditor={startEditor} />
      <div className="mb-4 flex flex-wrap items-center gap-2">
        <label className="relative min-w-[12rem] flex-1">
          <Search size={15} className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-text-muted" />
          <input
            value={q}
            onChange={(e) => setQ(e.target.value)}
            placeholder={t('themes.search')}
            aria-label={t('themes.search')}
            className="h-9 w-full rounded-lg border border-line bg-bg-field pl-9 pr-3 text-sm text-text-primary outline-none focus:border-brand"
          />
        </label>
        <div className="flex gap-1.5" role="group" aria-label={t('themes.sortLabel')}>
          <button type="button" onClick={() => setSort('popular')} aria-pressed={sort === 'popular'} className={chip(sort === 'popular')}>
            {t('themes.sort.popular')}
          </button>
          <button type="button" onClick={() => setSort('new')} aria-pressed={sort === 'new'} className={chip(sort === 'new')}>
            {t('themes.sort.new')}
          </button>
        </div>
        <div className="flex gap-1.5" role="group" aria-label={t('themes.editor.kind')}>
          {([null, 'dark', 'light'] as const).map((b) => (
            <button key={b ?? 'all'} type="button" onClick={() => setBase(b)} aria-pressed={base === b} className={chip(base === b)}>
              {t(b === null ? 'themes.all' : b === 'dark' ? 'themes.darks' : 'themes.lights')}
            </button>
          ))}
        </div>
      </div>

      {state === 'error' && <p className="rounded-xl border border-line p-6 text-center text-sm text-text-muted">{t('themes.galleryError')}</p>}
      {state !== 'error' && items.length === 0 && state === 'ready' && (
        <div className="rounded-xl border border-dashed border-line p-8 text-center">
          <Sparkles size={24} className="mx-auto mb-2 text-text-brand" />
          <p className="text-sm font-extrabold text-text-primary">{t(query ? 'themes.noResults' : 'themes.galleryEmpty')}</p>
          <p className="mt-1 text-xs text-text-muted">{t('themes.galleryEmptyHint')}</p>
        </div>
      )}

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
        {items.map((x, i) => {
          const inUse = current === customKey(x.id)
          return (
            <article key={x.id} className={`flex flex-col rounded-xl border-2 bg-bg-column p-2.5 ${trying?.id === x.id ? 'border-brand' : 'border-line'}`} data-testid="gallery-theme">
              <div className="relative">
                <ThemePreview colors={x.colors} radius={x.radius} className="h-32" />
                {sort === 'popular' && i < 3 && page === 1 && !query && !base && (
                  <span className="absolute left-2 top-2 rounded-full bg-black/55 px-2 py-0.5 text-[10px] font-black text-white backdrop-blur-sm">#{i + 1}</span>
                )}
              </div>
              <div className="mt-2.5 flex items-start gap-2 px-0.5">
                <div className="min-w-0 flex-1">
                  <h3 className="truncate text-sm font-extrabold text-text-primary">{x.name}</h3>
                  <p className="mt-0.5 flex items-center gap-1.5 text-[11px] text-text-muted">
                    <Avatar.Root className="flex size-4 shrink-0 items-center justify-center overflow-hidden rounded-full bg-brand">
                      <PersonImage src={x.author?.avatarUrl ?? undefined} alt="" className="size-full object-cover" />
                      <Avatar.Fallback className="text-[8px] font-bold text-white">{(x.author?.name ?? '?')[0]?.toUpperCase()}</Avatar.Fallback>
                    </Avatar.Root>
                    <span className="truncate">{x.mine ? t('themes.byYou') : (x.author?.name ?? '')}</span>
                  </p>
                </div>
                <span className="flex shrink-0 items-center gap-1 rounded-full bg-bg-surface px-2 py-0.5 text-[11px] font-bold text-text-secondary" title={t('themes.uses', { count: x.uses })}>
                  <Users size={11} /> {compact(x.uses)}
                </span>
              </div>
              {x.description && <p className="mt-1.5 line-clamp-2 px-0.5 text-[11px] leading-relaxed text-text-muted">{x.description}</p>}
              <div className="mt-auto flex flex-wrap gap-2 pt-3">
                {inUse ? (
                  <span className="flex h-8 flex-1 items-center justify-center gap-1.5 rounded-lg bg-success/15 text-xs font-bold text-text-success">
                    <Check size={14} /> {t('themes.inUse')}
                  </span>
                ) : (
                  <>
                    <button
                      type="button"
                      onClick={() => {
                        useThemeTryStore.getState().start(x)
                        onCloseSettings()
                      }}
                      className="h-8 flex-1 rounded-lg bg-bg-surface text-xs font-semibold text-text-primary hover:bg-bg-hover cursor-pointer"
                    >
                      {t('themes.try')}
                    </button>
                    <button type="button" onClick={() => adoptTheme(x)} data-testid="gallery-use" className="h-8 flex-1 rounded-lg bg-brand text-xs font-bold text-white hover:bg-brand-hover cursor-pointer">
                      {t('themes.use')}
                    </button>
                  </>
                )}
                {admin && !x.mine && (
                  <button type="button" onClick={() => void takeDown(x)} title={t('themes.takeDown')} aria-label={t('themes.takeDown')} className="flex size-8 items-center justify-center rounded-lg text-text-danger hover:bg-danger/10 cursor-pointer">
                    <Trash2 size={14} />
                  </button>
                )}
              </div>
            </article>
          )
        })}
      </div>
      {state === 'loading' && (
        <div className="mt-3 grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3" aria-busy>
          {[0, 1, 2].map((i) => (
            <div key={i} className="h-60 animate-pulse rounded-xl bg-bg-column" />
          ))}
        </div>
      )}
      {more && state === 'ready' && (
        <button type="button" onClick={() => setPage((p) => p + 1)} className="mx-auto mt-4 block h-9 rounded-lg bg-bg-surface px-4 text-xs font-bold text-text-primary hover:bg-bg-hover cursor-pointer">
          {t('themes.loadMore')}
        </button>
      )}
    </div>
  )
}

/**
 * Settings → Appearance: my themes (the app's, mine, the community ones I use; create, edit,
 * publish, import/export) and the community gallery, then the text size.
 */
export function AppearanceSettings({ onCloseSettings }: { onCloseSettings: () => void }) {
  const { t } = useTranslation()
  const { fontScale, setFontScale, loadMine } = useThemeStore()
  const [tab, setTab] = useState<'mine' | 'community'>('mine')

  useEffect(() => {
    void loadMine()
  }, [loadMine])

  // The editor shows the real app: Settings get out of the way while it is open.
  function startEditor(draft: ThemeDraft, id: string | null = null) {
    useThemeTryStore.getState().stop()
    useThemeEditorStore.getState().start(draft, id)
    onCloseSettings()
  }

  return (
    <>
      <div className="mb-5 flex gap-1 rounded-xl bg-bg-column p-1" role="tablist" aria-label={t('settings.tabs.appearance')}>
        {(
          [
            ['mine', Palette, 'themes.tabMine'],
            ['community', Users, 'themes.tabCommunity'],
          ] as const
        ).map(([id, Icon, key]) => (
          <button
            key={id}
            type="button"
            role="tab"
            aria-selected={tab === id}
            onClick={() => setTab(id)}
            data-testid={`theme-tab-${id}`}
            className={`flex h-9 flex-1 items-center justify-center gap-2 rounded-lg text-sm font-bold transition-colors cursor-pointer ${
              tab === id ? 'bg-bg-surface text-text-primary shadow-sm' : 'text-text-secondary hover:text-text-primary'
            }`}
          >
            <Icon size={15} /> {t(key)}
          </button>
        ))}
      </div>

      {tab === 'mine' ? <MyThemes startEditor={startEditor} /> : <Gallery onCloseSettings={onCloseSettings} startEditor={startEditor} />}

      <div className="mt-6 border-t border-line pt-6">
        <div className="mb-3 flex items-center justify-between">
          <p className="text-xs font-extrabold uppercase tracking-wider text-text-muted">{t('settings.appearance.textSize')}</p>
          <span className="text-xs font-extrabold text-text-muted">{Math.round(fontScale * 100)}%</span>
        </div>
        <input
          type="range"
          min="80"
          max="140"
          step="5"
          value={Math.round(fontScale * 100)}
          onChange={(e) => setFontScale(Number(e.target.value) / 100)}
          className="w-full cursor-pointer accent-brand"
          aria-label={t('settings.appearance.textSize')}
        />
        <div className="mt-1 flex justify-between text-[11px] font-semibold text-text-muted">
          <span>80%</span>
          <span>100%</span>
          <span>140%</span>
        </div>
      </div>
    </>
  )
}
