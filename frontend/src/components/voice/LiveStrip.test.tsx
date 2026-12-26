import { describe, it, expect, vi, beforeEach } from 'vitest'
import { fireEvent, render, screen } from '@testing-library/react'

const live = vi.hoisted(() => ({
  applyLiveSettings: vi.fn(),
  setLiveAudio: vi.fn(),
  switchLiveSource: vi.fn(),
  clearMyLiveDrawings: vi.fn(),
}))
vi.mock('@/hooks/useVoice', () => live)

import { LiveStrip } from './LiveStrip'
import { useLiveStore } from '@/stores/liveStore'

beforeEach(() => {
  Object.values(live).forEach((fn) => fn.mockReset())
  useLiveStore.setState({
    fps: 30,
    hint: 'motion',
    startedAt: Date.now() - 724_000,
    surface: 'monitor',
    hasAudio: true,
    audioOn: true,
  })
})

describe('LiveStrip', () => {
  it('shows the elapsed time, what is shared and its sound', () => {
    render(<LiveStrip onStop={() => {}} />)
    expect(screen.getByText('12:04')).toBeTruthy()
    expect(screen.getByText(/Tela inteira · 720p · 30fps/)).toBeTruthy()
    expect(screen.getByRole('img', { name: 'Com som' })).toBeTruthy()
  })

  it('shows a muted speaker when the screen sound is off or was not shared', () => {
    useLiveStore.setState({ audioOn: false })
    render(<LiveStrip onStop={() => {}} />)
    expect(screen.getByRole('img', { name: 'Sem som' })).toBeTruthy()
  })

  it('applies a new frame rate to the running live, and offers nothing above 30 fps or 720p', () => {
    render(<LiveStrip onStop={() => {}} />)
    fireEvent.click(screen.getByRole('button', { name: 'Opções da transmissão' }))
    expect(screen.queryByRole('radio', { name: '60 fps' })).toBeNull()
    expect(screen.queryByRole('radio', { name: '1080p' })).toBeNull()
    fireEvent.click(screen.getByRole('radio', { name: '15 fps' }))

    expect(useLiveStore.getState().fps).toBe(15)
    expect(live.applyLiveSettings).toHaveBeenCalled()
  })

  it('turns the screen sound off and stops the live from the menu', () => {
    const onStop = vi.fn()
    render(<LiveStrip onStop={onStop} />)
    fireEvent.click(screen.getByRole('button', { name: 'Opções da transmissão' }))

    fireEvent.click(screen.getByRole('switch', { name: /Som da tela/ }))
    expect(live.setLiveAudio).toHaveBeenCalledWith(false)

    fireEvent.click(screen.getByRole('button', { name: 'Parar transmissão' }))
    expect(onStop).toHaveBeenCalled()
  })

  it('picks how long pen strokes stay, only while everyone may draw', () => {
    useLiveStore.setState({ liveDrawPolicy: 'all', liveDrawFade: 0 })
    render(<LiveStrip onStop={() => {}} />)
    fireEvent.click(screen.getByRole('button', { name: 'Opções da transmissão' }))
    expect(screen.getByText('Os riscos de pincel ficam até alguém apagar. O laser some sozinho.')).toBeTruthy()

    fireEvent.click(screen.getByRole('radio', { name: '30 s' }))
    expect(useLiveStore.getState().liveDrawFade).toBe(30)
    expect(screen.getByText('Cada risco de pincel some sozinho 30 s depois de feito.')).toBeTruthy()

    fireEvent.click(screen.getByRole('radio', { name: 'Só laser' }))
    expect(screen.queryByRole('radio', { name: '30 s' })).toBeNull()
  })
})
