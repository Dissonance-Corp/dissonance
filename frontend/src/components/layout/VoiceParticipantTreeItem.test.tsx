import { describe, it, expect, vi, afterEach } from 'vitest'
import { render, screen, fireEvent, act } from '@testing-library/react'
import type { Track } from 'livekit-client'
import { VoiceParticipantTreeItem, type VoiceTreeUser } from './ChannelSidebar'
import { useVoiceStore } from '@/stores/voiceStore'
import { useSoundboardActivity } from '@/lib/soundboard'

function user(overrides: Partial<VoiceTreeUser> = {}): VoiceTreeUser {
  return {
    id: 'u1',
    name: 'Ana',
    isSpeaking: false,
    isMuted: false,
    isDeafened: false,
    isScreenSharing: false,
    ...overrides,
  }
}

describe('VoiceParticipantTreeItem', () => {
  it('silenced by a moderator: its own red icon instead of the plain "muted" one', () => {
    render(
      <VoiceParticipantTreeItem user={user({ isMuted: true, isServerMuted: true })} inCall={false} onWatchLive={() => {}} />
    )
    expect(screen.getByLabelText('Silenciado por um moderador')).toBeTruthy()
    expect(screen.queryByTitle('Mutado')).toBeNull()
  })

  it('shows only the WoW Forever icon for a WoW player, before the mute icon', () => {
    render(
      <VoiceParticipantTreeItem
        user={user({ isMuted: true, game: { game: 'World of Warcraft', classFile: 'MAGE', level: 10 } })}
        inCall={false}
        onWatchLive={() => {}}
      />
    )

    const badge = screen.getByTestId('voice-game-badge')
    expect(badge.textContent).toBe('')
    expect(badge.querySelector('[data-testid="wow-forever-icon"]')).toBeTruthy()
    expect(badge.compareDocumentPosition(screen.getByTitle('Mutado')) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
  })

  it('puts the talking bars before the game icon, so they never push it around', () => {
    render(
      <VoiceParticipantTreeItem
        user={user({ isSpeaking: true, game: { game: 'Dota 2' } })}
        inCall={false}
        onWatchLive={() => {}}
      />
    )

    const bars = screen.getByRole('img', { name: 'Falando' })
    const badge = screen.getByTestId('voice-game-badge')
    expect(bars.compareDocumentPosition(badge) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
  })

  it('opens the character card on hover and closes it on leave', () => {
    render(
      <VoiceParticipantTreeItem
        user={user({
          game: {
            game: 'World of Warcraft',
            name: 'Assefalu',
            race: 'Humano',
            classFile: 'WARRIOR',
            level: 80,
            zone: 'Stormwind',
            since: Date.now() / 1000 - 72 * 60,
          },
        })}
        inCall={false}
        onWatchLive={() => {}}
      />
    )
    const badge = screen.getByTestId('voice-game-badge')
    expect(screen.queryByTestId('game-card')).toBeNull()

    fireEvent.mouseEnter(badge)
    const card = screen.getByTestId('game-card')
    expect(card.textContent).toContain('Jogando World of Warcraft')
    expect(card.textContent).toContain('Assefalu')
    expect(card.textContent).toContain('Nível 80 · Guerreiro Humano')
    expect(card.textContent).toContain('Stormwind')
    expect(card.textContent).toContain('1 h 12 min')

    fireEvent.mouseLeave(badge)
    expect(screen.queryByTestId('game-card')).toBeNull()
  })

  it('shows a tile with the initial for other games, its card on hover, and nothing without a game', () => {
    const { rerender } = render(
      <VoiceParticipantTreeItem
        user={user({ game: { game: 'Dota 2', since: Date.now() / 1000 - 25 * 60 } })}
        inCall={false}
        onWatchLive={() => {}}
      />
    )
    const badge = screen.getByTestId('voice-game-badge')
    expect(badge.getAttribute('aria-label')).toBe('Jogando Dota 2')
    expect(badge.textContent).toBe('D')
    expect(screen.queryByTestId('wow-forever-icon')).toBeNull()

    fireEvent.mouseEnter(badge)
    const card = screen.getByTestId('game-card')
    expect(card.textContent).toContain('Jogando Dota 2')
    expect(card.textContent).toContain('25 min')
    fireEvent.mouseLeave(badge)

    rerender(<VoiceParticipantTreeItem user={user({ game: null })} inCall={false} onWatchLive={() => {}} />)
    expect(screen.queryByTestId('voice-game-badge')).toBeNull()
  })
  it('shows no AO VIVO flag when the user is not sharing', () => {
    render(<VoiceParticipantTreeItem user={user()} inCall={false} onWatchLive={() => {}} />)

    expect(screen.queryByText('AO VIVO')).toBeNull()
  })

  it('shows the muted and deafened icons from the participant state', () => {
    const { rerender } = render(
      <VoiceParticipantTreeItem user={user({ isMuted: true })} inCall onWatchLive={() => {}} />
    )
    expect(screen.getByTitle('Mutado')).toBeTruthy()
    expect(screen.queryByTitle('Ensurdecido')).toBeNull()

    rerender(<VoiceParticipantTreeItem user={user({ isMuted: false })} inCall onWatchLive={() => {}} />)
    expect(screen.queryByTitle('Mutado')).toBeNull()
  })

  it('makes the AO VIVO flag a button that joins and focuses the live', () => {
    const onWatchLive = vi.fn()
    render(<VoiceParticipantTreeItem user={user({ isScreenSharing: true })} inCall={false} onWatchLive={onWatchLive} />)

    fireEvent.click(screen.getByRole('button', { name: 'Assistir a live de Ana' }))

    expect(onWatchLive).toHaveBeenCalledTimes(1)
  })

  it('hovering the person who is live shows the picture of the live and a button to watch it', () => {
    vi.useFakeTimers()
    const onWatchLive = vi.fn()
    render(
      <VoiceParticipantTreeItem
        user={user({ isScreenSharing: true })}
        channelId="c1"
        inCall={false}
        onWatchLive={onWatchLive}
      />
    )

    fireEvent.mouseEnter(screen.getByText('Ana'))
    const card = screen.getByRole('dialog', { name: 'Live de Ana' })
    expect(card.textContent).toContain('Transmitindo agora')
    expect(card.textContent).toContain('Você entra na chamada da sala')
    // No picture yet: the Dissonance placeholder, never the live itself.
    expect(card.querySelector('video')).toBeNull()
    expect(screen.getByTestId('live-thumbnail-placeholder')).toBeTruthy()

    fireEvent.click(screen.getByRole('button', { name: 'Assistir live' }))
    expect(onWatchLive).toHaveBeenCalledTimes(1)
    expect(screen.queryByRole('dialog')).toBeNull()
    vi.useRealTimers()
  })

  it('keeps the card while the pointer goes over to it, and closes it after leaving both', () => {
    vi.useFakeTimers()
    render(<VoiceParticipantTreeItem user={user({ isScreenSharing: true })} channelId="c1" inCall onWatchLive={() => {}} />)

    const row = screen.getByText('Ana')
    fireEvent.mouseEnter(row)
    fireEvent.mouseLeave(row)
    fireEvent.pointerEnter(screen.getByRole('dialog'))
    act(() => vi.advanceTimersByTime(500))
    expect(screen.getByRole('dialog')).toBeTruthy()

    fireEvent.pointerLeave(screen.getByRole('dialog'))
    act(() => vi.advanceTimersByTime(500))
    expect(screen.queryByRole('dialog')).toBeNull()
    vi.useRealTimers()
  })

  it('while watching: the real video in the card, and a button to stop watching', () => {
    const track = { attach: vi.fn(), detach: vi.fn() } as unknown as Track
    const onStopWatching = vi.fn()
    render(
      <VoiceParticipantTreeItem
        user={user({ isScreenSharing: true, screenTrack: track })}
        channelId="c1"
        inCall
        watching
        onWatchLive={() => {}}
        onStopWatching={onStopWatching}
      />
    )

    fireEvent.mouseEnter(screen.getByText('Ana'))
    expect(track.attach).toHaveBeenCalledTimes(1)
    expect(screen.getByRole('dialog').querySelector('video')).toBeTruthy()

    fireEvent.click(screen.getByRole('button', { name: 'Parar de assistir' }))
    expect(onStopWatching).toHaveBeenCalledTimes(1)
    expect(track.detach).toHaveBeenCalledTimes(1)
  })

  it('my own live: no button to watch it', () => {
    render(<VoiceParticipantTreeItem user={user({ isScreenSharing: true })} channelId="c1" inCall isSelf onWatchLive={() => {}} />)

    fireEvent.mouseEnter(screen.getByText('Ana'))
    expect(screen.getByRole('dialog').textContent).toContain('Sua live')
    expect(screen.queryByRole('button', { name: 'Assistir live' })).toBeNull()
  })

  it('double click on the AO VIVO flag or on the person opens their live', () => {
    const onWatchLive = vi.fn()
    render(<VoiceParticipantTreeItem user={user({ isScreenSharing: true })} channelId="c1" inCall onWatchLive={onWatchLive} />)

    fireEvent.doubleClick(screen.getByRole('button', { name: 'Assistir a live de Ana' }))
    expect(onWatchLive).toHaveBeenCalled()

    onWatchLive.mockClear()
    fireEvent.doubleClick(screen.getByText('Ana'))
    expect(onWatchLive).toHaveBeenCalledTimes(1)
  })

  it('double click on someone who is not live does nothing', () => {
    const onWatchLive = vi.fn()
    render(<VoiceParticipantTreeItem user={user()} channelId="c1" inCall onWatchLive={onWatchLive} />)

    fireEvent.doubleClick(screen.getByText('Ana'))
    expect(onWatchLive).not.toHaveBeenCalled()
  })

  it('no card for someone who is not live', () => {
    render(<VoiceParticipantTreeItem user={user()} channelId="c1" inCall onWatchLive={() => {}} />)

    fireEvent.mouseEnter(screen.getByText('Ana'))
    expect(screen.queryByRole('dialog')).toBeNull()
  })
})

describe('VoiceParticipantTreeItem while I am deafened', () => {
  const ring = () => document.querySelector('.ring-brand')
  const play = (identity: string) =>
    act(() =>
      useSoundboardActivity
        .getState()
        .show(identity, { soundId: 's1', url: '/uploads/a.mp3', volume: 1, name: 'garras', emoji: null }, null)
    )

  afterEach(() => {
    act(() => {
      useSoundboardActivity.getState().clear()
      useVoiceStore.setState({ isDeafened: false })
    })
  })

  it("shows the purple ring of someone's sound when I can hear", () => {
    render(<VoiceParticipantTreeItem user={user({ id: 'ana' })} inCall onWatchLive={() => {}} />)
    play('ana')

    expect(ring()).not.toBeNull()
  })

  it('shows no ring for other people once I am deafened', () => {
    render(<VoiceParticipantTreeItem user={user({ id: 'ana' })} inCall onWatchLive={() => {}} />)
    play('ana')
    expect(ring()).not.toBeNull()

    act(() => useVoiceStore.setState({ isDeafened: true }))
    expect(ring()).toBeNull()
  })

  it('keeps the ring of my own sound, which I trigger myself', () => {
    act(() => useVoiceStore.setState({ isDeafened: true }))
    render(<VoiceParticipantTreeItem user={user({ id: 'me' })} inCall isSelf onWatchLive={() => {}} />)
    play('me')

    expect(ring()).not.toBeNull()
  })
})
