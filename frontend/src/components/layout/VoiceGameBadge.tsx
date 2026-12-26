import { useLayoutEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { Clock, History, MapPin } from 'lucide-react'
import { WowForeverIcon } from '@/components/wow/WowIcons'
import { useWowAccent } from '@/hooks/useWowAccent'
import { gameColor, gameIconUrl, steamHeaderUrl } from '@/lib/gameActivity'
import { formatPlayTime, formatUpdatedAgo, isWowGame, wowClassStyle, type PresenceGame } from '@/lib/wowCharacter'
import { useTranslation } from 'react-i18next'

/** Square tile with the game's initial, in the game's colour (when there is no icon for the game). */
function GameTile({ game, size, radius }: { game: string; size: number; radius: number }) {
  const color = gameColor(game)
  return (
    <span
      aria-hidden
      className="flex shrink-0 items-center justify-center font-black text-white leading-none"
      style={{
        width: size,
        height: size,
        borderRadius: radius,
        fontSize: Math.round(size * 0.5),
        background: `radial-gradient(circle at 35% 30%, color-mix(in srgb, ${color} 75%, white), ${color} 55%, color-mix(in srgb, ${color} 35%, black))`,
        boxShadow: `inset 0 0 0 ${size > 24 ? 2 : 1}px color-mix(in srgb, ${color} 60%, white)`,
        textShadow: '0 1px 2px rgba(0,0,0,.45)',
      }}
    >
      {game.trim()[0]?.toUpperCase() ?? '?'}
    </span>
  )
}

/**
 * The game's icon: the WoW: Forever icon for WoW; for other games the icon the player's desktop
 * app sent (`iconUrl`), or a tile with the initial when there is none or it fails to load.
 */
export function GameIcon({
  game,
  size,
  radius,
  iconUrl,
}: {
  game: string
  size: number
  radius: number
  iconUrl?: string
}) {
  const [failed, setFailed] = useState<string | null>(null)
  if (isWowGame(game)) return <WowForeverIcon size={size} />
  if (iconUrl && failed !== iconUrl) {
    return (
      <img
        src={iconUrl}
        alt=""
        aria-hidden
        draggable={false}
        onError={() => setFailed(iconUrl)}
        className="shrink-0 object-contain"
        style={{ width: size, height: size, borderRadius: radius }}
        data-testid="game-icon-image"
      />
    )
  }
  return <GameTile game={game} size={size} radius={radius} />
}

/** The icon `userId` has for `game`, when their app sent one. */
function iconUrlOf(game: PresenceGame, userId?: string) {
  return game.icon && userId ? gameIconUrl(userId, game.game) : undefined
}

/**
 * Next to a name in the voice list: the game's icon (the WoW: Forever icon for WoW, a tile with
 * the initial for other games). Hovering or focusing it opens the game card.
 */
export function VoiceGameBadge({ game, userId }: { game: PresenceGame; userId?: string }) {
  const { t } = useTranslation()
  const [anchor, setAnchor] = useState<{ top: number; left: number } | null>(null)
  const style = isWowGame(game.game) ? wowClassStyle(game.classFile) : null
  const label = style ? `${game.game}: ${game.name ?? style.label}` : t('game.playing', { game: game.game })

  function show(e: React.SyntheticEvent<HTMLElement>) {
    // Opened beside the whole row, so it never covers what follows the icon (AO VIVO, mute...).
    const icon = e.currentTarget.getBoundingClientRect()
    const row = (e.currentTarget.closest('.group') ?? e.currentTarget).getBoundingClientRect()
    setAnchor({ top: icon.top + icon.height / 2, left: Math.max(row.right, icon.right) + 12 })
  }

  return (
    <span
      className="flex shrink-0 rounded-[5px] outline-none focus-visible:ring-2 focus-visible:ring-brand"
      aria-label={label}
      tabIndex={0}
      onMouseEnter={show}
      onMouseLeave={() => setAnchor(null)}
      onFocus={show}
      onBlur={() => setAnchor(null)}
      data-testid="voice-game-badge"
    >
      <GameIcon game={game.game} size={18} radius={5} iconUrl={iconUrlOf(game, userId)} />
      {anchor && <GameCard game={game} userId={userId} anchor={anchor} />}
    </span>
  )
}

/**
 * The pop-up card: what is being played and, for WoW, the character, its level, class, race and
 * map. A Steam game shows its Steam cover on top.
 */
function GameCard({
  game,
  userId,
  anchor,
}: {
  game: PresenceGame
  userId?: string
  anchor: { top: number; left: number }
}) {
  const { t } = useTranslation()
  const [coverFailed, setCoverFailed] = useState(false)
  const cover = game.steamAppId && !coverFailed ? steamHeaderUrl(game.steamAppId) : null
  // Centred on the icon, but always whole on screen (with the cover it is taller).
  const cardRef = useRef<HTMLDivElement>(null)
  const [top, setTop] = useState(anchor.top)
  useLayoutEffect(() => {
    const height = cardRef.current?.offsetHeight ?? 0
    const margin = 8
    const max = window.innerHeight - margin - height / 2
    setTop(Math.max(margin + height / 2, Math.min(anchor.top, max)))
  }, [anchor.top, cover])
  const wowAccent = useWowAccent()
  const color = isWowGame(game.game) ? wowAccent : gameColor(game.game)
  const style = isWowGame(game.game) ? wowClassStyle(game.classFile) : null
  const playTime = formatPlayTime(game.since)
  // Level and map are from the game's last save (/reload or logout), not live.
  const updated = isWowGame(game.game) ? formatUpdatedAgo(game.updatedAt) : null
  const classAndRace = [style?.label, game.race].filter(Boolean).join(' ')
  const subtitle = [typeof game.level === 'number' ? t('game.level', { n: game.level }) : null, classAndRace || null]
    .filter(Boolean)
    .join(' · ')

  return createPortal(
    <div
      ref={cardRef}
      role="tooltip"
      style={{ top, left: anchor.left }}
      className="fixed z-[100] w-[280px] -translate-y-1/2 overflow-hidden rounded-[14px] border border-bg-surface bg-bg-column text-text-primary shadow-[0_16px_40px_rgba(0,0,0,0.55)] pointer-events-none"
      data-testid="game-card"
      data-floating-card
    >
      {cover && (
        <div className="relative aspect-[460/215] w-full overflow-hidden bg-bg-primary" data-testid="game-card-cover">
          <img
            src={cover}
            alt=""
            aria-hidden
            draggable={false}
            onError={() => setCoverFailed(true)}
            className="absolute inset-0 h-full w-full object-cover"
          />
          {/* Fades into the card, so the title below reads as part of the picture. */}
          <div className="absolute inset-x-0 bottom-0 h-1/2 bg-gradient-to-b from-transparent to-bg-column" />
        </div>
      )}
      <div
        className="relative px-3 pt-3.5 pb-3"
        // The game's colour glows in the corner; under a cover the picture already does that.
        style={
          cover
            ? undefined
            : { background: `radial-gradient(120% 90% at 100% 0%, color-mix(in srgb, ${color} 25%, transparent), transparent 60%)` }
        }
      >
        <div className="absolute top-3 right-3">
          <GameIcon game={game.game} size={36} radius={10} iconUrl={iconUrlOf(game, userId)} />
        </div>
        <p className="pr-12 text-[10px] font-extrabold uppercase tracking-[0.08em] truncate" style={{ color }}>
          {t('game.playing', { game: game.game })}
        </p>
        <p className="mt-1.5 pr-12 text-xl font-black truncate">{game.name ?? game.game}</p>
        {subtitle && <p className="mt-0.5 text-xs text-text-secondary truncate">{subtitle}</p>}
      </div>
      {(game.zone || playTime) && (
        <div className="flex flex-wrap gap-1.5 px-3 pb-3">
          {game.zone && (
            <span className="flex h-7 min-w-0 items-center gap-1.5 rounded-lg border border-line bg-bg-primary px-2.5 text-[11.5px] font-bold">
              <MapPin size={13} className="shrink-0 text-brand" aria-hidden />
              <span className="truncate">{game.zone}</span>
            </span>
          )}
          {playTime && (
            <span className="flex h-7 items-center gap-1.5 rounded-lg border border-line bg-bg-primary px-2.5 text-[11.5px] font-bold">
              <Clock size={13} className="shrink-0 text-text-muted" aria-hidden />
              {playTime}
            </span>
          )}
        </div>
      )}
      {updated && (
        <p
          className="flex items-start gap-1.5 border-t border-line px-3 py-2 text-[10.5px] leading-snug text-text-muted"
          data-testid="game-card-updated"
        >
          <History size={12} className="mt-px shrink-0" aria-hidden />
          <span className="min-w-0">
            <span className="font-bold text-text-secondary">{updated}</span> · {t('wow.updatedHint')}
          </span>
        </p>
      )}
    </div>,
    document.body
  )
}
