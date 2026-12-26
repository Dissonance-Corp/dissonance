import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { act, fireEvent, render, screen } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'
import { Tour } from './Tour'
import { maybeStartTour, placeCard, stepsShown, tourSeen, useTourStore, TOUR_STEPS, TARGET_WAIT_MS } from '@/lib/tour'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, opts?: Record<string, unknown>) =>
      opts ? `${key}|${Object.entries(opts).map(([k, v]) => `${k}=${String(v)}`).join(',')}` : key,
  }),
}))

/** The screen's parts, as the tour finds them (jsdom lays nothing out: each gets a box). */
function onScreen(targets: string[]) {
  document.body.innerHTML = ''
  targets.forEach((target, i) => {
    const el = document.createElement('button')
    el.dataset.tour = target
    if (target === 'server') el.dataset.serverId = 's1'
    el.getBoundingClientRect = () => ({ left: 10, top: 20 + i * 40, width: 48, height: 32, right: 58, bottom: 52 + i * 40, x: 10, y: 20 + i * 40, toJSON: () => ({}) })
    document.body.appendChild(el)
  })
}

const home = ['home', 'add-friend', 'search', 'servers', 'calendar', 'voice', 'settings', 'me']
const inServer = ['channels', 'voice-channel', 'invite', 'members']

function renderTour() {
  return render(
    <MemoryRouter initialEntries={['/app/dm']}>
      <Tour />
    </MemoryRouter>,
  )
}

const stepId = () => screen.getByTestId('tour').dataset.step

beforeEach(() => {
  localStorage.clear()
  useTourStore.setState({ open: false, step: 0, userId: null, dir: 1 })
})

afterEach(() => {
  vi.useRealTimers()
})

describe('the tour', () => {
  it('opens once per account here, and goes through the home screen, a server and the features', () => {
    onScreen([...home, 'server', ...inServer])
    act(() => maybeStartTour('ana'))
    renderTour()
    expect(stepId()).toBe('welcome')
    expect(screen.getByText(`tour.step|n=1,total=${TOUR_STEPS.length}`)).toBeTruthy()

    const seen: string[] = []
    for (let i = 0; i < TOUR_STEPS.length; i++) {
      seen.push(stepId()!)
      // The cards in the middle show their features.
      if (seen.at(-1) === 'call') expect(screen.getByTestId('tour-features').querySelectorAll('li')).toHaveLength(6)
      fireEvent.keyDown(window, { key: 'ArrowRight' })
    }
    expect(seen).toEqual(TOUR_STEPS.map((s) => s.id))
    expect(screen.queryByTestId('tour')).toBeNull()
    expect(tourSeen('ana')).toBe(true)

    // Seen: it doesn't come back by itself (only from the profile menu).
    act(() => maybeStartTour('ana'))
    expect(useTourStore.getState().open).toBe(false)
    expect(tourSeen('bruno')).toBe(false)
  })

  it('a phone without a server: no server steps, no mute keys, and Esc closes it for good', () => {
    onScreen(home.filter((t) => t !== 'voice' && t !== 'add-friend'))
    act(() => useTourStore.getState().start('ana'))
    renderTour()
    const total = TOUR_STEPS.length - 4 - 2
    expect(screen.getByText(`tour.step|n=1,total=${total}`)).toBeTruthy()
    fireEvent.click(screen.getByRole('button', { name: 'tour.start' }))
    expect(stepId()).toBe('home')
    fireEvent.keyDown(window, { key: 'ArrowLeft' })
    expect(stepId()).toBe('welcome')
    fireEvent.keyDown(window, { key: 'Escape' })
    expect(screen.queryByTestId('tour')).toBeNull()
    expect(tourSeen('ana')).toBe(true)
  })

  it('a server step whose part never shows is passed by, the way the tour was going', () => {
    vi.useFakeTimers({ toFake: ['requestAnimationFrame', 'cancelAnimationFrame', 'performance'] })
    // A server with no voice channel.
    onScreen([...home, 'server', 'channels', 'invite', 'members'])
    act(() => useTourStore.getState().start('ana'))
    renderTour()
    const ids = stepsShown(() => true, true).map((s) => s.id)
    act(() => useTourStore.setState({ step: ids.indexOf('channels'), dir: 1 }))
    expect(stepId()).toBe('channels')
    fireEvent.keyDown(window, { key: 'ArrowRight' })
    expect(stepId()).toBe('voiceChannel')
    act(() => vi.advanceTimersByTime(TARGET_WAIT_MS + 100))
    expect(stepId()).toBe('invite')
    // Going back: passed the other way.
    fireEvent.keyDown(window, { key: 'ArrowLeft' })
    act(() => vi.advanceTimersByTime(TARGET_WAIT_MS + 100))
    expect(stepId()).toBe('channels')
  })
})

describe('where the card goes', () => {
  it('beside a part on the left, in the middle without one, as a sheet on a phone', () => {
    expect(placeCard({ x: 10, y: 100, w: 60, h: 60 }, 1280, 800, 200)).toMatchObject({ left: 86, sheet: null })
    expect(placeCard(null, 1280, 800, 200)).toEqual({ left: 470, top: 300, sheet: null })
    // A part low on a phone: the sheet goes up.
    expect(placeCard({ x: 10, y: 700, w: 200, h: 60 }, 390, 844, 250).sheet).toBe('top')
    expect(placeCard({ x: 10, y: 20, w: 60, h: 60 }, 390, 844, 250).sheet).toBe('bottom')
    // No room on either side: below it, inside the screen.
    const p = placeCard({ x: 300, y: 50, w: 700, h: 40 }, 1000, 800, 200)
    expect(p.top).toBeGreaterThan(90)
    expect(p.left).toBeGreaterThanOrEqual(12)
  })

  it('keeps the cards in the middle whatever the screen has', () => {
    expect(stepsShown(() => false, false).map((s) => s.id)).toEqual(['welcome', 'call', 'more', 'done'])
  })
})
