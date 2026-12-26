import { describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { PhoneStageControls, type PhoneStageControlsProps } from './PhoneStageControls'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}))

function setup(overrides: Partial<PhoneStageControlsProps> = {}) {
  const props: PhoneStageControlsProps = {
    cast: { casting: false, busy: false, onToggle: vi.fn() },
    fullscreen: false,
    onToggleFullscreen: vi.fn(),
    onGrid: vi.fn(),
    live: true,
    streamVolume: { value: 80, onChange: vi.fn() },
    fitMode: 'contain',
    onToggleFit: vi.fn(),
    draw: { on: false, onToggle: vi.fn() },
    onMembers: vi.fn(),
    onStopWatching: vi.fn(),
    ...overrides,
  }
  render(<PhoneStageControls {...props} />)
  return props
}

async function openMenu() {
  await userEvent.click(screen.getByRole('button', { name: 'common.moreOptions' }))
}

describe('PhoneStageControls', () => {
  it('keeps only cast, fullscreen and "More options" in the bar', () => {
    setup()
    const keys = screen.getAllByRole('button').map((b) => b.getAttribute('aria-label'))
    expect(keys).toEqual(['screenCast.start', 'call.fullscreen', 'common.moreOptions'])
  })

  it('has no cast key when this phone cannot cast', () => {
    setup({ cast: null })
    expect(screen.queryByTestId('screen-cast')).toBeNull()
  })

  it('casts, and stops casting, from its key', () => {
    const props = setup()
    fireEvent.click(screen.getByTestId('screen-cast'))
    expect(props.cast?.onToggle).toHaveBeenCalledTimes(1)
  })

  it('shows the cast as on while the TV plays the live', () => {
    setup({ cast: { casting: true, busy: false, onToggle: vi.fn() } })
    const key = screen.getByTestId('screen-cast')
    expect(key.getAttribute('aria-pressed')).toBe('true')
    expect(key.getAttribute('aria-label')).toBe('screenCast.stop')
  })

  it('toggles fullscreen', () => {
    const props = setup({ fullscreen: true })
    fireEvent.click(screen.getByRole('button', { name: 'call.exitFullscreen' }))
    expect(props.onToggleFullscreen).toHaveBeenCalledTimes(1)
  })

  it('puts the rest in the menu, with "Stop watching" last', async () => {
    setup()
    await openMenu()
    const items = screen.getAllByRole('menuitem').map((el) => el.textContent)
    expect(items).toEqual(['call.gridAllShort', 'call.fill', 'call.draw', 'serverSettings.tabs.members', 'watch.stop'])
    expect(screen.getByText('call.streamSound')).toBeTruthy()
  })

  it('runs the chosen item', async () => {
    const props = setup()
    await openMenu()
    await userEvent.click(screen.getByRole('menuitem', { name: 'watch.stop' }))
    expect(props.onStopWatching).toHaveBeenCalledTimes(1)

    await openMenu()
    await userEvent.click(screen.getByRole('menuitem', { name: 'serverSettings.tabs.members' }))
    expect(props.onMembers).toHaveBeenCalledTimes(1)
  })

  it('on a camera (not a live): leaves the focus, nothing about watching', async () => {
    setup({ live: false, streamVolume: null, draw: null, onStopWatching: null, cast: null })
    await openMenu()
    const items = screen.getAllByRole('menuitem').map((el) => el.textContent)
    expect(items).toEqual(['call.leaveFocusShort', 'call.fill', 'serverSettings.tabs.members'])
    expect(screen.queryByText('call.streamSound')).toBeNull()
  })

  it('offers "fit" once the picture fills the screen', async () => {
    const props = setup({ fitMode: 'cover' })
    await openMenu()
    await userEvent.click(screen.getByRole('menuitem', { name: 'call.fit' }))
    expect(props.onToggleFit).toHaveBeenCalledTimes(1)
  })
})
