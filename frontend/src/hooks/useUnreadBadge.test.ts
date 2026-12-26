import { describe, it, expect, afterEach, beforeEach, vi } from 'vitest'
import { renderHook, act } from '@testing-library/react'
import { totalUnread, useUnreadBadge } from './useUnreadBadge'
import { useFocusStore } from '@/stores/focusStore'
import { useMessagingStore } from '@/stores/messagingStore'

describe('totalUnread', () => {
  it('sums every channel and conversation', () => {
    expect(totalUnread({ a: 2, b: 3 }, {})).toBe(5)
  })

  it('leaves out silenced channels', () => {
    expect(totalUnread({ a: 2, b: 3 }, { b: '2026-01-01T00:00:00Z' })).toBe(2)
  })

  it('ignores zero and negative counts', () => {
    expect(totalUnread({ a: 0, b: -4, c: 1 }, {})).toBe(1)
  })
})

describe('useUnreadBadge', () => {
  const setUnreadCount = vi.fn()

  beforeEach(() => {
    setUnreadCount.mockClear()
    useMessagingStore.setState({ unread: {} })
    useFocusStore.setState({ muted: {} })
    window.dissonanceDesktop = { isDesktop: true, getCurrentGame: async () => null, setUnreadCount }
  })

  afterEach(() => {
    delete (window as { dissonanceDesktop?: unknown }).dissonanceDesktop
  })

  it('reports the count to the desktop app and follows changes', () => {
    renderHook(() => useUnreadBadge())
    expect(setUnreadCount).toHaveBeenLastCalledWith(0)

    act(() => useMessagingStore.setState({ unread: { a: 2, b: 1 } }))
    expect(setUnreadCount).toHaveBeenLastCalledWith(3)

    act(() => useFocusStore.setState({ muted: { b: 'x' } }))
    expect(setUnreadCount).toHaveBeenLastCalledWith(2)
  })

  it('clears the badge on unmount', () => {
    const { unmount } = renderHook(() => useUnreadBadge())
    act(() => useMessagingStore.setState({ unread: { a: 4 } }))
    unmount()
    expect(setUnreadCount).toHaveBeenLastCalledWith(0)
  })

  it('works in a regular browser and with older desktop builds', () => {
    delete (window as { dissonanceDesktop?: unknown }).dissonanceDesktop
    expect(() => renderHook(() => useUnreadBadge())).not.toThrow()

    window.dissonanceDesktop = { isDesktop: true, getCurrentGame: async () => null }
    expect(() => renderHook(() => useUnreadBadge())).not.toThrow()
  })
})
