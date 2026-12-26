import { useState } from 'react'

const LENGTH = 6

/**
 * A six-digit code in six boxes, the way people expect it. One real, transparent input
 * sits over the boxes, so typing, pasting, backspace and the phone's "code from SMS / mail"
 * suggestion all work as in any field (the boxes only show what it holds). The box where
 * the next digit goes is lit.
 */
export function CodeBoxes({
  id,
  value,
  onChange,
  invalid = false,
}: {
  id: string
  value: string
  /** Gets the raw text; the caller keeps only what is allowed. */
  onChange: (raw: string) => void
  invalid?: boolean
}) {
  const [focused, setFocused] = useState(false)
  const active = focused ? Math.min(value.length, LENGTH - 1) : -1

  // Typing always happens at the end: no cursor to lose when a box is clicked.
  const toEnd = (el: HTMLInputElement) => el.setSelectionRange(el.value.length, el.value.length)

  return (
    <div className="relative">
      <div aria-hidden="true" className="flex gap-2 sm:gap-2.5">
        {Array.from({ length: LENGTH }, (_, i) => {
          const lit = i === active
          return (
            <div
              key={i}
              className={`flex h-14 min-w-0 flex-1 items-center justify-center rounded-xl border bg-bg-column font-mono text-2xl font-semibold text-text-primary transition-colors ${
                invalid ? 'border-danger' : lit ? 'border-brand' : 'border-border'
              }`}
              style={lit && !invalid ? { boxShadow: '0 0 0 3px rgba(118,103,245,0.28)' } : undefined}
            >
              {value[i] ?? (lit ? <span className="h-6 w-0.5 rounded bg-brand" /> : null)}
            </div>
          )
        })}
      </div>
      <input
        id={id}
        type="text"
        value={value}
        onChange={(e) => onChange(e.target.value)}
        onFocus={(e) => {
          setFocused(true)
          toEnd(e.currentTarget)
        }}
        onBlur={() => setFocused(false)}
        onClick={(e) => toEnd(e.currentTarget)}
        inputMode="numeric"
        autoComplete="one-time-code"
        maxLength={LENGTH}
        required
        autoFocus
        spellCheck={false}
        className="absolute inset-0 h-full w-full cursor-text opacity-0"
      />
    </div>
  )
}
