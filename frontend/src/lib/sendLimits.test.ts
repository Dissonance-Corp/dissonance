import { describe, it, expect, beforeEach, vi } from 'vitest'
import { refusalOf, onSendRejected, toastIfRefused } from './sendLimits'
import { useMessagingStore, type Message } from '@/stores/messagingStore'
import { useComposerStore } from '@/stores/composerStore'
import { useToastStore } from '@/stores/toastStore'

function pending(id: string, content: string): Message {
  return {
    id,
    content,
    channelId: 'ch-1',
    authorId: 'me',
    authorName: 'Eu',
    authorAvatar: null,
    replyToId: null,
    editedAt: null,
    deleted: false,
    reactions: [],
    insertedAt: new Date().toISOString(),
    pending: true,
  }
}

describe('sendLimits', () => {
  beforeEach(() => {
    useMessagingStore.setState({ messages: {} })
    useComposerStore.setState({ returned: {} })
    useToastStore.setState({ toasts: [] })
    // Toasts of one kind are held back for 2 s: each test starts past that.
    vi.useFakeTimers()
    vi.setSystemTime(Date.now() + 60_000)
  })

  describe('refusalOf', () => {
    it('reads the per-user limit and slow mode replies', () => {
      expect(refusalOf({ reason: 'rate_limited', retry_after: 7 })).toEqual({ reason: 'rate_limited', retryAfter: 7 })
      expect(refusalOf({ reason: 'slowmode', retry_after: 30 })).toEqual({ reason: 'slowmode', retryAfter: 30 })
    })

    it('waits at least a second when the server sends no time', () => {
      expect(refusalOf({ reason: 'rate_limited' })).toEqual({ reason: 'rate_limited', retryAfter: 1 })
    })

    it('reads a timeout with its end', () => {
      const until = new Date(Date.now() + 90_000).toISOString()
      const r = refusalOf({ reason: 'timed_out', until })
      expect(r?.reason).toBe('timed_out')
      expect(r?.until?.toISOString()).toBe(until)
      expect(r?.retryAfter).toBeGreaterThanOrEqual(89)
    })

    it('ignores every other error', () => {
      expect(refusalOf({ reason: 'insufficient_permissions' })).toBeNull()
      expect(refusalOf('timeout')).toBeNull()
      expect(refusalOf(undefined)).toBeNull()
    })
  })

  describe('onSendRejected', () => {
    it('a refused text goes back to the composer and leaves the list', () => {
      useMessagingStore.getState().appendMessage('ch-1', pending('tmp-1', 'oi'))

      onSendRejected('ch-1', 'tmp-1', 'oi', { reason: 'slowmode', retry_after: 12 })

      expect(useMessagingStore.getState().messages['ch-1']).toEqual([])
      expect(useComposerStore.getState().returned['ch-1']).toBe('oi')
      const [shown] = useToastStore.getState().toasts
      expect(shown.description).toContain('12')
    })

    it('several refused texts come back in order', () => {
      onSendRejected('ch-1', 'tmp-1', 'primeira', { reason: 'rate_limited', retry_after: 3 })
      onSendRejected('ch-1', 'tmp-2', 'segunda', { reason: 'rate_limited', retry_after: 3 })
      expect(useComposerStore.getState().take('ch-1')).toBe('primeira\nsegunda')
      expect(useComposerStore.getState().returned['ch-1']).toBeUndefined()
    })

    it('with uploaded files the message stays, marked as failed', () => {
      useMessagingStore.getState().appendMessage('ch-1', pending('tmp-1', 'foto'))

      onSendRejected('ch-1', 'tmp-1', 'foto', { reason: 'rate_limited', retry_after: 3 }, true)

      expect(useMessagingStore.getState().messages['ch-1'][0].failed).toBe(true)
      expect(useComposerStore.getState().returned['ch-1']).toBeUndefined()
      expect(useToastStore.getState().toasts).toHaveLength(1)
    })

    it('any other error marks the message as failed, without a toast', () => {
      useMessagingStore.getState().appendMessage('ch-1', pending('tmp-1', 'oi'))

      onSendRejected('ch-1', 'tmp-1', 'oi', { reason: 'insufficient_permissions' })

      expect(useMessagingStore.getState().messages['ch-1'][0].failed).toBe(true)
      expect(useToastStore.getState().toasts).toHaveLength(0)
    })
  })

  it('one toast per kind while someone keeps pressing', () => {
    toastIfRefused({ reason: 'rate_limited', retry_after: 5 })
    toastIfRefused({ reason: 'rate_limited', retry_after: 5 })
    expect(useToastStore.getState().toasts).toHaveLength(1)

    vi.advanceTimersByTime(2_500)
    toastIfRefused({ reason: 'rate_limited', retry_after: 2 })
    expect(useToastStore.getState().toasts).toHaveLength(2)
  })
})
