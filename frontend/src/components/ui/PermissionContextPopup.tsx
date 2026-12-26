import React, { useEffect } from 'react'
import { useTranslation } from 'react-i18next'
import * as Popover from '@radix-ui/react-popover'
import { Sparkles, X } from 'lucide-react'
import { useFeatureNotice } from '@/hooks/usePermissions'
import type { FeatureKey } from '@/stores/permissionStore'

interface PermissionContextPopupProps {
  serverId: string | null | undefined
  featureKey: FeatureKey
  children: React.ReactNode
  side?: 'top' | 'right' | 'bottom' | 'left'
  align?: 'start' | 'center' | 'end'
  sideOffset?: number
  className?: string
}

const AUTO_DISMISS_MS = 6000

export function PermissionContextPopup({
  serverId,
  featureKey,
  children,
  side = 'top',
  align = 'center',
  sideOffset = 8,
  className = '',
}: PermissionContextPopupProps) {
  const { t } = useTranslation()
  const { notice, dismiss } = useFeatureNotice(serverId, featureKey)
  const isOpen = Boolean(notice)

  useEffect(() => {
    if (!isOpen) return
    const timer = setTimeout(() => {
      dismiss()
    }, AUTO_DISMISS_MS)
    return () => clearTimeout(timer)
  }, [isOpen, dismiss])

  return (
    <Popover.Root open={isOpen}>
      <Popover.Anchor asChild>
        <div className={`relative ${className || 'inline-flex'} ${isOpen ? 'ring-2 ring-brand ring-offset-2 ring-offset-bg-column rounded-xl animate-pulse' : ''}`}>
          {children}
        </div>
      </Popover.Anchor>

      {isOpen && notice && (
        <Popover.Portal>
          <Popover.Content
            side={side}
            align={align}
            sideOffset={sideOffset}
            className="z-50 w-72 rounded-xl border border-brand/40 bg-bg-column/95 backdrop-blur-md p-3.5 shadow-2xl animate-in fade-in zoom-in-95 duration-200 select-none"
            onOpenAutoFocus={(e) => e.preventDefault()}
            onInteractOutside={(e) => {
              e.preventDefault()
              dismiss()
            }}
          >
            <div className="flex items-start gap-2.5">
              <div className="flex size-7 shrink-0 items-center justify-center rounded-lg bg-brand/20 text-brand mt-0.5">
                <Sparkles size={16} />
              </div>
              <div className="flex-1 min-w-0">
                <div className="flex items-center justify-between gap-1">
                  <span className="text-[11px] font-bold uppercase tracking-wider text-brand">
                    {t('permissionNotice.unlocked')}
                  </span>
                  <button
                    onClick={dismiss}
                    className="text-text-muted hover:text-text-primary rounded p-0.5 cursor-pointer transition-colors"
                    title={t('permissionNotice.dismiss')}
                    aria-label={t('permissionNotice.dismiss')}
                  >
                    <X size={14} />
                  </button>
                </div>
                <h4 className="text-xs font-bold text-text-primary mt-0.5">
                  {t(notice.titleKey)}
                </h4>
                <p className="text-[11px] text-text-muted mt-1 leading-relaxed">
                  {t(notice.hintKey)}
                </p>
                <div className="mt-2.5 flex justify-end">
                  <button
                    type="button"
                    onClick={dismiss}
                    className="px-2.5 py-1 text-xs font-semibold rounded-md bg-brand text-white hover:bg-brand-hover active:scale-95 transition-all cursor-pointer shadow-sm"
                  >
                    {t('permissionNotice.gotIt')}
                  </button>
                </div>
              </div>
            </div>
            <Popover.Arrow className="fill-bg-column stroke-brand/40" />
          </Popover.Content>
        </Popover.Portal>
      )}
    </Popover.Root>
  )
}
