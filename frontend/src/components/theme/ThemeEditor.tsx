import { useId, useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { AlertTriangle, Check, ChevronDown, Dices, Moon, Palette, RotateCcw, Sun, Wand2, X } from 'lucide-react'
import { useThemeEditorStore } from '@/stores/themeEditorStore'
import { customKey, useThemeStore } from '@/stores/themeStore'
import { styleOf, themesApi, ThemeApiError, THEME_STYLES } from '@/lib/themesApi'
import { color, contrastChecks, fixAll, fixContrast, harmonies, hexToOklch, isHex } from '@/theme/colorMath'
import { ELEMENT_TOKENS, TOKEN_GROUPS, MAX_RADIUS } from '@/theme/tokens'
import { DEFAULT_FONT, FONTS } from '@/theme/fonts'
import { randomSource } from '@/theme/drafts'
import { toast } from '@/stores/toastStore'

const HUES = Array.from({ length: 13 }, (_, i) => i * 30)

/** A hue slider whose track shows the hues at that chroma (what you get is what you see). */
function HueSlider({ label, value, chroma, lightness, onChange }: { label: string; value: number; chroma: number; lightness: number; onChange: (v: number) => void }) {
  const track = `linear-gradient(to right, ${HUES.map((h) => color(lightness, Math.max(chroma, 0.08), h)).join(', ')})`
  return (
    <label className="block">
      <span className="mb-1 flex items-center justify-between text-[11px] font-semibold text-text-secondary">
        {label}
        <span className="tabular-nums text-text-muted">{Math.round(value)}°</span>
      </span>
      <input
        type="range"
        min={0}
        max={360}
        value={value}
        onChange={(e) => onChange(Number(e.target.value))}
        className="theme-slider w-full cursor-pointer"
        style={{ background: track }}
        aria-label={label}
      />
    </label>
  )
}

function AmountSlider({ label, value, min, max, step, onChange, display }: { label: string; value: number; min: number; max: number; step: number; onChange: (v: number) => void; display: string }) {
  return (
    <label className="block">
      <span className="mb-1 flex items-center justify-between text-[11px] font-semibold text-text-secondary">
        {label}
        <span className="tabular-nums text-text-muted">{display}</span>
      </span>
      <input type="range" min={min} max={max} step={step} value={value} onChange={(e) => onChange(Number(e.target.value))} className="w-full cursor-pointer accent-brand" aria-label={label} />
    </label>
  )
}

/** A swatch that opens the system's color picker. */
function Swatch({ value, onChange, label, size = 'size-8' }: { value: string; onChange: (v: string) => void; label: string; size?: string }) {
  return (
    <label className={`relative ${size} shrink-0 cursor-pointer rounded-lg border border-border shadow-inner`} style={{ background: value }} title={label}>
      <input type="color" value={isHex(value) ? value : '#000000'} onChange={(e) => onChange(e.target.value.toUpperCase())} className="absolute inset-0 size-full cursor-pointer opacity-0" aria-label={label} />
    </label>
  )
}

function Section({ title, icon, children, defaultOpen = true }: { title: string; icon?: ReactNode; children: ReactNode; defaultOpen?: boolean }) {
  const [open, setOpen] = useState(defaultOpen)
  const id = useId()
  return (
    <section className="border-b border-line">
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        aria-controls={id}
        className="flex w-full items-center gap-2 px-4 py-3 text-left text-xs font-extrabold uppercase tracking-wider text-text-muted hover:text-text-primary cursor-pointer"
      >
        {icon}
        <span className="flex-1">{title}</span>
        <ChevronDown size={14} className={`transition-transform ${open ? '' : '-rotate-90'}`} />
      </button>
      {open && (
        <div id={id} className="space-y-3 px-4 pb-4">
          {children}
        </div>
      )}
    </section>
  )
}

/** One token: its swatch, its name, its hex, and a reset when it was changed by hand. */
function TokenRow({ token }: { token: string }) {
  const { t } = useTranslation()
  const value = useThemeEditorStore((s) => s.draft?.colors[token] ?? '#000000')
  const edited = useThemeEditorStore((s) => s.draft?.overrides.includes(token) ?? false)
  const setColor = useThemeEditorStore((s) => s.setColor)
  const resetColor = useThemeEditorStore((s) => s.resetColor)
  const [text, setText] = useState<string | null>(null)
  const name = t(`themes.token.${token}`)
  return (
    <div className="flex items-center gap-2.5" data-testid={`token-${token}`}>
      <Swatch value={value} onChange={(v) => setColor(token, v)} label={name} />
      <div className="min-w-0 flex-1">
        <p className="truncate text-xs font-semibold text-text-primary">{name}</p>
        <p className="truncate font-mono text-[10px] text-text-muted">{token}</p>
      </div>
      <input
        value={text ?? value}
        onChange={(e) => {
          const v = e.target.value.trim()
          setText(v)
          const hex = v.startsWith('#') ? v : `#${v}`
          if (isHex(hex)) setColor(token, hex)
        }}
        onBlur={() => setText(null)}
        spellCheck={false}
        aria-label={`${name} (hex)`}
        className={`w-[5.5rem] rounded-md border bg-bg-field px-2 py-1 font-mono text-[11px] uppercase text-text-primary outline-none focus:border-brand ${
          text !== null && !isHex(text.startsWith('#') ? text : `#${text}`) ? 'border-danger' : 'border-line'
        }`}
      />
      <button
        type="button"
        onClick={() => resetColor(token)}
        disabled={!edited}
        title={t('themes.editor.reset')}
        aria-label={t('themes.editor.resetToken', { name })}
        className="flex size-7 items-center justify-center rounded-md text-text-muted hover:bg-bg-hover hover:text-text-primary disabled:invisible cursor-pointer"
      >
        <RotateCcw size={13} />
      </button>
    </div>
  )
}

/**
 * An element's own color: while it has none it shows what it follows ("Segue Destaque"),
 * or that it has none (my messages); a reset takes it back to that.
 */
function ElementRow({ token, inherits, fallback }: { token: string; inherits: string | null; fallback: string | null }) {
  const { t } = useTranslation()
  const own = useThemeEditorStore((s) => s.draft?.colors[token])
  const inherited = useThemeEditorStore((s) => (inherits ? s.draft?.colors[inherits] : null))
  const setColor = useThemeEditorStore((s) => s.setColor)
  const resetColor = useThemeEditorStore((s) => s.resetColor)
  const name = t(`themes.token.${token}`)
  const shown = own ?? inherited ?? fallback
  const state = own
    ? own
    : inherits
      ? t('themes.editor.inherits', { name: t(`themes.token.${inherits}`) })
      : fallback
        ? t('themes.editor.appDefault')
        : t('themes.editor.noColor')
  return (
    <div className="flex items-center gap-2.5" data-testid={`token-${token}`}>
      {shown ? (
        <Swatch value={shown} onChange={(v) => setColor(token, v)} label={name} />
      ) : (
        <label className="relative flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-lg border border-dashed border-border text-text-muted" title={t('themes.editor.setColor')}>
          <span aria-hidden className="text-base leading-none">+</span>
          <input type="color" value="#2B2D33" onChange={(e) => setColor(token, e.target.value.toUpperCase())} className="absolute inset-0 size-full cursor-pointer opacity-0" aria-label={t('themes.editor.setColorFor', { name })} />
        </label>
      )}
      <div className="min-w-0 flex-1">
        <p className="truncate text-xs font-semibold text-text-primary">{name}</p>
        <p className={`truncate text-[10px] ${own ? 'font-mono uppercase text-text-muted' : 'text-text-muted'}`}>{state}</p>
      </div>
      <button
        type="button"
        onClick={() => resetColor(token)}
        disabled={!own}
        title={t('themes.editor.reset')}
        aria-label={t('themes.editor.resetToken', { name })}
        className="flex size-7 items-center justify-center rounded-md text-text-muted hover:bg-bg-hover hover:text-text-primary disabled:invisible cursor-pointer"
      >
        <RotateCcw size={13} />
      </button>
    </div>
  )
}

/** The typefaces, each written in itself. */
function FontPicker() {
  const { t } = useTranslation()
  const font = useThemeEditorStore((s) => s.draft?.font ?? DEFAULT_FONT)
  const patch = useThemeEditorStore((s) => s.patch)
  return (
    <div className="grid grid-cols-1 gap-1.5" role="radiogroup" aria-label={t('themes.editor.font')}>
      {FONTS.map((f) => (
        <button
          key={f.id}
          type="button"
          role="radio"
          aria-checked={font === f.id}
          onClick={() => patch({ font: f.id })}
          className={`flex items-center gap-3 rounded-lg border px-3 py-2 text-left transition-colors cursor-pointer ${
            font === f.id ? 'border-brand bg-brand/10' : 'border-line hover:border-border'
          }`}
        >
          <span className="w-12 shrink-0 text-xl font-semibold text-text-primary" style={{ fontFamily: f.family ?? undefined }}>
            Aa
          </span>
          <span className="min-w-0 flex-1">
            <span className="block truncate text-sm font-semibold text-text-primary" style={{ fontFamily: f.family ?? undefined }}>
              {t(`themes.font.${f.id}`)}
            </span>
            <span className="block truncate text-[11px] text-text-muted">{t(`themes.fontNote.${f.id}`)}</span>
          </span>
          {font === f.id && <Check size={15} className="shrink-0 text-text-brand" />}
        </button>
      ))}
    </div>
  )
}

/**
 * The theme editor, docked on the right over the app: everything changes live, everywhere,
 * while editing. From the top: name and kind (dark/light), the generator (a background and an
 * accent, with the wheel's harmonies, or a surprise), the corners, every color one by one,
 * and the reading checks with their fixes.
 */
export function ThemeEditor() {
  const { t } = useTranslation()
  const { open, draft, dirty, editingId, patch, generate, setColors, close } = useThemeEditorStore()
  const [confirmDiscard, setConfirmDiscard] = useState(false)
  const [saving, setSaving] = useState(false)
  if (!open || !draft) return null

  const src = draft.source
  const checks = contrastChecks(draft.colors)
  const failing = checks.filter((c) => !c.ok)
  const dark = draft.base === 'dark'
  const bgSample = color(dark ? 0.3 : 0.92, Math.max(src.chroma, 0.03), src.hue)
  const accentSample = color(0.6, src.accentChroma, src.accentHue)

  async function save() {
    if (!draft || saving) return
    if (!draft.name.trim()) {
      toast.error(t('themes.editor.needName'))
      return
    }
    setSaving(true)
    const body = {
      name: draft.name.trim(),
      description: draft.description.trim() || null,
      base: draft.base,
      colors: draft.colors,
      radius: draft.radius,
      font: draft.font,
      style: draft.style,
      source: draft.source,
      overrides: draft.overrides,
    }
    try {
      const saved = editingId ? await themesApi.update(editingId, body) : await themesApi.create(body)
      const store = useThemeStore.getState()
      store.putCustom(saved)
      close()
      store.setTheme(customKey(saved.id))
      toast.success(t('themes.editor.saved', { name: saved.name }))
    } catch (e) {
      const code = e instanceof ThemeApiError ? e.code : 'unknown'
      toast.error(t(code === 'too_many_themes' ? 'themes.error.tooMany' : code === 'invalid_theme' ? 'themes.error.invalid' : 'themes.error.save'))
    } finally {
      setSaving(false)
    }
  }

  function tryClose() {
    if (dirty) setConfirmDiscard(true)
    else close()
  }

  return (
    <aside
      aria-label={t('themes.editor.title')}
      data-testid="theme-editor"
      className="fixed inset-y-0 right-0 z-[60] flex w-full flex-col border-l border-line bg-bg-column shadow-2xl sm:w-[400px]"
      style={{ paddingTop: 'env(safe-area-inset-top)', paddingBottom: 'env(safe-area-inset-bottom)' }}
    >
      <header className="flex items-center gap-2.5 border-b border-line px-4 py-3">
        <span className="flex size-8 items-center justify-center rounded-lg bg-brand/15 text-text-brand">
          <Palette size={17} />
        </span>
        <div className="min-w-0 flex-1">
          <h2 className="text-sm font-extrabold text-text-primary">{t(editingId ? 'themes.editor.editTitle' : 'themes.editor.title')}</h2>
          <p className="text-[11px] text-text-muted">{t('themes.editor.live')}</p>
        </div>
        <button type="button" onClick={tryClose} aria-label={t('common.close')} className="flex size-8 items-center justify-center rounded-lg text-text-muted hover:bg-bg-hover hover:text-text-primary cursor-pointer">
          <X size={18} />
        </button>
      </header>

      <div className="flex-1 overflow-y-auto">
        {/* Name, description, kind. */}
        <div className="space-y-3 border-b border-line p-4">
          <label className="block">
            <span className="mb-1 block text-[11px] font-semibold text-text-secondary">{t('themes.editor.name')}</span>
            <input
              value={draft.name}
              maxLength={40}
              onChange={(e) => patch({ name: e.target.value })}
              placeholder={t('themes.editor.namePlaceholder')}
              className="w-full rounded-lg border border-line bg-bg-field px-3 py-2 text-sm text-text-primary outline-none focus:border-brand"
              data-testid="theme-name"
            />
          </label>
          <label className="block">
            <span className="mb-1 block text-[11px] font-semibold text-text-secondary">{t('themes.editor.description')}</span>
            <textarea
              value={draft.description}
              maxLength={200}
              rows={2}
              onChange={(e) => patch({ description: e.target.value })}
              placeholder={t('themes.editor.descriptionPlaceholder')}
              className="w-full resize-none rounded-lg border border-line bg-bg-field px-3 py-2 text-xs text-text-primary outline-none focus:border-brand"
            />
          </label>
          <div className="grid grid-cols-2 gap-1 rounded-lg bg-bg-field p-1" role="radiogroup" aria-label={t('themes.editor.kind')}>
            {(['dark', 'light'] as const).map((b) => (
              <button
                key={b}
                type="button"
                role="radio"
                aria-checked={draft.base === b}
                onClick={() => draft.base !== b && generate({}, b)}
                className={`flex items-center justify-center gap-1.5 rounded-md py-1.5 text-xs font-bold transition-colors cursor-pointer ${
                  draft.base === b ? 'bg-brand text-white' : 'text-text-secondary hover:text-text-primary'
                }`}
              >
                {b === 'dark' ? <Moon size={13} /> : <Sun size={13} />}
                {t(b === 'dark' ? 'themes.dark' : 'themes.light')}
              </button>
            ))}
          </div>
        </div>

        {/* The generator. */}
        <Section title={t('themes.editor.generator')} icon={<Wand2 size={13} />}>
          <p className="text-[11px] leading-relaxed text-text-muted">{t('themes.editor.generatorHint')}</p>
          <div className="space-y-3 rounded-xl border border-line bg-bg-primary/40 p-3">
            <div className="flex items-center gap-2.5">
              <Swatch
                value={bgSample}
                label={t('themes.editor.background')}
                onChange={(v) => {
                  const o = hexToOklch(v)
                  generate({ hue: Math.round(o.h), chroma: Math.round(Math.min(o.C, 0.06) * 1000) / 1000 })
                }}
              />
              <span className="text-xs font-bold text-text-primary">{t('themes.editor.background')}</span>
            </div>
            <HueSlider label={t('themes.editor.hue')} value={src.hue} chroma={src.chroma} lightness={dark ? 0.35 : 0.85} onChange={(hue) => generate({ hue })} />
            <AmountSlider
              label={t('themes.editor.tint')}
              value={src.chroma}
              min={0}
              max={0.06}
              step={0.002}
              display={`${Math.round((src.chroma / 0.06) * 100)}%`}
              onChange={(chroma) => generate({ chroma })}
            />
          </div>
          <div className="space-y-3 rounded-xl border border-line bg-bg-primary/40 p-3">
            <div className="flex items-center gap-2.5">
              <Swatch
                value={accentSample}
                label={t('themes.editor.accent')}
                onChange={(v) => {
                  const o = hexToOklch(v)
                  generate({ accentHue: Math.round(o.h), accentChroma: Math.round(Math.min(Math.max(o.C, 0.04), 0.3) * 1000) / 1000 })
                }}
              />
              <span className="text-xs font-bold text-text-primary">{t('themes.editor.accent')}</span>
            </div>
            <HueSlider label={t('themes.editor.hue')} value={src.accentHue} chroma={src.accentChroma} lightness={0.6} onChange={(accentHue) => generate({ accentHue })} />
            <AmountSlider
              label={t('themes.editor.vividness')}
              value={src.accentChroma}
              min={0.04}
              max={0.3}
              step={0.005}
              display={`${Math.round(((src.accentChroma - 0.04) / 0.26) * 100)}%`}
              onChange={(accentChroma) => generate({ accentChroma })}
            />
            <div>
              <p className="mb-1.5 text-[11px] font-semibold text-text-secondary">{t('themes.editor.harmony')}</p>
              <div className="flex flex-wrap gap-1.5">
                {harmonies(src.hue).map((h) => (
                  <button
                    key={h.id}
                    type="button"
                    onClick={() => generate({ accentHue: h.hue })}
                    className="flex items-center gap-1.5 rounded-full border border-line bg-bg-field px-2.5 py-1 text-[11px] font-semibold text-text-secondary hover:border-border hover:text-text-primary cursor-pointer"
                  >
                    <span className="size-2.5 rounded-full" style={{ background: color(0.6, Math.max(src.accentChroma, 0.1), h.hue) }} />
                    {t(`themes.harmony.${h.id}`)}
                  </button>
                ))}
              </div>
            </div>
          </div>
          <button
            type="button"
            onClick={() => generate(randomSource())}
            className="flex w-full items-center justify-center gap-2 rounded-lg border border-dashed border-border py-2 text-xs font-bold text-text-secondary hover:border-brand hover:text-text-primary cursor-pointer"
          >
            <Dices size={14} />
            {t('themes.editor.surprise')}
          </button>
        </Section>

        {/* Corners. */}
        <Section title={t('themes.editor.shape')}>
          <AmountSlider
            label={t('themes.editor.radius')}
            value={draft.radius}
            min={0}
            max={MAX_RADIUS}
            step={1}
            display={`${draft.radius}px`}
            onChange={(radius) => patch({ radius })}
          />
          <div className="flex items-center gap-2" aria-hidden>
            <span className="h-7 flex-1 bg-brand" style={{ borderRadius: `${draft.radius * 0.75}px` }} />
            <span className="h-7 flex-1 border border-border bg-bg-surface" style={{ borderRadius: `${draft.radius}px` }} />
            <span className="size-7 bg-bg-elevated" style={{ borderRadius: `${draft.radius * 1.5}px` }} />
          </div>
        </Section>

        {/* How it is drawn: as usual, or pixel art. */}
        <Section title={t('themes.editor.style')}>
          <div className="grid grid-cols-3 gap-1 rounded-lg bg-bg-field p-1" role="radiogroup" aria-label={t('themes.editor.style')}>
            {THEME_STYLES.map((st) => (
              <button
                key={st}
                type="button"
                role="radio"
                aria-checked={draft.style === st}
                onClick={() => patch({ style: st })}
                className={`rounded-md py-1.5 text-xs font-bold transition-colors cursor-pointer ${
                  draft.style === st ? 'bg-brand text-white' : 'text-text-secondary hover:text-text-primary'
                }`}
              >
                {t(`themes.style.${st}`)}
              </button>
            ))}
          </div>
          <p className="text-[11px] leading-relaxed text-text-muted">{t(`themes.style.${styleOf(draft.style)}Hint`)}</p>
        </Section>

        {/* Typeface. */}
        <Section title={t('themes.editor.font')}>
          <FontPicker />
        </Section>

        {/* Single elements, each following its role until changed. */}
        <Section title={t('themes.group.elements')}>
          <p className="text-[11px] leading-relaxed text-text-muted">{t('themes.editor.elementsHint')}</p>
          {ELEMENT_TOKENS.map((e) => (
            <ElementRow key={e.token} {...e} />
          ))}
        </Section>

        {/* Every color. */}
        {TOKEN_GROUPS.map((g) => (
          <Section key={g.id} title={t(`themes.group.${g.id}`)} defaultOpen={false}>
            {g.tokens.map((token) => (
              <TokenRow key={token} token={token} />
            ))}
          </Section>
        ))}

        {/* Reading. */}
        <Section title={t('themes.editor.readability')} icon={failing.length ? <AlertTriangle size={13} className="text-text-warning" /> : <Check size={13} className="text-text-success" />}>
          {failing.length === 0 ? (
            <p className="text-xs text-text-success" data-testid="theme-readable">{t('themes.editor.allReadable')}</p>
          ) : (
            <>
              <p className="text-[11px] leading-relaxed text-text-muted">{t('themes.editor.readabilityHint')}</p>
              <ul className="space-y-1.5">
                {failing.map((c) => (
                  <li key={`${c.fg}-${c.bg}`} className="flex items-center gap-2 rounded-lg bg-bg-primary/50 px-2.5 py-1.5">
                    <span className="flex size-6 items-center justify-center rounded text-[11px] font-black" style={{ background: draft.colors[c.bg], color: draft.colors[c.fg] }}>
                      Aa
                    </span>
                    <span className="min-w-0 flex-1 text-[11px] text-text-secondary">
                      {t(`themes.check.${c.what}`)}
                      <span className="ml-1 tabular-nums text-text-danger">
                        {c.ratio.toFixed(1)}:1 / {c.min}:1
                      </span>
                    </span>
                    <button
                      type="button"
                      onClick={() => setColors({ [c.fg]: fixContrast(draft.colors[c.fg], draft.colors[c.bg], c.min) })}
                      className="rounded-md px-2 py-1 text-[11px] font-bold text-text-brand hover:bg-brand/10 cursor-pointer"
                    >
                      {t('themes.editor.fix')}
                    </button>
                  </li>
                ))}
              </ul>
              <button type="button" onClick={() => setColors(fixAll(draft.colors))} className="w-full rounded-lg bg-bg-surface py-2 text-xs font-bold text-text-primary hover:bg-bg-hover cursor-pointer">
                {t('themes.editor.fixAll')}
              </button>
            </>
          )}
        </Section>
      </div>

      <footer className="border-t border-line p-3">
        {confirmDiscard ? (
          <div className="flex items-center gap-2">
            <span className="flex-1 text-xs text-text-secondary">{t('themes.editor.discardConfirm')}</span>
            <button type="button" onClick={() => setConfirmDiscard(false)} className="h-9 rounded-lg px-3 text-xs font-semibold text-text-secondary hover:bg-bg-hover cursor-pointer">
              {t('common.back')}
            </button>
            <button type="button" onClick={close} className="h-9 rounded-lg bg-danger px-3 text-xs font-bold text-white hover:bg-danger-hover cursor-pointer">
              {t('themes.editor.discard')}
            </button>
          </div>
        ) : (
          <div className="flex items-center gap-2">
            <button type="button" onClick={tryClose} className="h-9 flex-1 rounded-lg text-xs font-semibold text-text-secondary hover:bg-bg-hover cursor-pointer">
              {t('common.cancel')}
            </button>
            <button
              type="button"
              onClick={() => void save()}
              disabled={saving}
              data-testid="theme-save"
              className="h-9 flex-[2] rounded-lg bg-brand text-xs font-bold text-white hover:bg-brand-hover disabled:opacity-60 cursor-pointer"
            >
              {t(saving ? 'themes.editor.saving' : 'themes.editor.save')}
            </button>
          </div>
        )}
      </footer>
    </aside>
  )
}
