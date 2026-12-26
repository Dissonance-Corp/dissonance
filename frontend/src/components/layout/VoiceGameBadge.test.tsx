import { describe, it, expect } from 'vitest'
import { render, screen, fireEvent } from '@testing-library/react'
import { GameIcon, VoiceGameBadge } from './VoiceGameBadge'
import { gameFromMeta } from '@/lib/presenceState'

describe('game pictures', () => {
  it('reads the Steam app id and the icon flag from presence, ignoring bad values', () => {
    expect(gameFromMeta({ game: 'AION 2', steam_app_id: 3393110, icon: true })).toMatchObject({
      game: 'AION 2',
      steamAppId: 3393110,
      icon: true,
    })
    const bad = gameFromMeta({ game: 'AION 2', steam_app_id: -4, icon: 'yes' as unknown as boolean })
    expect(bad?.steamAppId).toBeUndefined()
    expect(bad?.icon).toBeUndefined()
  })

  it("shows the icon the player's app sent, and the initial when it fails to load", () => {
    render(<VoiceGameBadge game={{ game: 'AION 2', icon: true }} userId="u-1" />)
    const img = screen.getByTestId('game-icon-image') as HTMLImageElement
    expect(img.getAttribute('src')).toBe('/api/users/u-1/game-icon?game=AION%202')

    fireEvent.error(img)
    expect(screen.queryByTestId('game-icon-image')).toBeNull()
    expect(screen.getByTestId('voice-game-badge').textContent).toBe('A')
  })

  it('without an icon from the app it stays the initial, and WoW keeps its own icon', () => {
    render(<VoiceGameBadge game={{ game: 'Valheim' }} userId="u-1" />)
    expect(screen.queryByTestId('game-icon-image')).toBeNull()
    expect(screen.getByTestId('voice-game-badge').textContent).toBe('V')

    render(<GameIcon game="World of Warcraft" size={18} radius={5} iconUrl="/x.png" />)
    expect(screen.getByTestId('wow-forever-icon')).toBeTruthy()
  })

  it('the card shows the Steam cover of a Steam game, and nothing when it fails', () => {
    render(<VoiceGameBadge game={{ game: 'AION 2', steamAppId: 3393110, icon: true }} userId="u-1" />)
    fireEvent.mouseEnter(screen.getByTestId('voice-game-badge'))

    const cover = screen.getByTestId('game-card-cover')
    const img = cover.querySelector('img') as HTMLImageElement
    expect(img.getAttribute('src')).toBe('/api/steam/apps/3393110/header')
    // The card's icon is the game's icon too.
    expect(screen.getAllByTestId('game-icon-image')).toHaveLength(2)

    fireEvent.error(img)
    expect(screen.queryByTestId('game-card-cover')).toBeNull()
    expect(screen.getByTestId('game-card').textContent).toContain('AION 2')
  })

  it('a game outside Steam has no cover', () => {
    render(<VoiceGameBadge game={{ game: 'League of Legends' }} userId="u-1" />)
    fireEvent.mouseEnter(screen.getByTestId('voice-game-badge'))
    expect(screen.queryByTestId('game-card-cover')).toBeNull()
  })
})
