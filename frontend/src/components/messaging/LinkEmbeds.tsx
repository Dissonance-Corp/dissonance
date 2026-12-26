/**
 * LinkEmbeds — the cards the server built for a message's links (backend
 * Dissonance.LinkPreviews): site, linked title, description and image. The image comes
 * through the server's own route, so opening a message never reaches the linked site.
 * YouTube links show the thumbnail with a play mark that opens the video. The author can
 * remove the cards from their own message.
 */

import { Play, X } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import type { LinkEmbed } from '@/stores/messagingStore'

const isVideo = (url: string) => /^https?:\/\/(www\.|m\.)?(youtube\.com\/watch|youtu\.be\/)/i.test(url)

export function LinkEmbeds({ embeds, onRemove }: { embeds: LinkEmbed[]; onRemove?: () => void }) {
  const { t } = useTranslation()
  if (!embeds.length) return null
  return (
    <div className="mt-1.5 flex flex-col items-start gap-1.5" data-testid="link-embeds">
      {embeds.map((e) => (
        <div
          key={e.url}
          className="group/embed relative flex w-full max-w-[432px] overflow-hidden rounded-md border border-line bg-bg-secondary"
        >
          <span className="w-1 shrink-0 bg-border" aria-hidden="true" />
          <div className="min-w-0 flex-1 p-3">
            {e.siteName && <p className="truncate text-xs text-text-muted">{e.siteName}</p>}
            {e.title && (
              <a
                href={e.url}
                target="_blank"
                rel="noopener noreferrer"
                className="mt-0.5 block text-[15px] font-semibold leading-snug text-text-link hover:underline"
              >
                {e.title}
              </a>
            )}
            {e.description && <p className="mt-1 line-clamp-3 text-[13px] leading-snug text-text-normal">{e.description}</p>}
            {e.image && (
              <a href={e.url} target="_blank" rel="noopener noreferrer" className="relative mt-2.5 block w-fit overflow-hidden rounded-md">
                <img src={e.image} alt="" loading="lazy" className="block max-h-[300px] max-w-full object-contain" />
                {isVideo(e.url) && (
                  <span className="absolute inset-0 flex items-center justify-center" aria-hidden="true">
                    <span className="flex size-12 items-center justify-center rounded-full bg-black/70 text-white">
                      <Play size={22} className="ml-0.5 fill-current" />
                    </span>
                  </span>
                )}
              </a>
            )}
          </div>
          {onRemove && (
            <button
              type="button"
              onClick={onRemove}
              title={t('chat.removeEmbeds')}
              aria-label={t('chat.removeEmbeds')}
              className="absolute right-1.5 top-1.5 hidden size-6 items-center justify-center rounded text-text-muted hover:bg-bg-surface hover:text-text-primary group-hover/embed:flex focus:flex cursor-pointer"
            >
              <X size={14} />
            </button>
          )}
        </div>
      ))}
    </div>
  )
}
