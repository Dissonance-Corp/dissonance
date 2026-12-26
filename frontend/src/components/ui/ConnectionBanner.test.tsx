import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { act, render, screen } from '@testing-library/react'
import { ConnectionBanner, BANNER_DELAY_MS } from './ConnectionBanner'
import { useSocketStore } from '@/stores/socketStore'

beforeEach(() => {
  vi.useFakeTimers()
  useSocketStore.setState({ status: 'connected' })
})

afterEach(() => {
  vi.useRealTimers()
})

const TEXT = /Conexão perdida com o servidor/

describe('ConnectionBanner', () => {
  it('shows nothing while connected', () => {
    render(<ConnectionBanner />)
    expect(screen.queryByText(TEXT)).toBeNull()
  })

  it('does not flash on a quick reconnect (coming back from the background)', () => {
    render(<ConnectionBanner />)
    act(() => useSocketStore.setState({ status: 'disconnected' }))
    act(() => vi.advanceTimersByTime(BANNER_DELAY_MS - 500))
    expect(screen.queryByText(TEXT)).toBeNull()

    act(() => useSocketStore.setState({ status: 'connected' }))
    act(() => vi.advanceTimersByTime(BANNER_DELAY_MS * 2))
    expect(screen.queryByText(TEXT)).toBeNull()
  })

  it('shows once the connection has stayed down, and hides when it is back', () => {
    render(<ConnectionBanner />)
    act(() => useSocketStore.setState({ status: 'disconnected' }))
    act(() => vi.advanceTimersByTime(BANNER_DELAY_MS + 10))
    expect(screen.getByText(TEXT)).toBeTruthy()
    expect(screen.getByText('Tentar agora')).toBeTruthy()

    act(() => useSocketStore.setState({ status: 'connected' }))
    act(() => vi.advanceTimersByTime(10))
    expect(screen.queryByText(TEXT)).toBeNull()
  })
})
