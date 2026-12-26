/**
 * EmojiPicker — Discord-style emoji picker: search (name in Portuguese or
 * English, :shortcode:, keyword), a rail of categories with the recently
 * used first, skin tone, and the hovered emoji's name and :shortcode: at the
 * bottom. Twemoji images, the same data and look as the native app.
 * Shift+click picks several without closing.
 */

import i18n from '@/i18n'
import { useTranslation } from 'react-i18next'
import { useEffect, useMemo, useRef, useState } from 'react'
import * as Popover from '@radix-ui/react-popover'
import { Clock, Search, Smile, SmilePlus } from 'lucide-react'

import { Emoji } from '@/components/ui/Emoji'
import {
  emojiSkin,
  findEmoji,
  loadEmojiData,
  recentEmoji,
  rememberEmoji,
  searchEmoji,
  setEmojiSkin,
  shortcode,
  withSkin,
  type CustomEmoji,
  type EmojiData,
  type EmojiEntry,
} from '@/lib/emoji'
import { useUsableEmojis } from '@/hooks/useEmojis'
import { COMPOSER_KEY } from './composerKey'

/** A category's name in the UI's language (the data's own name otherwise). */
const categoryLabel = (id: string, fallback = '') => i18n.t(`emoji.cat.${id}`, { defaultValue: fallback })
/** Each category's rail icon: one of its emoji. */
const CATEGORY_ICON: Record<string, string> = {
  people: '😀',
  nature: '🐶',
  food: '🍔',
  activities: '⚽',
  travel: '🚗',
  objects: '💡',
  symbols: '❤️',
  flags: '🏁',
}
const HANDS = ['✋', '✋🏻', '✋🏼', '✋🏽', '✋🏾', '✋🏿']

const capitalize = (s: string) => s.charAt(0).toUpperCase() + s.slice(1)

const SECTION_TITLE = 'px-1 pb-1.5 pt-2 text-[11px] font-extrabold uppercase tracking-wider text-text-muted'

/** A grid cell: what it inserts and what the footer says about it. */
interface CellData {
  text: string
  title: string
  sub: string
}

const stdCellData = (e: EmojiEntry, text: string): CellData => ({ text, title: capitalize(e.p ?? e.n), sub: shortcode(e) })

const customCellData = (e: CustomEmoji): CellData => ({
  text: e.token,
  title: `:${e.name}:`,
  sub: e.serverName ? i18n.t('emoji.fromServer', { server: e.serverName }) : i18n.t('emoji.serverEmoji'),
})

/** The picker panel. `onPick` gets the emoji (skin tone applied); `shift`
 * says the user wants to keep picking. */
export function EmojiPickerPanel({ onPick }: { onPick: (emoji: string, shift: boolean) => void }) {
  const { t } = useTranslation()
  const [data, setData] = useState<EmojiData | null>(null)
  const [search, setSearch] = useState('')
  const [skin, setSkin] = useState(emojiSkin)
  const [skinsOpen, setSkinsOpen] = useState(false)
  const [recent, setRecent] = useState(recentEmoji)
  const [hovered, setHovered] = useState<{ text: string; title: string; sub: string } | null>(null)
  const sections = useRef<Record<string, HTMLDivElement | null>>({})
  // The custom emoji of every server I'm in, grouped by server.
  const { data: custom = [] } = useUsableEmojis()
  const customByServer = useMemo(() => {
    const groups: { serverId: string; serverName: string; emojis: CustomEmoji[] }[] = []
    for (const e of custom) {
      let g = groups.find((x) => x.serverId === e.serverId)
      if (!g) groups.push((g = { serverId: e.serverId, serverName: e.serverName ?? i18n.t('settings.about.server'), emojis: [] }))
      g.emojis.push(e)
    }
    return groups
  }, [custom])

  useEffect(() => {
    let alive = true
    loadEmojiData().then((d) => alive && setData(d))
    return () => {
      alive = false
    }
  }, [])

  const found = useMemo(() => (data && search.trim() ? searchEmoji(data, search) : null), [data, search])
  const foundCustom = useMemo(() => {
    const needle = search.trim().replace(/^:|:$/g, '').toLowerCase()
    return needle ? custom.filter((e) => e.name.toLowerCase().includes(needle)) : []
  }, [custom, search])
  // Recents: standard emoji, and custom ones still usable.
  const recentCells = useMemo(
    () =>
      recent.flatMap((t) => {
        const own = custom.find((e) => e.token === t)
        if (own) return [customCellData(own)]
        const entry = data ? findEmoji(data, t) : undefined
        return entry ? [stdCellData(entry, t)] : []
      }),
    [data, custom, recent]
  )

  function pick(text: string, shift: boolean) {
    setRecent(rememberEmoji(text))
    onPick(text, shift)
  }

  function jump(id: string) {
    setSearch('')
    requestAnimationFrame(() => sections.current[id]?.scrollIntoView({ block: 'start' }))
  }

  const cell = (c: CellData) => (
    <button
      key={c.text}
      type="button"
      onClick={(e) => pick(c.text, e.shiftKey)}
      onMouseEnter={() => setHovered(c)}
      className="flex size-[38px] items-center justify-center rounded-md hover:bg-bg-surface cursor-pointer"
      aria-label={c.title}
    >
      <Emoji emoji={c.text} size="28px" />
    </button>
  )
  const std = (e: EmojiEntry) => cell(stdCellData(e, withSkin(e, skin)))

  return (
    <div className="flex w-[420px] max-w-[calc(100vw-1rem)] flex-col gap-2">
      {/* Search + skin tone */}
      <div className="flex items-center gap-2">
        <label className="flex h-9 flex-1 items-center gap-2 rounded-lg border border-line bg-bg-rail px-2.5 focus-within:border-brand">
          <Search size={14} className="text-text-muted shrink-0" />
          <input
            autoFocus
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder={t('emoji.search')}
            className="min-w-0 flex-1 bg-transparent text-[13px] text-text-primary placeholder-text-muted outline-none"
          />
        </label>
        <button
          type="button"
          onClick={() => setSkinsOpen((o) => !o)}
          title={t('emoji.skinTone')}
          aria-label={t('emoji.skinTone')}
          className={`flex size-9 items-center justify-center rounded-lg cursor-pointer ${skinsOpen ? 'bg-bg-surface' : 'hover:bg-bg-surface'}`}
        >
          <Emoji emoji={HANDS[skin]} size="22px" />
        </button>
      </div>
      {skinsOpen && (
        <div className="flex gap-1">
          {HANDS.map((hand, i) => (
            <button
              key={hand}
              type="button"
              onClick={() => {
                setSkin(i)
                setEmojiSkin(i)
                setSkinsOpen(false)
              }}
              aria-label={t('emoji.skinToneN', { n: i })}
              className={`flex size-8 items-center justify-center rounded-lg cursor-pointer ${i === skin ? 'ring-2 ring-brand' : 'hover:bg-bg-surface'}`}
            >
              <Emoji emoji={hand} size="22px" />
            </button>
          ))}
        </div>
      )}

      {/* Rail + grid */}
      <div className="flex h-[300px] gap-1.5">
        <div className="flex w-11 shrink-0 flex-col items-center gap-px rounded-lg bg-bg-column py-1.5">
          <button
            type="button"
            onClick={() => jump('recent')}
            title={t('emoji.recent')}
            className="flex size-8 items-center justify-center rounded-lg text-text-muted hover:bg-bg-surface hover:text-text-primary cursor-pointer"
          >
            <Clock size={18} />
          </button>
          {customByServer.map((g) => (
            <button
              key={g.serverId}
              type="button"
              onClick={() => jump(`server:${g.serverId}`)}
              title={g.serverName}
              className="group flex size-8 items-center justify-center rounded-lg hover:bg-bg-surface cursor-pointer"
            >
              <Emoji emoji={g.emojis[0].token} size="20px" className="opacity-55 group-hover:opacity-100" />
            </button>
          ))}
          {customByServer.length > 0 && <span className="my-1 h-px w-6 bg-bg-surface" />}
          {Object.entries(CATEGORY_ICON).map(([id, icon]) => (
            <button
              key={id}
              type="button"
              onClick={() => jump(id)}
              title={categoryLabel(id)}
              className="group flex size-8 items-center justify-center rounded-lg hover:bg-bg-surface cursor-pointer"
            >
              <Emoji emoji={icon} size="20px" className="opacity-55 group-hover:opacity-100" />
            </button>
          ))}
        </div>
        <div className="min-w-0 flex-1 overflow-y-auto pr-1" onMouseLeave={() => setHovered(null)}>
          {!data && <p className="py-10 text-center text-xs text-text-muted">{t('emoji.loading')}</p>}
          {found && (
            <>
              {found.length + foundCustom.length === 0 && <p className="py-10 text-center text-xs text-text-muted">{t('emoji.none')}</p>}
              <div className="grid grid-cols-9">
                {foundCustom.map((e) => cell(customCellData(e)))}
                {found.map(std)}
              </div>
            </>
          )}
          {data && !found && (
            <>
              {recentCells.length > 0 && (
                <div ref={(el) => { sections.current.recent = el }}>
                  <p className={SECTION_TITLE}>{t('emoji.recent')}</p>
                  <div className="grid grid-cols-9">{recentCells.map(cell)}</div>
                </div>
              )}
              {customByServer.map((g) => (
                <div key={g.serverId} ref={(el) => { sections.current[`server:${g.serverId}`] = el }}>
                  <p className={SECTION_TITLE}>{g.serverName}</p>
                  <div className="grid grid-cols-9">{g.emojis.map((e) => cell(customCellData(e)))}</div>
                </div>
              ))}
              {data.categories.map((cat) => (
                <div key={cat.id} ref={(el) => { sections.current[cat.id] = el }}>
                  <p className={SECTION_TITLE}>{categoryLabel(cat.id, cat.name)}</p>
                  <div className="grid grid-cols-9 [content-visibility:auto]">{cat.emojis.map(std)}</div>
                </div>
              ))}
            </>
          )}
        </div>
      </div>

      {/* What's under the pointer */}
      <div className="flex h-10 items-center gap-2.5 rounded-lg bg-bg-column px-3">
        {hovered ? (
          <>
            <Emoji emoji={hovered.text} size="26px" />
            <div className="min-w-0 leading-tight">
              <p className="truncate text-[13px] font-bold text-text-primary">{hovered.title}</p>
              <p className="truncate text-[11px] text-text-muted">{hovered.sub}</p>
            </div>
          </>
        ) : (
          <p className="text-xs text-text-muted">{t('emoji.pick')}</p>
        )}
      </div>
    </div>
  )
}

const PANEL = 'z-50 rounded-xl border border-border bg-bg-primary p-3 shadow-2xl animate-in fade-in zoom-in-95 duration-150'

/** The composer's emoji key and its picker. */
export function EmojiPicker({ onSelectEmoji, disabled = false }: { onSelectEmoji: (emoji: string) => void; disabled?: boolean }) {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger asChild>
        <button type="button" disabled={disabled} title={t('emoji.insert')} aria-label={t('emoji.insert')} className={COMPOSER_KEY}>
          <Smile size={18} />
        </button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content side="top" align="end" sideOffset={8} collisionPadding={8} className={PANEL}>
          <EmojiPickerPanel
            onPick={(emoji, shift) => {
              onSelectEmoji(emoji)
              if (!shift) setOpen(false)
            }}
          />
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  )
}

/** "Adicionar reação": a key that opens the picker; a pick reacts. */
export function ReactionPicker({
  onReact,
  className,
  onOpenChange,
}: {
  onReact: (emoji: string) => void
  className: string
  /** The hover bar holding the key stays shown while the picker is open. */
  onOpenChange?: (open: boolean) => void
}) {
  const { t } = useTranslation()
  const [open, setOpenState] = useState(false)
  const setOpen = (v: boolean) => {
    setOpenState(v)
    onOpenChange?.(v)
  }
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger asChild>
        <button type="button" title={t('chat.addReaction')} aria-label={t('chat.addReaction')} className={className}>
          <SmilePlus size={16} />
        </button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content side="left" align="start" sideOffset={8} collisionPadding={8} className={PANEL}>
          <EmojiPickerPanel
            onPick={(emoji, shift) => {
              onReact(emoji)
              if (!shift) setOpen(false)
            }}
          />
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  )
}
