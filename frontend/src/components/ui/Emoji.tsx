/**
 * One emoji as its Twemoji image. The emoji's own text stays inside
 * (transparent), so selecting and copying a message keeps the real emoji;
 * the image is the background. A server's custom emoji (`<:name:id>`) is
 * its image, or `:name:` when it was deleted.
 */

import { useState, type CSSProperties } from 'react'
import { customEmojiUrl, parseCustomEmoji, splitEmoji, twemojiUrl } from '@/lib/emoji'

export function Emoji({ emoji, size = '1.375em', className = '' }: { emoji: string; size?: string; className?: string }) {
  const custom = parseCustomEmoji(emoji)
  if (custom) return <CustomEmojiImage name={custom.name} id={custom.id} size={size} className={className} />
  const style: CSSProperties = {
    width: size,
    height: size,
    backgroundImage: `url("${twemojiUrl(emoji)}")`,
  }
  return (
    <span
      role="img"
      aria-label={emoji}
      data-emoji={emoji}
      className={`inline-block align-[-0.3em] bg-contain bg-center bg-no-repeat text-transparent overflow-hidden whitespace-nowrap leading-none select-text ${className}`}
      style={style}
    >
      {emoji}
    </span>
  )
}

function CustomEmojiImage({ name, id, size, className }: { name: string; id: string; size: string; className: string }) {
  const [broken, setBroken] = useState(false)
  if (broken) return <span className="text-text-muted">:{name}:</span>
  return (
    <img
      src={customEmojiUrl(id)}
      alt={`:${name}:`}
      title={`:${name}:`}
      draggable={false}
      onError={() => setBroken(true)}
      className={`inline-block align-[-0.3em] object-contain ${className}`}
      style={{ width: size, height: size }}
    />
  )
}

/** `text` with every emoji in it drawn as [`Emoji`]. */
export function EmojiText({ text, size }: { text: string; size?: string }) {
  return (
    <>
      {splitEmoji(text).map((part, i) =>
        typeof part === 'string' ? part : <Emoji key={i} emoji={part.emoji} size={size} />
      )}
    </>
  )
}
