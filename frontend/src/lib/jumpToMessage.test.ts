import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { jumpToMessage } from './jumpToMessage'
import { toast } from '@/stores/toastStore'

describe('jumpToMessage', () => {
  beforeEach(() => {
    vi.useFakeTimers()
    document.body.innerHTML = ''
    vi.spyOn(toast, 'info').mockImplementation(() => '')
  })

  afterEach(() => {
    vi.useRealTimers()
    vi.restoreAllMocks()
  })

  it('scrolls to element when present and applies highlight classes', () => {
    const el = document.createElement('div')
    el.id = 'message-msg-1'
    el.scrollIntoView = vi.fn()
    document.body.appendChild(el)

    const result = jumpToMessage('msg-1')
    expect(result).toBe(true)
    expect(el.scrollIntoView).toHaveBeenCalledWith({ behavior: 'smooth', block: 'center' })
    expect(el.classList.contains('bg-brand/20')).toBe(true)

    vi.advanceTimersByTime(2000)
    expect(el.classList.contains('bg-brand/20')).toBe(false)
  })

  it('retries until element appears', () => {
    const result = jumpToMessage('msg-2')
    expect(result).toBe(true)

    // Element appears on second attempt
    const el = document.createElement('div')
    el.id = 'message-msg-2'
    el.scrollIntoView = vi.fn()
    document.body.appendChild(el)

    vi.advanceTimersByTime(250)
    expect(el.scrollIntoView).toHaveBeenCalledWith({ behavior: 'smooth', block: 'center' })
  })

  it('shows toast when element is not found after max attempts', () => {
    jumpToMessage('msg-nonexistent', 12)
    expect(toast.info).toHaveBeenCalled()
  })
})
