/**
 * FormattedMessage — Discord-style formatting: code blocks, headings, quotes and lists
 * (lib/markdown.ts, rules shared with the native client), and inline bold, italics,
 * strikethrough, code, spoilers, links and mentions.
 */

import { useTranslation } from 'react-i18next'
import i18n from '@/i18n'
import { Emoji, EmojiText } from '@/components/ui/Emoji'
import { CUSTOM_EMOJI, emojiOnlyCount, JUMBO_MAX } from '@/lib/emoji'
import { createContext, Fragment, useContext, useState } from 'react'
import { parseBlocks, spoilerParts, type Block } from '@/lib/markdown'
import { highlight } from '@/lib/highlight'
import { Copy, Check, Star } from 'lucide-react'
import { gifErrorMessage, useAddFavoriteGif, useGifFavorites, useRemoveFavoriteGif } from '@/hooks/useGifs'
import { toast } from '@/stores/toastStore'
import { STICKER_SIZE, stickerOf, stickerUrl } from '@/lib/sticker'
import { useStickerInfo } from '@/hooks/useStickers'
import { mentionedUserId } from '@/lib/mentions'
import { useParams } from 'react-router-dom'
import { QueryClientContext } from '@tanstack/react-query'
import type { ServerDetail } from '@/hooks/useServers'
import { useProfileModalStore } from '@/stores/profileModalStore'

/**
 * A message's image links as the server shows them (`images`, `LinkPreviews.image_links`): the
 * link as written → the address on this server it is fetched through. Readers never fetch a
 * picture from the site of whoever posted it, which would give that site their address.
 */
const ImageLinks = createContext<Record<string, string> | undefined>(undefined)

/** The GIF providers' hosts (GIPHY, KLIPY): shown directly, as the GIF picker loads them. */
function gifHost(href: string): boolean {
  try {
    const host = new URL(href).hostname.toLowerCase()
    return ['giphy.com', 'klipy.com'].some((d) => host === d || host.endsWith(`.${d}`))
  } catch {
    return false
  }
}

interface Props {
  content: string
  /** The message's `images` (see `ImageLinks`). Without it, only GIF providers' pictures show. */
  images?: Record<string, string>
  /** Member names (longest first) so mentions with spaces are highlighted whole. */
  mentionNames?: string[]
  /** Shown right after the text, on its last line ("(edited)" on a grouped message). */
  suffix?: React.ReactNode
}

function CodeBlock({ code, language }: { code: string; language?: string }) {
  const { t } = useTranslation()
  const [copied, setCopied] = useState(false)

  async function handleCopy() {
    await navigator.clipboard.writeText(code)
    setCopied(true)
    setTimeout(() => setCopied(false), 2000)
  }

  return (
    <div className="my-1.5 rounded-md overflow-hidden bg-bg-primary border border-bg-surface font-mono text-xs max-w-2xl select-text">
      <div className="flex items-center justify-between px-3 py-1 bg-bg-rail text-text-muted text-[11px] border-b border-bg-surface">
        <span>{language ? language.toUpperCase() : 'CODE'}</span>
        <button
          type="button"
          onClick={handleCopy}
          className="flex items-center gap-1 hover:text-white transition-colors cursor-pointer"
          title={t('msg.copyCode')}
        >
          {copied ? <Check size={12} className="text-green-400" /> : <Copy size={12} />}
          <span>{t(copied ? 'invite.copiedShort' : 'common.copy')}</span>
        </button>
      </div>
      <pre className="p-3 overflow-x-auto text-text-normal leading-relaxed">
        {/* Keywords, strings, comments and numbers coloured (lib/highlight.ts, index.css .hl-*). */}
        <code>
          {highlight(code, language ?? '').map(([kind, text], i) =>
            kind === 't' ? text : <span key={i} className={`hl-${kind}`}>{text}</span>
          )}
        </code>
      </pre>
    </div>
  )
}

/**
 * A mention in a message. A left click on a member's (`@name`, the server's display name or
 * username) opens their profile. Who it is is looked up on the click, in the server's cached
 * detail; `@everyone`, `@here` and names nobody has do nothing.
 */
function Mention({ text }: { text: string }) {
  const { serverId } = useParams<{ serverId?: string }>()
  const queryClient = useContext(QueryClientContext)
  const openProfile = useProfileModalStore((s) => s.openProfile)
  // The box is trimmed to the caps (where the browser can), so the font's tall ascent no longer
  // pushes the name down; one more pixel below sits capitals and lower case both near the middle.
  const className =
    'inline-block leading-none px-1.5 pt-0.5 pb-[3px] [text-box:trim-both_cap_alphabetic] supports-[text-box:trim-both_cap_alphabetic]:pt-1 supports-[text-box:trim-both_cap_alphabetic]:pb-[5px] rounded bg-brand/20 text-text-brand hover:bg-brand hover:text-white font-medium select-all cursor-pointer transition-colors'
  const special = /^@(everyone|here)$/i.test(text)
  if (special) return <span className={className}>{text}</span>
  function open() {
    const server = serverId ? queryClient?.getQueryData<ServerDetail>(['server', serverId]) : undefined
    const userId = mentionedUserId(server?.members ?? [], text.slice(1))
    if (userId) openProfile(userId)
  }
  return (
    <span
      role="button"
      tabIndex={0}
      data-testid="mention"
      className={className}
      onClick={(e) => {
        e.stopPropagation()
        open()
      }}
      onKeyDown={(e) => {
        if (e.key === 'Enter' || e.key === ' ') {
          e.preventDefault()
          open()
        }
      }}
    >
      {text}
    </span>
  )
}

const escapeRegex = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')

function renderInlineMarkdown(
  text: string,
  mentionNames: string[] = [],
  emojiSize?: string,
  hideGifLink = false
): React.ReactNode[] {
  // Plain text with its emoji drawn as Twemoji (not inside code or links).
  const plain = (t: string, key: string | number) => <EmojiText key={key} text={t} size={emojiSize} />
  // Known member names come first (longest first), so "@antonio wagner Sousa" is one mention
  // instead of stopping at the first space. The lookahead keeps "@ana" from matching "@anabela".
  const nameMentions = mentionNames
    .map((name) => `@${escapeRegex(name)}(?![a-zA-Z0-9_\\-\\u00C0-\\u017F])`)
    .join('|')
  // Regex to split by bold (**text**), strikethrough (~~text~~), italics (*text* or _text_), inline code (`code`), URL, or mentions (@user, #channel)
  // Custom emoji come first: an `_` in their names must not start italics.
  const tokenRegex = new RegExp(
    `(${CUSTOM_EMOJI})|` +
    String.raw`(https?:\/\/[^\s]+|www\.[^\s]+)|(${'```'}[\s\S]*?${'```'})|(${'`'}[^${'`'}]+${'`'})|(\*\*[^*]+\*\*)|(~~[^~]+~~)|(\*[^*]+\*)|((?<!\\)_[^_]+_)|(@everyone|@here|` +
      (nameMentions ? `${nameMentions}|` : '') +
      String.raw`@[a-zA-Z0-9_\-\u00C0-\u017F]+)|(#[a-zA-Z0-9_\-]+)`,
    'g'
  )

  const parts: React.ReactNode[] = []
  let lastIndex = 0
  let match: RegExpExecArray | null

  while ((match = tokenRegex.exec(text)) !== null) {
    if (match.index > lastIndex) {
      parts.push(plain(text.substring(lastIndex, match.index), `t${lastIndex}`))
    }

    const matched = match[0]

    if (match[1]) {
      parts.push(<Emoji key={match.index} emoji={matched} size={emojiSize} />)
    } else if (matched.startsWith('http://') || matched.startsWith('https://') || matched.startsWith('www.')) {
      let cleanUrl = matched
      let trailingPunct = ''
      const punctMatch = cleanUrl.match(/[.,!?:;)]+$/)
      if (punctMatch) {
        trailingPunct = punctMatch[0]
        cleanUrl = cleanUrl.slice(0, -trailingPunct.length)
      }

      const href = cleanUrl.startsWith('www.') ? `https://${cleanUrl}` : cleanUrl
      const isImageOrGif =
        /\.(gif|jpe?g|png|webp)($|\?)/i.test(cleanUrl) ||
        cleanUrl.includes('giphy.com/media') ||
        cleanUrl.includes('tenor.com')

      const isGif = /\.gif($|\?)/i.test(cleanUrl) || cleanUrl.includes('giphy.com/media')

      // The link stays in the line's flow; its preview goes below as a block.
      // (Both in one inline-block made a caption + GIF wrap oddly.)
      // A message that is only a GIF shows just the GIF, without its link.
      const showLink = !(hideGifLink && isGif)
      parts.push(
        <span key={match.index}>
          {showLink && (
            <a
              href={href}
              target="_blank"
              rel="noopener noreferrer"
              className="text-text-link hover:underline break-all"
            >
              {cleanUrl}
            </a>
          )}
          {showLink && trailingPunct}
          {isImageOrGif && <LinkedImage written={cleanUrl} href={href} isGif={isGif} linkShown={showLink} />}
        </span>
      )
    } else if (matched.startsWith('`') && matched.endsWith('`') && matched.length > 2) {
      parts.push(
        <code
          key={match.index}
          className="px-1.5 py-0.5 rounded bg-bg-primary text-text-normal font-mono text-xs border border-bg-surface"
        >
          {matched.slice(1, -1)}
        </code>
      )
    } else if (matched.startsWith('**') && matched.endsWith('**')) {
      parts.push(
        <strong key={match.index} className="font-bold text-white">
          <EmojiText text={matched.slice(2, -2)} size={emojiSize} />
        </strong>
      )
    } else if (matched.startsWith('~~') && matched.endsWith('~~')) {
      parts.push(
        <s key={match.index} className="line-through text-text-muted">
          <EmojiText text={matched.slice(2, -2)} size={emojiSize} />
        </s>
      )
    } else if (
      (matched.startsWith('*') && matched.endsWith('*')) ||
      (matched.startsWith('_') && matched.endsWith('_'))
    ) {
      parts.push(
        <em key={match.index} className="italic text-text-normal">
          <EmojiText text={matched.slice(1, -1)} size={emojiSize} />
        </em>
      )
    } else if (matched === '@everyone' || matched === '@here') {
      parts.push(
        <span
          key={match.index}
          className="px-1.5 py-0.5 rounded bg-warning/20 text-text-warning font-semibold select-all cursor-pointer hover:bg-warning/30 transition-colors"
        >
          {matched}
        </span>
      )
    } else if (matched.startsWith('@')) {
      parts.push(<Mention key={match.index} text={matched} />)
    } else if (matched.startsWith('#')) {
      parts.push(
        <span
          key={match.index}
          className="px-1.5 py-0.5 rounded bg-bg-active text-text-normal hover:bg-bg-hover font-medium cursor-pointer transition-colors inline-flex items-center gap-0.5"
        >
          {matched}
        </span>
      )
    } else {
      parts.push(plain(matched, match.index))
    }

    lastIndex = match.index + matched.length
  }

  if (lastIndex < text.length) {
    parts.push(plain(text.substring(lastIndex), `t${lastIndex}`))
  }

  return parts
}

/** Inline formatting with `||spoilers||`: hidden until clicked. */
function renderRich(text: string, mentionNames: string[], emojiSize?: string, hideGifLink = false): React.ReactNode[] {
  return spoilerParts(text).map((part, i) =>
    typeof part === 'string' ? (
      <Fragment key={i}>{renderInlineMarkdown(part, mentionNames, emojiSize, hideGifLink)}</Fragment>
    ) : (
      <Spoiler key={i}>{renderInlineMarkdown(part.spoiler, mentionNames, emojiSize)}</Spoiler>
    )
  )
}

function Spoiler({ children }: { children: React.ReactNode }) {
  const { t } = useTranslation()
  const [shown, setShown] = useState(false)
  if (shown) return <span className="rounded bg-bg-surface/60 px-0.5">{children}</span>
  return (
    <span
      role="button"
      tabIndex={0}
      aria-label={t('chat.spoiler')}
      title={t('chat.spoiler')}
      onClick={(e) => {
        e.stopPropagation()
        setShown(true)
      }}
      onKeyDown={(e) => {
        if (e.key === 'Enter' || e.key === ' ') {
          e.preventDefault()
          setShown(true)
        }
      }}
      className="cursor-pointer select-none rounded bg-bg-rail px-0.5 text-transparent hover:bg-bg-active [&_*]:invisible"
      data-testid="spoiler"
    >
      {children}
    </span>
  )
}

function BlockView({ block, mentionNames, emojiSize, onlyLink }: { block: Block; mentionNames: string[]; emojiSize?: string; onlyLink: boolean }) {
  switch (block.kind) {
    case 'code':
      return <CodeBlock code={block.text} language={block.language} />
    case 'heading': {
      const size = block.level === 1 ? 'text-2xl font-extrabold' : block.level === 2 ? 'text-xl font-extrabold' : 'text-base font-bold'
      return <div className={`${size} leading-snug text-text-primary my-1`} role="heading" aria-level={block.level}>{renderRich(block.text, mentionNames)}</div>
    }
    case 'quote':
      return (
        <div className="my-0.5 flex gap-2.5" data-testid="quote">
          <span className="w-1 shrink-0 rounded-full bg-border" aria-hidden="true" />
          <div className="min-w-0 whitespace-pre-wrap">{renderRich(block.text, mentionNames, emojiSize)}</div>
        </div>
      )
    case 'list': {
      const items = block.items.map((item, i) => (
        <li key={i} className="pl-0.5">{renderRich(item, mentionNames, emojiSize)}</li>
      ))
      return block.ordered ? (
        <ol start={block.start} className="my-0.5 list-decimal pl-6">{items}</ol>
      ) : (
        <ul className="my-0.5 list-disc pl-6">{items}</ul>
      )
    }
    case 'text':
      // Inline, so "(edited)" can sit on the last line of a plain message.
      return <span className="whitespace-pre-wrap">{renderRich(block.text, mentionNames, emojiSize, onlyLink)}</span>
  }
}

export function FormattedMessage({ content, mentionNames = [], suffix, images }: Props) {
  // A sticker is the whole message: shown big, on its own.
  const sticker = stickerOf(content)
  if (sticker) return <StickerMessage id={sticker} />
  // Only emoji (up to 27, like Discord): big.
  const emojiSize = (emojiOnlyCount(content) ?? Infinity) <= JUMBO_MAX ? '3rem' : undefined
  // The message is nothing but one link: a GIF then shows without its URL.
  const onlyLink = /^(https?:\/\/|www\.)\S+$/.test(content.trim())
  const blocks = parseBlocks(content).map((block, i) => (
    <BlockView key={i} block={block} mentionNames={mentionNames} emojiSize={emojiSize} onlyLink={onlyLink} />
  ))

  return (
    <div className="text-sm break-words leading-relaxed" style={{ color: 'var(--color-text-primary)' }}>
      <ImageLinks.Provider value={images}>{blocks}</ImageLinks.Provider>
      {suffix}
    </div>
  )
}

/** A GIF in a message: the star keeps it in the picker's favorites (synced). */
/**
 * The picture of an image link: from a GIF provider directly, otherwise through this server
 * (`ImageLinks`). With neither (an encrypted message, whose text the server doesn't have), only
 * the link, so nothing is fetched from that site.
 */
function LinkedImage({ written, href, isGif, linkShown }: { written: string; href: string; isGif: boolean; linkShown: boolean }) {
  const images = useContext(ImageLinks)
  const src = gifHost(href) ? href : images?.[written]
  if (!src) {
    return linkShown ? null : (
      <a href={href} target="_blank" rel="noopener noreferrer" className="text-text-link hover:underline break-all">
        {written}
      </a>
    )
  }
  return (
    <span
      className={`group/gif relative block w-fit rounded-lg overflow-hidden max-w-sm max-h-80 border border-bg-surface bg-bg-primary ${linkShown ? 'mt-1.5' : ''}`}
    >
      <img src={src} alt={i18n.t('chat.mediaAlt')} className="block max-w-full max-h-80 h-auto object-contain rounded" loading="lazy" />
      {isGif ? <GifStar url={href} /> : null}
    </span>
  )
}

function GifStar({ url }: { url: string }) {
  const { t } = useTranslation()
  const { data: favorites } = useGifFavorites()
  const add = useAddFavoriteGif()
  const remove = useRemoveFavoriteGif()
  const id = favorites?.find((f) => f.url === url)?.id
  return (
    <button
      type="button"
      onClick={(e) => {
        e.stopPropagation()
        const done = id ? remove.mutateAsync(id) : add.mutateAsync({ url, preview: url, width: null, height: null, title: '' })
        done
          .then(() => !id && toast.success(t('gif.saved')))
          .catch((err) => toast.error(t('gif.favFailed'), gifErrorMessage(err)))
      }}
      title={t(id ? 'gif.unfavorite' : 'msg.saveGifTip')}
      aria-label={t(id ? 'gif.unfavorite' : 'msg.saveGifTip')}
      aria-pressed={!!id}
      className="absolute right-1.5 top-1.5 flex size-8 items-center justify-center rounded-md bg-black/60 opacity-0 transition-opacity hover:bg-black/80 group-hover/gif:opacity-100 focus:opacity-100 cursor-pointer"
    >
      <Star size={15} className={id ? 'fill-text-warning text-text-warning' : 'text-white'} />
    </button>
  )
}

/** A sticker sent as a message: big, its name on hover; a note when removed. */
function StickerMessage({ id }: { id: string }) {
  const { t } = useTranslation()
  const { data: info } = useStickerInfo(id)
  const [broken, setBroken] = useState(false)
  if (broken) {
    return (
      <span className="inline-flex items-center rounded-lg border border-dashed border-border px-3 py-2 text-xs text-text-muted">
        {t('sticker.removed')}
      </span>
    )
  }
  const label = info ? (info.description ? `${info.name} — ${info.description}` : info.name) : t('sticker.one')
  return (
    <img
      src={stickerUrl(id)}
      alt={label}
      title={label}
      width={STICKER_SIZE}
      height={STICKER_SIZE}
      loading="lazy"
      onError={() => setBroken(true)}
      className="block object-contain"
      style={{ width: STICKER_SIZE, height: STICKER_SIZE }}
    />
  )
}
