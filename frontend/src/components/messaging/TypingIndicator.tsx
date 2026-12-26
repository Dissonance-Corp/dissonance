/**
 * TypingIndicator — shows who is currently typing in the channel.
 *
 * The row takes no height, so the message list runs right down to the composer. While
 * someone types, a strip fades in over the bottom edge of the list: a gradient from
 * clear to the page colour, so the last lines melt into it instead of being cut.
 */

import { useState } from 'react'
import type { TypingUser } from '@/stores/messagingStore'
import { useTranslation } from 'react-i18next'

interface Props {
  users: TypingUser[]
}

export function TypingIndicator({ users }: Props) {
  const { t } = useTranslation()
  const names =
    users.length === 0
      ? null
      : users.length === 1
        ? t('chat.typing.one', { name: users[0].displayName })
        : users.length === 2
          ? t('chat.typing.two', { a: users[0].displayName, b: users[1].displayName })
          : t('chat.typing.many')

  // Keep the last text while the strip fades out.
  const [shown, setShown] = useState(names)
  if (names && names !== shown) setShown(names)

  return (
    <div className="relative h-0 shrink-0 z-10" aria-live="polite" data-testid="typing-indicator">
      {shown && (
        <div
          className={`typing-fade pointer-events-none absolute bottom-0 inset-x-0 h-9 px-4 pb-1.5 flex items-end gap-1.5 min-w-0 transition-opacity duration-300 ${
            names ? 'opacity-100' : 'opacity-0'
          }`}
        >
          <span className="flex gap-0.5 items-end shrink-0 mb-1">
            {[0, 1, 2].map((i) => (
              <span
                key={i}
                className="block w-1 h-1 rounded-full animate-bounce"
                style={{
                  background: 'var(--color-text-muted)',
                  animationDelay: `${i * 0.15}s`,
                }}
              />
            ))}
          </span>
          <span className="text-xs truncate" style={{ color: 'var(--color-text-muted)' }}>
            {shown}
          </span>
        </div>
      )}
    </div>
  )
}
