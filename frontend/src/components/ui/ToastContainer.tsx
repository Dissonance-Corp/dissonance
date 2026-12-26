/**
 * ToastContainer — renders global toast notifications using @radix-ui/react-toast.
 *
 * Each toast is a card of one width (a stack of them has straight edges): the kind's
 * icon on a tile tinted with the kind's color, the title over an optional description,
 * an optional key under them, and an ✕. The native app draws the same card
 * (`desktop-native/crates/dissonance/src/views/mod.rs`, `toast_card`).
 */

import * as Toast from '@radix-ui/react-toast'
import { useTranslation } from 'react-i18next'
import { CheckCircle2, AlertCircle, AlertTriangle, Info, X, type LucideIcon } from 'lucide-react'
import { useToastStore, type ToastType } from '@/stores/toastStore'

/** The icon of each kind, its color, and the tint of the tile behind it. */
const KINDS: Record<ToastType, { icon: LucideIcon; tint: string; tile: string }> = {
  success: { icon: CheckCircle2, tint: 'text-text-success', tile: 'bg-success/15' },
  error: { icon: AlertCircle, tint: 'text-danger', tile: 'bg-danger/15' },
  warning: { icon: AlertTriangle, tint: 'text-text-warning', tile: 'bg-warning/15' },
  info: { icon: Info, tint: 'text-brand', tile: 'bg-brand/15' },
}

function ToastIcon({ type }: { type: ToastType }) {
  const { icon: Icon, tint, tile } = KINDS[type] ?? KINDS.info
  return (
    <span className={`flex h-8 w-8 shrink-0 items-center justify-center rounded-lg ${tile}`}>
      <Icon size={16} className={tint} />
    </span>
  )
}

export function ToastContainer() {
  // `t` is each toast below.
  const { t: tr } = useTranslation()
  const toasts = useToastStore((s) => s.toasts)
  const removeToast = useToastStore((s) => s.removeToast)

  return (
    <Toast.Provider swipeDirection="right">
      {toasts.map((t) => (
        <Toast.Root
          key={t.id}
          duration={t.duration ?? 4000}
          onOpenChange={(open) => {
            if (!open) removeToast(t.id)
          }}
          className="flex items-start gap-3 p-3 rounded-xl shadow-2xl bg-bg-rail border border-border text-text-normal w-[360px] max-w-[calc(100vw-2rem)] duration-200 data-[state=open]:animate-in data-[state=closed]:animate-out data-[swipe=end]:animate-out data-[state=open]:fade-in-0 data-[state=closed]:fade-out-0 data-[state=open]:slide-in-from-top-2"
        >
          <ToastIcon type={t.type} />

          {/* The words center on the tile while they are no taller than it. */}
          <div className="flex min-h-8 min-w-0 flex-1 flex-col justify-center">
            <Toast.Title className="text-[13px] font-semibold text-text-primary leading-snug">
              {t.title}
            </Toast.Title>
            {t.description && (
              <Toast.Description className="text-xs text-text-muted mt-0.5 leading-snug">
                {t.description}
              </Toast.Description>
            )}
            {t.action && (
              <Toast.Action altText={t.action.label} asChild>
                <button
                  type="button"
                  onClick={() => {
                    t.action?.onClick()
                    removeToast(t.id)
                  }}
                  className="mt-2 h-7 self-start px-3 rounded-md bg-brand hover:bg-brand-hover text-white text-[11px] font-bold transition-colors cursor-pointer"
                >
                  {t.action.label}
                </button>
              </Toast.Action>
            )}
          </div>

          <Toast.Close
            onClick={() => removeToast(t.id)}
            className="mt-1.5 flex h-5 w-5 shrink-0 items-center justify-center rounded text-text-muted hover:text-text-primary hover:bg-bg-surface transition-colors cursor-pointer"
            aria-label={tr('common.close')}
          >
            <X size={14} />
          </Toast.Close>
        </Toast.Root>
      ))}

      <Toast.Viewport className="fixed top-4 right-4 flex flex-col gap-2 z-[9999] outline-none max-w-[100vw] m-0 list-none" />
    </Toast.Provider>
  )
}
