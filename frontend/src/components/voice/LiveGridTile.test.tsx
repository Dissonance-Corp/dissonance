import { describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen } from '@testing-library/react'
import { LiveGridTile } from './LiveGridTile'
import { GRID_TILE_SHAPE } from './ParticipantTile'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string, opts?: { name?: string }) => (opts?.name ? `${key}|${opts.name}` : key) }),
}))
// The still picture is fetched from the server: not needed here.
vi.mock('@/components/voice/LiveThumbnail', () => ({ LiveThumbnail: () => null }))

function renderTile(onWatch = vi.fn()) {
  render(
    <LiveGridTile channelId="c1" userId="u1" name="Rasga rede" avatarUrl={null} subtitle="World of Warcraft" onWatch={onWatch} />
  )
  return onWatch
}

describe('LiveGridTile', () => {
  it('has the same shape as the people in the grid (square on a phone)', () => {
    renderTile()
    const classes = screen.getByTestId('live-tile').className.split(/\s+/)
    for (const shape of GRID_TILE_SHAPE.split(' ')) expect(classes).toContain(shape)
    expect(classes).not.toContain('aspect-video')
  })

  it('says who and what, and watches on its button', () => {
    const onWatch = renderTile()
    expect(screen.getByText('Rasga rede')).toBeTruthy()
    expect(screen.getByText('World of Warcraft')).toBeTruthy()
    fireEvent.click(screen.getByRole('button', { name: 'sidebar.watchLive|Rasga rede' }))
    expect(onWatch).toHaveBeenCalledTimes(1)
  })
})
