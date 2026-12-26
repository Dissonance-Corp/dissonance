/**
 * StickerPicker — the composer's sticker key: the stickers of every server
 * the user is in, by server, searchable by name, emoji or description. A
 * click sends the sticker on its own (`<sticker:id>`), in any server or DM.
 */

import { useTranslation } from 'react-i18next'
import { useMemo, useState } from 'react'
import * as Popover from '@radix-ui/react-popover'
import { Search, Sticker as StickerIcon } from 'lucide-react'
import { COMPOSER_KEY } from './composerKey'
import { useUsableStickers } from '@/hooks/useStickers'
import { stickerUrl, type Sticker } from '@/lib/sticker'

const PANEL =
  'z-50 rounded-xl border border-border bg-bg-primary p-3 shadow-2xl animate-in fade-in zoom-in-95 duration-150'

export function StickerPicker({ onSelectSticker, disabled = false }: { onSelectSticker: (token: string) => void; disabled?: boolean }) {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger asChild>
        <button type="button" disabled={disabled} title={t('sticker.title')} aria-label={t('sticker.send')} className={COMPOSER_KEY}>
          <StickerIcon size={18} />
        </button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content side="top" align="end" sideOffset={8} collisionPadding={8} className={PANEL}>
          <StickerPanel
            onPick={(s) => {
              onSelectSticker(s.token)
              setOpen(false)
            }}
          />
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  )
}

function StickerPanel({ onPick }: { onPick: (s: Sticker) => void }) {
  const { t } = useTranslation()
  const { data: stickers = [], isLoading } = useUsableStickers(true)
  const [search, setSearch] = useState('')
  const [hovered, setHovered] = useState<Sticker | null>(null)

  // By server, keeping the API's order (servers by name, stickers by name).
  const sections = useMemo(() => {
    const q = search.trim().toLowerCase()
    const match = (s: Sticker) =>
      !q || s.name.toLowerCase().includes(q) || (s.emoji ?? '').includes(q) || (s.description ?? '').toLowerCase().includes(q)
    const out: { serverId: string; serverName: string; list: Sticker[] }[] = []
    for (const s of stickers.filter(match)) {
      const last = out[out.length - 1]
      if (last && last.serverId === s.serverId) last.list.push(s)
      else out.push({ serverId: s.serverId, serverName: s.serverName ?? t('settings.about.server'), list: [s] })
    }
    return out
  }, [stickers, search, t])

  return (
    <div className="flex w-[420px] max-w-[calc(100vw-1rem)] flex-col gap-2">
      <label className="flex h-9 items-center gap-2 rounded-lg border border-line bg-bg-rail px-2.5 focus-within:border-brand">
        <Search size={14} className="shrink-0 text-text-muted" />
        <input
          autoFocus
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          placeholder={t('sticker.search')}
          aria-label={t('sticker.search')}
          className="min-w-0 flex-1 bg-transparent text-[13px] text-text-primary placeholder-text-muted outline-none"
        />
      </label>

      <div className="h-[320px] overflow-y-auto pr-1">
        {isLoading && <p className="py-10 text-center text-xs text-text-muted">{t('common.loading')}</p>}
        {!isLoading && sections.length === 0 && (
          <p className="px-4 py-10 text-center text-xs leading-relaxed text-text-muted">
            {search.trim()
              ? t('sticker.none')
              : t('sticker.empty')}
          </p>
        )}
        {sections.map((sec) => (
          <div key={sec.serverId} className="mb-2">
            <p className="sticky top-0 z-10 bg-bg-primary px-1 py-1 text-[11px] font-extrabold uppercase tracking-wider text-text-muted">
              {sec.serverName}
            </p>
            <div className="grid grid-cols-4 gap-1">
              {sec.list.map((s) => (
                <button
                  key={s.id}
                  type="button"
                  onClick={() => onPick(s)}
                  onMouseEnter={() => setHovered(s)}
                  onFocus={() => setHovered(s)}
                  title={s.name}
                  aria-label={t('sticker.sendNamed', { name: s.name })}
                  className="flex aspect-square items-center justify-center rounded-lg p-1.5 hover:bg-bg-surface cursor-pointer"
                >
                  <img src={stickerUrl(s.id)} alt="" loading="lazy" className="size-full object-contain" />
                </button>
              ))}
            </div>
          </div>
        ))}
      </div>

      {/* The hovered sticker's name, like the emoji picker's footer. */}
      <div className="flex h-11 items-center gap-2 rounded-lg bg-bg-rail px-2.5">
        {hovered ? (
          <>
            <img src={stickerUrl(hovered.id)} alt="" className="size-8 object-contain" />
            <div className="min-w-0">
              <p className="truncate text-[13px] font-bold text-text-primary">
                {hovered.emoji ? `${hovered.emoji} ` : ''}
                {hovered.name}
              </p>
              <p className="truncate text-[11px] text-text-muted">{hovered.description || t('emoji.fromServer', { server: hovered.serverName ?? t('sticker.aServer') })}</p>
            </div>
          </>
        ) : (
          <p className="text-xs text-text-muted">{t('sticker.pick')}</p>
        )}
      </div>
    </div>
  )
}
