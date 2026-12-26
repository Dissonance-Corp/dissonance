import { describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen } from '@testing-library/react'
import { ScreenCastNotice } from './ScreenCastNotice'
import { GRID_TILE_SHAPE } from './ParticipantTile'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, opts?: { device?: string }) => (opts?.device ? `${key}|${opts.device}` : key),
  }),
}))

describe('ScreenCastNotice', () => {
  it('names the TV and offers to stop the cast', () => {
    const onStop = vi.fn()
    render(<ScreenCastNotice deviceName={'55" QLED'} onStop={onStop} />)

    expect(screen.getByRole('status').textContent).toContain('screenCast.casting|55" QLED')
    fireEvent.click(screen.getByTestId('screen-cast-stop'))
    expect(onStop).toHaveBeenCalledTimes(1)
  })

  it('falls back to a generic name when the TV has none', () => {
    render(<ScreenCastNotice deviceName={null} onStop={() => undefined} compact />)
    expect(screen.getByRole('status').textContent).toContain('screenCast.casting|screenCast.deviceFallback')
  })

  it('as a grid tile, has the same shape as the people (square on a phone)', () => {
    render(<ScreenCastNotice deviceName="TV" onStop={() => undefined} compact />)
    const classes = screen.getByRole('status').className.split(/\s+/)
    for (const shape of GRID_TILE_SHAPE.split(' ')) expect(classes).toContain(shape)
  })
})
