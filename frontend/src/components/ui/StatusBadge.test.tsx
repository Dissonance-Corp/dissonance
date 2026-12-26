import { afterEach, describe, expect, it } from 'vitest'
import { render } from '@testing-library/react'
import { StatusBadge } from './StatusBadge'
import { usePresenceStore, type UserPresenceInfo } from '@/stores/presenceStore'

function user(over: Partial<UserPresenceInfo>): UserPresenceInfo {
  return { userId: 'u1', status: 'online', ...over }
}

afterEach(() => usePresenceStore.setState({ onlineUsers: {} }))

describe('StatusBadge', () => {
  it('desenha o quadrado por padrão', () => {
    const { container } = render(<StatusBadge color="#35C98A" surface="#000" />)
    expect(container.querySelector('[data-mobile]')).toBeNull()
    expect(container.querySelector('svg')).toBeNull()
  })

  it('desenha o celular quando `mobile` é verdadeiro', () => {
    const { container } = render(<StatusBadge color="#35C98A" surface="#000" mobile />)
    expect(container.querySelector('[data-mobile="true"] svg')).not.toBeNull()
  })

  it('desenha o celular quando a presença diz que a pessoa está no celular', () => {
    usePresenceStore.setState({ onlineUsers: { u1: user({ isMobile: true }) } })
    const { container } = render(<StatusBadge color="#35C98A" surface="#000" userId="U1" />)
    expect(container.querySelector('[data-mobile="true"]')).not.toBeNull()
  })

  it('mantém o quadrado para quem está no computador ou desconectado', () => {
    usePresenceStore.setState({ onlineUsers: { u1: user({ isMobile: false }), u2: user({ userId: 'u2', isMobile: true, status: 'offline' }) } })
    const a = render(<StatusBadge color="#35C98A" surface="#000" userId="u1" />)
    const b = render(<StatusBadge color="#35C98A" surface="#000" userId="u2" />)
    expect(a.container.querySelector('[data-mobile]')).toBeNull()
    expect(b.container.querySelector('[data-mobile]')).toBeNull()
  })
})
