/**
 * UserProfilePopover — wraps a clickable element (name/avatar in chat) so that clicking it
 * opens the user's full profile modal.
 */

import { cloneElement, type ReactElement, type MouseEvent } from 'react'
import { useProfileModalStore } from '@/stores/profileModalStore'

interface Props {
  userId: string
  displayName?: string
  avatarUrl?: string | null
  children: ReactElement<{ onClick?: (e: MouseEvent) => void }>
}

export function UserProfilePopover({ userId, children }: Props) {
  const openProfile = useProfileModalStore((s) => s.openProfile)
  return cloneElement(children, {
    onClick: (e: MouseEvent) => {
      children.props.onClick?.(e)
      openProfile(userId)
    },
  })
}
