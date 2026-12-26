import { describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen } from '@testing-library/react'
import { LiveHoverCard } from '@/components/voice/LiveHoverCard'

function renderCard(props: { watching?: boolean; isSelf?: boolean }) {
  const onWatch = vi.fn()
  const onFocus = vi.fn()
  render(
    <LiveHoverCard
      userId="u1"
      name="Ana"
      subtitle="Transmitindo agora"
      watching={props.watching ?? false}
      isSelf={props.isSelf ?? false}
      inCall
      anchor={{ top: 300, left: 200 }}
      onWatch={onWatch}
      onStopWatching={vi.fn()}
      onFocus={onFocus}
      onPointerEnter={vi.fn()}
      onPointerLeave={vi.fn()}
    />
  )
  return { onWatch, onFocus }
}

describe('LiveHoverCard', () => {
  it('a click on the picture of a live I watch puts it on the stage', () => {
    const { onWatch, onFocus } = renderCard({ watching: true })
    fireEvent.click(screen.getByTestId('live-hover-picture'))
    expect(onFocus).toHaveBeenCalledTimes(1)
    expect(onWatch).not.toHaveBeenCalled()
  })

  it('a click on the picture of a live I do not watch starts watching it', () => {
    const { onWatch, onFocus } = renderCard({})
    fireEvent.click(screen.getByTestId('live-hover-picture'))
    expect(onWatch).toHaveBeenCalledTimes(1)
    expect(onFocus).not.toHaveBeenCalled()
  })

  it('my own live: the picture puts it on the stage', () => {
    const { onFocus } = renderCard({ isSelf: true })
    fireEvent.keyDown(screen.getByTestId('live-hover-picture'), { key: 'Enter' })
    expect(onFocus).toHaveBeenCalledTimes(1)
  })
})
