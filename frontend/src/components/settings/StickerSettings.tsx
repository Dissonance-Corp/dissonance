/**
 * Server settings → Figurinhas: the server's stickers. Add (PNG/APNG, GIF or
 * WebP; the name comes from the file), edit name, related emoji and
 * description in place, remove; up to 30. Anyone in the server can send
 * them in any server or DM.
 */

import { useRef, useState } from 'react'
import { ImagePlus, Sticker as StickerIcon, Trash2 } from 'lucide-react'
import {
  stickerErrorMessage,
  useCreateSticker,
  useDeleteSticker,
  useServerStickers,
  useUpdateSticker,
} from '@/hooks/useStickers'
import { uploadEmojiFile } from '@/hooks/useEmojis'
import { stickerNameFromFile, stickerUrl, type Sticker } from '@/lib/sticker'
import { SettingsBody, SettingsHeader, SETTINGS_CARD } from '@/components/settings/SettingsPage'
import { toast } from '@/stores/toastStore'
import { useTranslation } from 'react-i18next'

const MAX = 30
const ACCEPT = 'image/png,image/apng,image/gif,image/webp'
const FIELD =
  'h-8 rounded-md border border-transparent bg-transparent px-2 text-sm text-text-primary outline-none hover:border-line focus:border-brand'

export function StickerSettings({ serverId }: { serverId: string }) {
  const { t } = useTranslation()
  const { data: stickers = [], isLoading } = useServerStickers(serverId)
  const create = useCreateSticker()
  const [uploading, setUploading] = useState(false)
  const input = useRef<HTMLInputElement>(null)
  const full = stickers.length >= MAX

  async function add(files: FileList | null) {
    if (!files?.length) return
    setUploading(true)
    try {
      for (const file of Array.from(files).slice(0, MAX - stickers.length)) {
        try {
          const url = await uploadEmojiFile(file)
          await create.mutateAsync({ serverId, url, name: stickerNameFromFile(file.name) })
        } catch (e) {
          toast.error(t('common.addFailed', { file: file.name }), stickerErrorMessage(e))
        }
      }
    } finally {
      setUploading(false)
      if (input.current) input.current.value = ''
    }
  }

  return (
    <>
      <SettingsHeader icon={StickerIcon} color="#FF7EB6" title={t('serverSettings.tabs.stickers')} subtitle={t('serverSettings.sub.stickers')} />
      <SettingsBody>
        <div className={`p-4 ${SETTINGS_CARD}`}>
          <div className="flex items-center gap-3">
            <div className="min-w-0 flex-1">
              <p className="text-sm font-extrabold text-text-primary">{t('serverSettings.stickers.add')}</p>
              <p className="mt-0.5 text-xs text-text-muted">{t('serverSettings.stickers.addHint')}</p>
            </div>
            <button
              type="button"
              disabled={full || uploading}
              onClick={() => input.current?.click()}
              className="flex h-9 shrink-0 items-center gap-2 rounded-lg bg-brand px-4 text-[13px] font-bold text-white hover:bg-brand-hover disabled:opacity-45 disabled:cursor-not-allowed cursor-pointer"
            >
              <ImagePlus size={16} />
              {t(uploading ? 'common.uploading' : 'common.uploadImage')}
            </button>
            <input ref={input} type="file" accept={ACCEPT} multiple hidden onChange={(e) => void add(e.target.files)} />
          </div>
        </div>

        <div className={`mt-3 ${SETTINGS_CARD}`}>
          <div className="flex items-center justify-between border-b border-line px-4 py-3">
            <p className="text-[11px] font-extrabold uppercase tracking-wider text-text-muted">{t('serverSettings.stickers.list')}</p>
            <p className={`text-xs font-bold ${full ? 'text-danger' : 'text-text-muted'}`}>
              {stickers.length}/{MAX}
            </p>
          </div>
          {isLoading && <p className="px-4 py-6 text-center text-xs text-text-muted">{t('common.loading')}</p>}
          {!isLoading && stickers.length === 0 && (
            <p className="px-4 py-8 text-center text-sm text-text-muted">{t('serverSettings.stickers.empty')}</p>
          )}
          <ul>
            {stickers.map((s) => (
              <StickerRow key={s.id} serverId={serverId} sticker={s} />
            ))}
          </ul>
        </div>
      </SettingsBody>
    </>
  )
}

/** One sticker: image, then name, emoji and description (saved on blur / Enter), remove. */
function StickerRow({ serverId, sticker }: { serverId: string; sticker: Sticker }) {
  const { t } = useTranslation()
  const update = useUpdateSticker()
  const remove = useDeleteSticker()
  const [name, setName] = useState(sticker.name)
  const [emoji, setEmoji] = useState(sticker.emoji ?? '')
  const [description, setDescription] = useState(sticker.description ?? '')

  async function save(field: 'name' | 'emoji' | 'description', value: string) {
    const current = (field === 'name' ? sticker.name : sticker[field]) ?? ''
    const next = value.trim()
    if (next === current) return
    if (field === 'name' && next.length < 2) return setName(sticker.name)
    try {
      await update.mutateAsync({ serverId, stickerId: sticker.id, [field]: next || null })
    } catch (e) {
      toast.error(t('serverSettings.stickers.saveFailed'), stickerErrorMessage(e))
      setName(sticker.name)
      setEmoji(sticker.emoji ?? '')
      setDescription(sticker.description ?? '')
    }
  }

  const enter = (e: React.KeyboardEvent<HTMLInputElement>) => e.key === 'Enter' && e.currentTarget.blur()

  return (
    <li className="group flex items-center gap-3 border-b border-line px-4 py-2 last:border-b-0 hover:bg-bg-primary">
      <img src={stickerUrl(sticker.id)} alt={sticker.name} className="size-14 shrink-0 object-contain" />
      <div className="grid min-w-0 flex-1 grid-cols-[minmax(0,1fr)_3.5rem] gap-1">
        <input
          value={name}
          onChange={(e) => setName(e.target.value)}
          onBlur={() => void save('name', name)}
          onKeyDown={enter}
          maxLength={30}
          aria-label={t('serverSettings.stickers.nameOf', { name: sticker.name })}
          className={`${FIELD} font-semibold`}
        />
        <input
          value={emoji}
          onChange={(e) => setEmoji(e.target.value)}
          onBlur={() => void save('emoji', emoji)}
          onKeyDown={enter}
          maxLength={16}
          placeholder="😀"
          title={t('serverSettings.stickers.emoji')}
          aria-label={t('serverSettings.stickers.emojiOf', { name: sticker.name })}
          className={`${FIELD} text-center placeholder-border`}
        />
        <input
          value={description}
          onChange={(e) => setDescription(e.target.value)}
          onBlur={() => void save('description', description)}
          onKeyDown={enter}
          maxLength={100}
          placeholder={t('serverSettings.stickers.descriptionPlaceholder')}
          aria-label={t('serverSettings.stickers.descriptionOf', { name: sticker.name })}
          className={`${FIELD} col-span-2 text-xs text-text-secondary placeholder-border`}
        />
      </div>
      {sticker.animated && <span className="rounded bg-bg-surface px-1.5 py-0.5 text-[10px] font-bold text-text-secondary">GIF</span>}
      <button
        type="button"
        onClick={() =>
          void remove
            .mutateAsync({ serverId, stickerId: sticker.id })
            .catch((e) => toast.error(t('common.removeFailed'), stickerErrorMessage(e)))
        }
        title={t('serverSettings.stickers.remove')}
        aria-label={t('common.removeNamed', { name: sticker.name })}
        className="flex size-8 items-center justify-center rounded-lg text-text-muted opacity-0 hover:bg-danger/15 hover:text-danger group-hover:opacity-100 focus:opacity-100 cursor-pointer"
      >
        <Trash2 size={16} />
      </button>
    </li>
  )
}
