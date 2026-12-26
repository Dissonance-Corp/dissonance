/**
 * MessageInput — textarea with send, Shift+Enter for newline,
 * file attachment upload & progress preview, reply preview, and character counter.
 * On phones Enter breaks the line and a send button appears once there is something to send.
 */

import { useState, useRef, useCallback, useEffect } from 'react'
import { X, FileText, Hash, Volume2, Users, Plus, Vote, SendHorizontal, Timer, Eye, EyeOff } from 'lucide-react'
import { slowmodeLabel } from '@/lib/slowmode'
import { isMobileDevice } from '@/lib/device'
import type { Message, Attachment } from '@/stores/messagingStore'
import { checkUploadSizes } from '@/lib/uploadLimits'
import { isSpoilerName, markSpoiler, plainName } from '@/lib/spoilerFile'
import { toast } from '@/stores/toastStore'
import { EmojiPicker } from './EmojiPicker'
import { GifPicker } from './GifPicker'
import { StickerPicker } from './StickerPicker'
import { COMPOSER_KEY } from './composerKey'
import { usePollStore } from '@/stores/pollStore'
import { useComposerStore, type PendingFile } from '@/stores/composerStore'
import { commandSuggestions, runCommand } from '@/lib/commands'
import { useTranslation } from 'react-i18next'
import { enterTakesComposer } from '@/lib/enterToComposer'

export interface MentionMember {
  id: string
  displayName: string
  avatarUrl?: string | null
}

export interface MentionChannel {
  id: string
  name: string
  type: string
}

interface Props {
  channelName: string
  /** What the empty box says, when it isn't a channel ("Message #name" by default). */
  placeholder?: string
  disabled?: boolean
  /** The chat's own box: Enter with nothing else taking the keyboard puts the cursor here. */
  enterFocuses?: boolean
  /** Shown in the disabled box instead of the generic "no permission". */
  disabledReason?: string
  /**
   * Channel or conversation id. The box keeps a draft per key (text, files; the text
   * survives a restart), and text the server refused for going too fast comes back here.
   */
  draftKey?: string
  /** Up-arrow in an empty box: edit my last message. True when there was one to edit. */
  onEditLast?: () => boolean
  /** The channel's slow mode in seconds: shown as a mark in the box (0 or absent: none). */
  slowmodeSeconds?: number
  replyTo: Message | null
  onCancelReply: () => void
  onSend: (content: string, replyToId?: string, attachments?: Attachment[], files?: File[]) => void
  onTyping: () => void
  onStopTyping: () => void
  members?: MentionMember[]
  channels?: MentionChannel[]
}

const MAX_LENGTH = 4000

function formatFileSize(bytes: number) {
  if (!bytes || bytes === 0) return '0 B'
  const k = 1024
  const sizes = ['B', 'KB', 'MB', 'GB']
  const i = Math.floor(Math.log(bytes) / Math.log(k))
  return `${parseFloat((bytes / Math.pow(k, i)).toFixed(2))} ${sizes[i]}`
}

export function MessageInput({
  draftKey,
  onEditLast,
  slowmodeSeconds = 0,
  channelName,
  placeholder,
  disabled,
  enterFocuses = false,
  disabledReason,
  replyTo,
  onCancelReply,
  onSend,
  onTyping,
  onStopTyping,
  members = [],
  channels = [],
}: Props) {
  const { t } = useTranslation()
  // On a phone the Enter key is for a new line; sending is done with the button.
  const [mobile] = useState(() => isMobileDevice())
  const [content, setContent] = useState('')
  // A message refused for going too fast returns to the box (lib/sendLimits.ts).
  const returned = useComposerStore((s) => (draftKey ? s.returned[draftKey] : undefined))
  useEffect(() => {
    if (!draftKey || returned === undefined) return
    const text = useComposerStore.getState().take(draftKey)
    if (text === undefined) return
    setContent((current) => (current.trim() ? `${text}\n${current}` : text))
  }, [draftKey, returned])
  const [pendingFiles, setPendingFiles] = useState<PendingFile[]>([])

  // Drafts per chat (stores/composerStore). `boxOf` says whose draft the box holds right
  // now (account and chat), set in the same render as the text it describes: saving only
  // happens when it matches the chat shown, so a switch, a late sign-in or StrictMode's
  // second run of the effects can never write one chat's text into another.
  const owner = useComposerStore((s) => s.owner)
  const storedDraft = useComposerStore((s) => (draftKey ? s.drafts[draftKey] : undefined))
  const tag = `${owner ?? ''}|${draftKey ?? ''}`
  const [boxOf, setBoxOf] = useState<string | null>(null)
  useEffect(() => {
    if (!draftKey || boxOf !== tag) return
    useComposerStore.getState().setDraft(draftKey, content)
  }, [draftKey, tag, boxOf, content])
  useEffect(() => {
    if (!draftKey || boxOf !== tag) return
    useComposerStore.getState().setFiles(draftKey, pendingFiles)
  }, [draftKey, tag, boxOf, pendingFiles])
  useEffect(() => {
    if (boxOf === tag) return
    const store = useComposerStore.getState()
    setContent(draftKey ? (store.drafts[draftKey] ?? '') : '')
    setPendingFiles(draftKey ? (store.files[draftKey] ?? []) : [])
    setBoxOf(tag)
  }, [draftKey, tag, boxOf, storedDraft])
  const [autocomplete, setAutocomplete] = useState<{
    trigger: '@' | '#' | '$' | '/'
    query: string
    startIndex: number
  } | null>(null)
  const [selectedIndex, setSelectedIndex] = useState(0)

  const openCreatePoll = usePollStore((s) => s.openCreatePoll)
  // `/giphy search` opens the GIF panel with that search.
  const [gifOpen, setGifOpen] = useState(false)
  const [gifSearch, setGifSearch] = useState('')
  const textareaRef = useRef<HTMLTextAreaElement>(null)
  const fileInputRef = useRef<HTMLInputElement>(null)

  // Choosing "Reply" puts the cursor in the box, ready to type (no second click).
  useEffect(() => {
    if (replyTo?.id) textareaRef.current?.focus()
  }, [replyTo?.id])

  // Enter with nothing else taking the keyboard: into this box (lib/enterToComposer).
  useEffect(() => {
    if (!enterFocuses || disabled) return
    const onKey = (e: KeyboardEvent) => {
      if (!enterTakesComposer(e)) return
      e.preventDefault()
      textareaRef.current?.focus()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [enterFocuses, disabled])

  function addFiles(files: FileList | File[]) {
    const chosen = Array.from(files)
    console.info(`[Dissonance:Chat] ${chosen.length} file(s) selected:`, chosen.map((f) => ({ name: f.name, size: f.size, type: f.type })))
    // Over the size limit: never attached, so it is never sent (the server checks again).
    const { accepted: fileArray, rejected } = checkUploadSizes(chosen)
    rejected.forEach(({ message }) => toast.error(t('upload.tooBigTitle'), message))
    const list: PendingFile[] = []
    fileArray.forEach((file) => {
      const isImg = file.type.startsWith('image/')
      list.push({
        file,
        previewUrl: isImg ? URL.createObjectURL(file) : undefined,
        ...(isImg && isSpoilerName(file.name) ? { spoiler: true } : {}),
      })
    })
    setPendingFiles((prev) => [...prev, ...list])
  }

  function handleFileChange(e: React.ChangeEvent<HTMLInputElement>) {
    if (e.target.files && e.target.files.length > 0) {
      addFiles(e.target.files)
      e.target.value = ''
    }
  }

  function handleRemoveFile(index: number) {
    setPendingFiles((prev) => {
      const removed = prev[index]
      if (removed?.previewUrl) URL.revokeObjectURL(removed.previewUrl)
      return prev.filter((_, i) => i !== index)
    })
  }

  function handleToggleSpoiler(index: number) {
    setPendingFiles((prev) => prev.map((item, i) => (i === index ? { ...item, spoiler: !item.spoiler } : item)))
  }

  function handlePaste(e: React.ClipboardEvent<HTMLTextAreaElement>) {
    if (e.clipboardData.files && e.clipboardData.files.length > 0) {
      e.preventDefault()
      console.info('[Dissonance:Chat] File(s) pasted from clipboard')
      addFiles(e.clipboardData.files)
    }
  }

  const handleSend = useCallback(() => {
    // Slash commands: rewrite the text, or open a tool and clear the box.
    const command = runCommand(content)
    if (command?.kind === 'incomplete') return
    if (command?.kind === 'gif' || command?.kind === 'poll') {
      setContent('')
      onStopTyping()
      if (textareaRef.current) textareaRef.current.style.height = 'auto'
      if (command.kind === 'gif') {
        setGifSearch(command.search)
        setGifOpen(true)
      } else {
        openCreatePoll(undefined, command.question)
      }
      return
    }
    const trimmed = command?.kind === 'send' ? command.content : content.trim()
    if ((!trimmed && pendingFiles.length === 0) || trimmed.length > MAX_LENGTH) return

    // A spoiler picture goes under a name that says so.
    const filesToSend = pendingFiles.map((p) => (p.previewUrl ? markSpoiler(p.file, !!p.spoiler) : p.file))

    console.info('[Dissonance:Chat] Sending message:', {
      contentLength: trimmed.length,
      replyToId: replyTo?.id,
      filesCount: filesToSend.length,
    })

    if (filesToSend.length > 0) {
      onSend(trimmed, replyTo?.id, undefined, filesToSend)
    } else {
      onSend(trimmed, replyTo?.id)
    }

    setContent('')
    setPendingFiles([])
    onCancelReply()
    onStopTyping()
    if (textareaRef.current) textareaRef.current.style.height = 'auto'
  }, [content, pendingFiles, replyTo, onSend, onCancelReply, onStopTyping, openCreatePoll])

  // Compute autocomplete options based on trigger and query
  const autocompleteItems = (() => {
    if (!autocomplete) return []
    const q = autocomplete.query.toLowerCase()

    if (autocomplete.trigger === '@') {
      const list: Array<{ id: string; name: string; avatarUrl?: string | null; isSpecial?: boolean; desc?: string }> = []
      if ('everyone'.includes(q)) {
        list.push({ id: 'everyone', name: 'everyone', isSpecial: true, desc: t('chat.mention.everyone') })
      }
      if ('here'.includes(q)) {
        list.push({ id: 'here', name: 'here', isSpecial: true, desc: t('chat.mention.here') })
      }
      members
        .filter((m) => m.displayName.toLowerCase().includes(q))
        .forEach((m) => {
          list.push({ id: m.id, name: m.displayName, avatarUrl: m.avatarUrl })
        })
      return list.slice(0, 8)
    }

    if (autocomplete.trigger === '#') {
      return channels
        .filter((c) => c.name.toLowerCase().includes(q))
        .map((c) => ({ id: c.id, name: c.name, type: c.type }))
        .slice(0, 8)
    }

    if (autocomplete.trigger === '/') {
      return (commandSuggestions(`/${autocomplete.query}`) ?? []).map((c) => ({
        id: `cmd-${c.name}`,
        name: c.name,
        arg: t(`chat.cmd.arg.${c.arg}`),
        required: c.required,
        desc: t(`chat.cmd.${c.name}`),
      }))
    }

    if (autocomplete.trigger === '$') {
      const actions = [
        {
          id: 'create_poll',
          name: t('chat.createPoll'),
          isPoll: true,
          desc: t('chat.createPollHint'),
        },
      ]
      return actions.filter(
        (a) => a.name.toLowerCase().includes(q) || a.desc.toLowerCase().includes(q)
      )
    }

    return []
  })()

  // Reset selectedIndex when query/items change
  useEffect(() => {
    setSelectedIndex(0)
  }, [autocomplete?.query, autocomplete?.trigger])

  function selectAutocompleteItem(item: { name: string; isPoll?: boolean }) {
    if (!autocomplete || !textareaRef.current) return
    const beforeTrigger = content.slice(0, autocomplete.startIndex)
    const afterCursor = content.slice(textareaRef.current.selectionStart || autocomplete.startIndex + autocomplete.query.length + 1)

    if (item.isPoll || autocomplete.trigger === '$') {
      // Remove the $ character without sending it and open poll creation modal
      setContent(beforeTrigger + afterCursor)
      setAutocomplete(null)
      openCreatePoll()
      return
    }

    const insertion = `${autocomplete.trigger}${item.name} `
    const newContent = beforeTrigger + insertion + afterCursor
    setContent(newContent)
    setAutocomplete(null)

    setTimeout(() => {
      if (textareaRef.current) {
        textareaRef.current.focus()
        const newPos = beforeTrigger.length + insertion.length
        textareaRef.current.selectionStart = textareaRef.current.selectionEnd = newPos
      }
    }, 0)
  }

  function handleKeyDown(e: React.KeyboardEvent<HTMLTextAreaElement>) {
    // Up-arrow in an empty box (and no autocomplete open): edit my last message.
    if (
      e.key === 'ArrowUp' &&
      !autocomplete &&
      !content &&
      pendingFiles.length === 0 &&
      !e.shiftKey && !e.altKey && !e.ctrlKey && !e.metaKey &&
      onEditLast?.()
    ) {
      e.preventDefault()
      return
    }
    if (autocomplete && autocompleteItems.length > 0) {
      if (e.key === 'ArrowDown') {
        e.preventDefault()
        setSelectedIndex((prev) => (prev + 1) % autocompleteItems.length)
        return
      }
      if (e.key === 'ArrowUp') {
        e.preventDefault()
        setSelectedIndex((prev) => (prev - 1 + autocompleteItems.length) % autocompleteItems.length)
        return
      }
      if (e.key === 'Enter' || e.key === 'Tab') {
        e.preventDefault()
        const chosen = autocompleteItems[selectedIndex]
        if (chosen) {
          selectAutocompleteItem(chosen)
          return
        }
      }
      if (e.key === 'Escape') {
        e.preventDefault()
        setAutocomplete(null)
        return
      }
    }

    if (e.key === 'Enter' && !e.shiftKey && !mobile) {
      e.preventDefault()
      handleSend()
    }
  }

  function handleChange(e: React.ChangeEvent<HTMLTextAreaElement>) {
    const val = e.target.value
    setContent(val)
    onTyping()
    const el = e.target
    el.style.height = 'auto'
    el.style.height = `${Math.min(el.scrollHeight, 200)}px`

    // Check for /, @, # or $ triggers
    const cursor = el.selectionStart || val.length
    const textBefore = val.slice(0, cursor)
    // A command name being typed at the very start of the box.
    if (commandSuggestions(textBefore)) {
      setAutocomplete({ trigger: '/', query: textBefore.slice(1), startIndex: 0 })
      return
    }
    const match = textBefore.match(/(?:^|\s)([@#$])([a-zA-Z0-9_\-\u00C0-\u017F]*)$/)

    if (match) {
      const trigger = match[1] as '@' | '#' | '$'
      const query = match[2]
      const startIndex = cursor - query.length - 1
      setAutocomplete({ trigger, query, startIndex })
    } else {
      setAutocomplete(null)
    }
  }

  const overLimit = content.length > MAX_LENGTH
  const canSend = (content.trim().length > 0 || pendingFiles.length > 0) && !overLimit && !disabled

  function handleInsertEmoji(emoji: string) {
    const textarea = textareaRef.current
    if (!textarea) {
      setContent((prev) => prev + emoji)
      return
    }
    const start = textarea.selectionStart ?? content.length
    const end = textarea.selectionEnd ?? content.length
    const newContent = content.substring(0, start) + emoji + content.substring(end)
    setContent(newContent)
    setTimeout(() => {
      textarea.focus()
      textarea.selectionStart = textarea.selectionEnd = start + emoji.length
    }, 0)
  }

  return (
    // Same box as the user card to the left: 8px above the bottom and 66px tall (64 + borders).
    <div className="relative px-4 pb-2 shrink-0">
      {/* Autocomplete Mention / Channel Popover */}
      {autocomplete && autocompleteItems.length > 0 && (
        <div className="absolute left-4 right-4 bottom-[calc(100%-8px)] mb-2 bg-bg-surface rounded-lg shadow-2xl border border-border overflow-hidden z-50 text-xs">
          <div className="px-3 py-1.5 bg-bg-secondary text-text-muted font-semibold uppercase text-[10px] tracking-wider border-b border-border flex items-center justify-between">
            <span>
              {autocomplete.trigger === '@'
                ? t('chat.ac.members')
                : autocomplete.trigger === '/'
                ? t('chat.ac.commands')
                : autocomplete.trigger === '#'
                ? t('serverSettings.tabs.channels')
                : t('chat.ac.actions')}
            </span>
            <span className="text-[9px] font-normal ">{t('chat.ac.pick')}</span>
          </div>
          <div className="max-h-52 overflow-y-auto py-1">
            {autocompleteItems.map((item, idx) => {
              const isSelected = idx === selectedIndex
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => selectAutocompleteItem(item)}
                  onMouseEnter={() => setSelectedIndex(idx)}
                  className={`w-full px-3 py-2 flex items-center gap-2 text-left transition-colors cursor-pointer ${
                    isSelected ? 'bg-bg-active text-white' : 'text-text-secondary hover:bg-bg-hover/50'
                  }`}
                >
                  {autocomplete.trigger === '@' ? (
                    'isSpecial' in item && item.isSpecial ? (
                      <div className="w-6 h-6 rounded-full bg-warning/20 text-text-warning flex items-center justify-center font-bold text-xs shrink-0">
                        <Users size={13} />
                      </div>
                    ) : 'avatarUrl' in item && item.avatarUrl ? (
                      <img src={item.avatarUrl} alt="" className="w-6 h-6 rounded-full object-cover shrink-0" />
                    ) : (
                      <div className="w-6 h-6 rounded-full bg-brand text-white flex items-center justify-center font-semibold text-xs shrink-0">
                        {item.name[0]?.toUpperCase() ?? '?'}
                      </div>
                    )
                  ) : autocomplete.trigger === '/' ? (
                    <div className="w-6 h-6 rounded-lg bg-brand/20 text-brand flex items-center justify-center font-bold text-sm shrink-0">
                      /
                    </div>
                  ) : 'isPoll' in item && item.isPoll ? (
                    <div className="w-6 h-6 rounded-lg bg-brand/20 text-brand flex items-center justify-center font-bold text-xs shrink-0">
                      <Vote size={14} />
                    </div>
                  ) : 'type' in item && item.type === 'voice' ? (
                    <Volume2 size={16} className="text-text-muted shrink-0" />
                  ) : (
                    <Hash size={16} className="text-text-muted shrink-0" />
                  )}

                  <div className="flex-1 min-w-0">
                    {autocomplete.trigger === '/' && 'arg' in item ? (
                      <span className="text-sm truncate block" data-testid="command-item">
                        <span className="font-semibold">/{item.name}</span>{' '}
                        <span className="text-text-muted">{item.required ? `<${item.arg}>` : `[${item.arg}]`}</span>
                      </span>
                    ) : (
                      <span className="font-semibold text-sm truncate block">{item.name}</span>
                    )}
                    {'desc' in item && item.desc && (
                      <span className="text-[11px] text-text-muted block truncate">{item.desc}</span>
                    )}
                  </div>
                </button>
              )
            })}
          </div>
        </div>
      )}

      {/* Hidden file input */}
      <input
        ref={fileInputRef}
        type="file"
        multiple
        className="hidden"
        onChange={handleFileChange}
      />

      {/* Reply preview */}
      {replyTo && (
        <div
          className="mb-1 px-3 py-2 rounded-t-[18px] flex items-center justify-between gap-2 text-xs bg-bg-column border-b border-line text-text-muted"
        >
          <div className="flex items-center gap-2 min-w-0 flex-1 truncate">
            {/* "Replying to @name": the name is highlighted, the sentence split around it. */}
            {t('chat.replyingTo', { name: '\u0000' })
              .split('\u0000')
              .flatMap((part, i) => [
                ...(i > 0 ? [<span key={`n${i}`} className="font-semibold text-text-link shrink-0">@{replyTo.authorName ?? t('chat.unknownUser')}</span>] : []),
                ...(part.trim() ? [<span key={`p${i}`} className="shrink-0 text-text-muted">{i === 0 ? `↩ ${part.trim()}` : part.trim()}</span>] : []),
              ])}
            <span className="truncate text-text-secondary">{replyTo.content || t('chat.attachment')}</span>
          </div>
          <button
            onClick={onCancelReply}
            className="p-1 rounded-full hover:bg-bg-active text-text-muted hover:text-danger transition-colors ml-1 cursor-pointer shrink-0"
            aria-label={t('chat.cancelReply')}
            title={t('chat.cancelReply')}
          >
            <X size={14} />
          </button>
        </div>
      )}

      {/* Attachment Preview Chips inside text area (Discord Style) */}
      {pendingFiles.length > 0 && (
        <div className="mb-2 p-2 rounded-t-[18px] bg-bg-column flex flex-wrap gap-2 border-b border-line">
          {pendingFiles.map((item, idx) => (
            <div
              key={idx}
              className="relative group flex items-center gap-2 px-2.5 py-1.5 rounded-md bg-bg-surface text-text-primary border border-border max-w-[220px]"
            >
              {item.previewUrl ? (
                <img
                  src={item.previewUrl}
                  alt={plainName(item.file.name)}
                  className={`w-8 h-8 rounded object-cover shrink-0 ${item.spoiler ? 'blur-[3px]' : ''}`}
                />
              ) : (
                <FileText size={18} className="text-text-muted shrink-0" />
              )}
              <div className="min-w-0 flex-1">
                <p className="text-xs font-medium truncate">{item.previewUrl ? plainName(item.file.name) : item.file.name}</p>
                <p className="text-[10px] text-text-muted truncate">
                  {item.spoiler && <span className="font-semibold text-text-normal">{t('chat.spoilerTag')} · </span>}
                  {formatFileSize(item.file.size)}
                </p>
              </div>
              {item.previewUrl && (
                <button
                  type="button"
                  onClick={() => handleToggleSpoiler(idx)}
                  aria-pressed={!!item.spoiler}
                  className={`p-1 rounded hover:bg-bg-hover transition-colors cursor-pointer ${
                    item.spoiler ? 'text-brand' : 'text-text-muted hover:text-text-primary'
                  }`}
                  title={t(item.spoiler ? 'chat.unmarkSpoiler' : 'chat.markSpoiler')}
                  aria-label={t(item.spoiler ? 'chat.unmarkSpoiler' : 'chat.markSpoiler')}
                >
                  {item.spoiler ? <EyeOff size={13} /> : <Eye size={13} />}
                </button>
              )}
              <button
                type="button"
                onClick={() => handleRemoveFile(idx)}
                className="p-1 rounded text-text-muted hover:text-danger hover:bg-bg-hover transition-colors cursor-pointer"
                title={t('chat.removeAttachment')}
              >
                <X size={13} />
              </button>
            </div>
          ))}
        </div>
      )}

      {/* On mobile: flex-col (full-width textarea on top, toolbar on bottom like Discord mobile). On desktop: single flex row. */}
      {mobile ? (
        <div
          className={`flex flex-col gap-1.5 min-h-[58px] rounded-[18px] px-3.5 py-2.5 bg-bg-field border border-bg-surface focus-within:border-brand transition-colors ${
            replyTo || pendingFiles.length > 0 ? 'rounded-t-none' : ''
          }`}
        >
          <textarea
            ref={textareaRef}
            rows={1}
            className="w-full min-w-0 bg-transparent resize-none outline-none text-sm leading-5 py-1 placeholder-text-muted text-text-primary"
            style={{ maxHeight: '160px' }}
            placeholder={
              disabled
                ? (disabledReason ?? t('chat.noPermission'))
                : (placeholder ?? t('chat.placeholderChannel', { channel: channelName }))
            }
            value={content}
            onChange={handleChange}
            onKeyDown={handleKeyDown}
            onPaste={handlePaste}
            onBlur={onStopTyping}
            disabled={disabled}
            maxLength={MAX_LENGTH + 1}
            enterKeyHint="enter"
            aria-label={t('chat.inputAria')}
            data-composer
          />

          <div className="flex items-center justify-between gap-1 pt-0.5">
            <div className="flex items-center gap-1">
              <button
                type="button"
                onClick={() => fileInputRef.current?.click()}
                disabled={disabled}
                className={COMPOSER_KEY}
                title={t('chat.attach')}
                aria-label={t('chat.attach')}
              >
                <Plus size={18} strokeWidth={2.4} />
              </button>
            </div>

            <div className="flex items-center gap-1.5 shrink-0">
              {content.length > MAX_LENGTH - 200 && (
                <span
                  className="text-xs shrink-0 h-8 flex items-center"
                  style={{ color: overLimit ? '#F04747' : '#858B98' }}
                >
                  {MAX_LENGTH - content.length}
                </span>
              )}

              {slowmodeSeconds > 0 && (
                <span
                  className="flex h-8 shrink-0 items-center gap-1 text-[11px] font-bold text-text-muted"
                  title={t('chat.slowmodeOn', { time: slowmodeLabel(slowmodeSeconds) })}
                  data-testid="composer-slowmode"
                >
                  <Timer size={14} />
                  {slowmodeLabel(slowmodeSeconds)}
                </span>
              )}

              <button
                type="button"
                onClick={() => openCreatePoll()}
                disabled={disabled}
                className={COMPOSER_KEY}
                title={`${t('chat.createPoll')} ($)`}
                aria-label={t('chat.createPoll')}
              >
                <Vote size={17} />
              </button>
              <GifPicker
                open={gifOpen}
                onOpenChange={(o) => {
                  setGifOpen(o)
                  if (!o) setGifSearch('')
                }}
                initialSearch={gifSearch}
                onSelectGif={(url) => {
                  onSend(url, replyTo?.id)
                  if (replyTo) onCancelReply()
                }}
                disabled={disabled}
              />
              <StickerPicker
                onSelectSticker={(token) => {
                  onSend(token, replyTo?.id)
                  if (replyTo) onCancelReply()
                }}
                disabled={disabled}
              />
              <EmojiPicker onSelectEmoji={handleInsertEmoji} disabled={disabled} />

              {canSend && (
                <button
                  type="button"
                  onClick={handleSend}
                  className="shrink-0 size-8 rounded-[9px] flex items-center justify-center bg-el-send hover:brightness-110 text-white transition-[filter] cursor-pointer ml-1"
                  title={t('chat.send')}
                  aria-label={t('chat.send')}
                >
                  <SendHorizontal size={16} />
                </button>
              )}
            </div>
          </div>
        </div>
      ) : (
        <div
          className={`theme-frame relative flex items-start gap-2.5 min-h-[66px] rounded-[18px] px-3.5 py-4 bg-bg-field border border-bg-surface focus-within:border-brand transition-colors ${
            replyTo || pendingFiles.length > 0 ? 'rounded-t-none' : ''
          }`}
        >
          {/* + attachment key */}
          <button
            type="button"
            onClick={() => fileInputRef.current?.click()}
            disabled={disabled}
            className={COMPOSER_KEY}
            title={t('chat.attach')}
            aria-label={t('chat.attach')}
          >
            <Plus size={16} strokeWidth={2.6} />
          </button>

          <textarea
            ref={textareaRef}
            rows={1}
            className="flex-1 min-w-0 bg-transparent resize-none outline-none text-sm leading-5 py-1.5 placeholder-text-muted text-text-primary"
            style={{ maxHeight: '200px' }}
            placeholder={
              disabled
                ? (disabledReason ?? t('chat.noPermission'))
                : (placeholder ?? t('chat.placeholderChannel', { channel: channelName }))
            }
            value={content}
            onChange={handleChange}
            onKeyDown={handleKeyDown}
            onPaste={handlePaste}
            onBlur={onStopTyping}
            disabled={disabled}
            maxLength={MAX_LENGTH + 1}
            enterKeyHint="send"
            aria-label={t('chat.inputAria')}
            data-composer
          />

          {/* Character counter when near limit */}
          {content.length > MAX_LENGTH - 200 && (
            <span
              className="text-xs shrink-0 h-8 flex items-center"
              style={{ color: overLimit ? '#F04747' : '#858B98' }}
            >
              {MAX_LENGTH - content.length}
            </span>
          )}

          {/* Slow mode is on: the wait applies after each message (owners and moderators excepted). */}
          {slowmodeSeconds > 0 && (
            <span
              className="flex h-8 shrink-0 items-center gap-1 text-[11px] font-bold text-text-muted"
              title={t('chat.slowmodeOn', { time: slowmodeLabel(slowmodeSeconds) })}
              data-testid="composer-slowmode"
            >
              <Timer size={14} />
              {slowmodeLabel(slowmodeSeconds)}
            </span>
          )}

          {/* Right utility buttons inside input */}
          <div className="flex items-center gap-1.5 shrink-0">
            <button
              type="button"
              onClick={() => openCreatePoll()}
              disabled={disabled}
              className={COMPOSER_KEY}
              title={`${t('chat.createPoll')} ($)`}
              aria-label={t('chat.createPoll')}
            >
              <Vote size={17} />
            </button>
            <GifPicker
              open={gifOpen}
              onOpenChange={(o) => {
                setGifOpen(o)
                if (!o) setGifSearch('')
              }}
              initialSearch={gifSearch}
              onSelectGif={(url) => {
                onSend(url, replyTo?.id)
                if (replyTo) onCancelReply()
              }}
              disabled={disabled}
            />
            <StickerPicker
              onSelectSticker={(token) => {
                onSend(token, replyTo?.id)
                if (replyTo) onCancelReply()
              }}
              disabled={disabled}
            />
            <EmojiPicker onSelectEmoji={handleInsertEmoji} disabled={disabled} />
          </div>
        </div>
      )}
    </div>
  )
}
