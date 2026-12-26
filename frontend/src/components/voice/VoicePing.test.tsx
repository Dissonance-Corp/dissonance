import { describe, it, expect, vi } from 'vitest'
import { render, screen, act } from '@testing-library/react'
import type { Room } from 'livekit-client'
import { VoicePing } from './VoicePing'

function fakeRoom(rtt: number) {
  const client = { rtt }
  return { room: { engine: { client } } as unknown as Room, client }
}

/** How many signal bars are lit (coloured instead of the border token). */
const litBars = () =>
  Array.from(screen.getByTitle('Ping').querySelectorAll('rect')).filter((r) => !r.style.fill.includes('var(')).length

describe('VoicePing', () => {
  it('shows the ping with signal bars by quality', () => {
    const { room } = fakeRoom(46)
    render(<VoicePing room={room} />)

    expect(screen.getByTitle('Ping').textContent).toBe('46 ms')
    expect(screen.getByTitle('Ping').dataset.quality).toBe('good')
    expect(litBars()).toBe(3)
  })

  it('keeps refreshing, dropping bars as the ping worsens', () => {
    vi.useFakeTimers()
    const { room, client } = fakeRoom(46)
    render(<VoicePing room={room} />)

    client.rtt = 250
    act(() => {
      vi.advanceTimersByTime(2000)
    })

    expect(screen.getByTitle('Ping').textContent).toBe('250 ms')
    expect(litBars()).toBe(1)
    vi.useRealTimers()
  })

  it('says it is measuring, with no bars, when the SDK has no value yet or there is no room', () => {
    const { room } = fakeRoom(0)
    const { unmount } = render(<VoicePing room={room} />)
    expect(screen.getByTitle('Ping').textContent).toBe('Medindo...')
    expect(litBars()).toBe(0)
    unmount()

    render(<VoicePing room={null} />)
    expect(screen.getByTitle('Ping').textContent).toBe('Medindo...')
  })
})
