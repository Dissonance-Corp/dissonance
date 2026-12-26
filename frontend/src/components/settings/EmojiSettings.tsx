/**
 * Server settings → Emojis: the server's custom emoji (Discord-style). Add
 * (PNG, GIF, WebP or JPEG; the name comes from the file and can be changed),
 * rename and remove, up to 50. Anyone in the server can then use them in
 * any server or DM, and as reactions.
 */

import { useRef, useState } from 'react'
import { ImagePlus, SmilePlus, Trash2 } from 'lucide-react'
import {
  emojiErrorMessage,
  emojiNameFromFile,
  uploadEmojiFile,
  useCreateEmoji,
  useDeleteEmoji,
  useRenameEmoji,
  useServerEmojis,
} from '@/hooks/useEmojis'
import { customEmojiUrl, type CustomEmoji } from '@/lib/emoji'
import { SettingsBody, SettingsHeader, SETTINGS_CARD } from '@/components/settings/SettingsPage'
import { toast } from '@/stores/toastStore'
import { useTranslation } from 'react-i18next'

const MAX = 50
const ACCEPT = 'image/png,image/gif,image/webp,image/jpeg'

export function EmojiSettings({ serverId }: { serverId: string }) {
  const { t } = useTranslation()
  const { data: emojis = [], isLoading } = useServerEmojis(serverId)
  const create = useCreateEmoji()
  const [uploading, setUploading] = useState(false)
  const input = useRef<HTMLInputElement>(null)
  const full = emojis.length >= MAX

  async function add(files: FileList | null) {
    if (!files?.length) return
    setUploading(true)
    try {
      for (const file of Array.from(files).slice(0, MAX - emojis.length)) {
        try {
          const url = await uploadEmojiFile(file)
          await create.mutateAsync({ serverId, name: emojiNameFromFile(file.name), url })
        } catch (e) {
          toast.error(t('common.addFailed', { file: file.name }), emojiErrorMessage(e))
        }
      }
    } finally {
      setUploading(false)
      if (input.current) input.current.value = ''
    }
  }

  return (
    <>
      <SettingsHeader icon={SmilePlus} color="#F4B942" title={t('serverSettings.tabs.emojis')} subtitle={t('serverSettings.sub.emojis')} />
      <SettingsBody>
        <div className={`p-4 ${SETTINGS_CARD}`}>
          <div className="flex items-center gap-3">
            <div className="min-w-0 flex-1">
              <p className="text-sm font-extrabold text-text-primary">{t('serverSettings.emojis.add')}</p>
              <p className="mt-0.5 text-xs text-text-muted">{t('serverSettings.emojis.addHint')}</p>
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
            <p className="text-[11px] font-extrabold uppercase tracking-wider text-text-muted">{t('serverSettings.emojis.list')}</p>
            <p className={`text-xs font-bold ${full ? 'text-danger' : 'text-text-muted'}`}>
              {emojis.length}/{MAX}
            </p>
          </div>
          {isLoading && <p className="px-4 py-6 text-center text-xs text-text-muted">{t('common.loading')}</p>}
          {!isLoading && emojis.length === 0 && (
            <p className="px-4 py-8 text-center text-sm text-text-muted">{t('serverSettings.emojis.empty')}</p>
          )}
          <ul>
            {emojis.map((e) => (
              <EmojiRow key={e.id} serverId={serverId} emoji={e} />
            ))}
          </ul>
        </div>
      </SettingsBody>
    </>
  )
}

/** One emoji: image, editable name (saved on blur / Enter), its token, remove. */
function EmojiRow({ serverId, emoji }: { serverId: string; emoji: CustomEmoji }) {
  const { t } = useTranslation()
  const rename = useRenameEmoji()
  const remove = useDeleteEmoji()
  const [name, setName] = useState(emoji.name)

  async function save() {
    const next = name.trim()
    if (!next || next === emoji.name) return setName(emoji.name)
    try {
      await rename.mutateAsync({ serverId, emojiId: emoji.id, name: next })
    } catch (e) {
      toast.error(t('common.renameFailed'), emojiErrorMessage(e))
      setName(emoji.name)
    }
  }

  async function destroy() {
    try {
      await remove.mutateAsync({ serverId, emojiId: emoji.id })
    } catch (e) {
      toast.error(t('common.removeFailed'), emojiErrorMessage(e))
    }
  }

  return (
    <li className="group flex items-center gap-3 border-b border-line px-4 py-2 last:border-b-0 hover:bg-bg-primary">
      <img src={customEmojiUrl(emoji.id)} alt={`:${emoji.name}:`} className="size-8 shrink-0 object-contain" />
      {/* `:name:`, the field as wide as the name. */}
      <div className="flex min-w-0 items-center rounded-lg border border-transparent px-2 focus-within:border-brand hover:border-line">
        <span className="text-sm text-text-muted">:</span>
        {/* Sized by an invisible copy of the name (same cell of a grid). */}
        <span className="inline-grid">
          <span aria-hidden className="invisible col-start-1 row-start-1 whitespace-pre text-sm font-semibold">
            {name || '  '}
          </span>
          <input
            value={name}
            onChange={(e) => setName(e.target.value)}
            onBlur={() => void save()}
            onKeyDown={(e) => e.key === 'Enter' && (e.currentTarget as HTMLInputElement).blur()}
            maxLength={32}
            // Its own default width (~20 chars) would size the cell.
            size={1}
            aria-label={t('serverSettings.emojis.nameOf', { name: emoji.name })}
            className="col-start-1 row-start-1 h-8 w-full min-w-0 bg-transparent text-sm font-semibold text-text-primary outline-none"
          />
        </span>
        <span className="text-sm text-text-muted">:</span>
      </div>
      <span className="flex-1" />
      {emoji.animated && <span className="rounded bg-bg-surface px-1.5 py-0.5 text-[10px] font-bold text-text-secondary">GIF</span>}
      <button
        type="button"
        onClick={() => void destroy()}
        title={t('serverSettings.emojis.remove')}
        aria-label={t('common.removeNamed', { name: `:${emoji.name}:` })}
        className="flex size-8 items-center justify-center rounded-lg text-text-muted opacity-0 hover:bg-danger/15 hover:text-danger group-hover:opacity-100 focus:opacity-100 cursor-pointer"
      >
        <Trash2 size={16} />
      </button>
    </li>
  )
}
