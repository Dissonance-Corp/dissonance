import { describe, it, expect, beforeEach, vi, afterEach } from 'vitest'
import { render, screen, act } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { PermissionContextPopup } from '@/components/ui/PermissionContextPopup'
import { usePermissionStore } from '@/stores/permissionStore'
import { PERMISSIONS } from '@/lib/permissions'
import '@/i18n'

describe('PermissionContextPopup', () => {
  beforeEach(() => {
    vi.useFakeTimers({ shouldAdvanceTime: true })
    usePermissionStore.getState().reset()
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  it('renders children without popup when no unlock notice is present', () => {
    render(
      <PermissionContextPopup serverId="s1" featureKey="video">
        <button data-testid="target-btn">Camera</button>
      </PermissionContextPopup>
    )

    expect(screen.getByTestId('target-btn')).toBeInTheDocument()
    expect(screen.queryByText(/liberado|unlocked/i)).not.toBeInTheDocument()
  })

  it('displays popup when permission is unlocked, and dismisses on button click', async () => {
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime })

    // Initialize baseline permissions
    usePermissionStore.getState().setServerPermissions('s1', 0, { skipNotices: true })

    render(
      <PermissionContextPopup serverId="s1" featureKey="video">
        <button data-testid="target-btn">Camera</button>
      </PermissionContextPopup>
    )

    // Unlock video permission
    act(() => {
      usePermissionStore.getState().setServerPermissions('s1', PERMISSIONS.video)
    })

    // Popup content should appear
    expect(screen.getByText(/liberado|unlocked/i)).toBeInTheDocument()
    const gotItBtn = screen.getByRole('button', { name: /entendi|got it/i })
    expect(gotItBtn).toBeInTheDocument()

    // Clicking "Entendi" should dismiss the popup
    await user.click(gotItBtn)

    expect(screen.queryByText(/liberado|unlocked/i)).not.toBeInTheDocument()
  })

  it('auto-dismisses after timeout', () => {
    usePermissionStore.getState().setServerPermissions('s1', 0, { skipNotices: true })

    render(
      <PermissionContextPopup serverId="s1" featureKey="live">
        <button data-testid="target-btn">Live</button>
      </PermissionContextPopup>
    )

    act(() => {
      usePermissionStore.getState().setServerPermissions('s1', PERMISSIONS.video)
    })

    expect(screen.getByText(/liberado|unlocked/i)).toBeInTheDocument()

    act(() => {
      vi.advanceTimersByTime(6500)
    })

    expect(screen.queryByText(/liberado|unlocked/i)).not.toBeInTheDocument()
  })
})
