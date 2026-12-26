import { describe, it, expect, vi, beforeEach } from 'vitest'
import { render, screen } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'
import { VoiceControlsBar } from './VoiceControlsBar'
import { useAudioSettingsStore } from '@/stores/audioSettingsStore'

const voice = vi.hoisted(() => ({
  state: {} as Record<string, unknown>,
}))

vi.mock('@/hooks/useVoice', () => ({ useVoice: () => voice.state }))
vi.mock('@/hooks/useServers', () => ({ useServerDetail: () => ({ data: { name: 'Casa' } }) }))
vi.mock('@/components/voice/VoicePing', () => ({ VoicePing: () => null }))
vi.mock('@/components/voice/VoiceWave', () => ({ VoiceWave: () => <canvas data-testid="voice-wave" /> }))

function renderBar(overrides: Record<string, unknown> = {}) {
  voice.state = {
    isConnected: true,
    isConnecting: false,
    activeChannelId: 'v',
    activeServerId: 's1',
    activeChannelName: 'Makeikys',
    isVideoEnabled: false,
    isScreenSharing: false,
    canVideo: true,
    currentRoom: null,
    leaveVoice: vi.fn(),
    toggleVideo: vi.fn(),
    toggleScreenShare: vi.fn(),
    ...overrides,
  }
  return render(
    <MemoryRouter>
      <VoiceControlsBar />
    </MemoryRouter>
  )
}

describe('VoiceControlsBar video permission', () => {
  beforeEach(() => {
    voice.state = {}
  })

  it('enables camera and screen sharing when the roles allow video', () => {
    renderBar()

    expect((screen.getByRole('button', { name: 'Ligar Câmera' }) as HTMLButtonElement).disabled).toBe(false)
    expect((screen.getByRole('button', { name: 'Compartilhar Tela' }) as HTMLButtonElement).disabled).toBe(false)
  })

  it('disables camera and screen sharing without the video permission and says why', () => {
    renderBar({ canVideo: false })

    const camera = screen.getByRole('button', { name: 'Ligar Câmera' }) as HTMLButtonElement
    expect(camera.disabled).toBe(true)
    expect(camera.title).toMatch(/não permitem vídeo/)
    expect((screen.getByRole('button', { name: 'Compartilhar Tela' }) as HTMLButtonElement).disabled).toBe(true)
  })

  it('still lets a running share be stopped', () => {
    renderBar({ canVideo: false, isScreenSharing: true })

    const stop = screen.getAllByRole('button', { name: 'Parar Compartilhamento' })
    expect(stop.every((b) => !(b as HTMLButtonElement).disabled)).toBe(true)
  })

  it('the live key shows a crossed-out screen while live', () => {
    const { unmount } = renderBar()
    expect(screen.queryByTestId('stop-live-icon')).toBeNull()
    unmount()

    renderBar({ isScreenSharing: true })
    const key = screen.getAllByRole('button', { name: 'Parar Compartilhamento' }).find((b) => b.querySelector('[data-testid="stop-live-icon"]'))
    expect(key).toBeTruthy()
  })
})

describe('VoiceControlsBar voice track', () => {
  it('shows my voice track unless I turned it off in Voz & Vídeo', () => {
    useAudioSettingsStore.setState({ showVoiceWave: true })
    const { unmount } = renderBar()
    expect(screen.getByTestId('voice-wave')).toBeTruthy()
    unmount()

    useAudioSettingsStore.setState({ showVoiceWave: false })
    renderBar()
    expect(screen.queryByTestId('voice-wave')).toBeNull()
  })
})

describe('VoiceControlsBar loading feedback', () => {
  it('shows a spinner and blocks the share button while the screen share starts', () => {
    const { container } = renderBar({ isStartingScreenShare: true })

    const button = screen.getByRole('button', { name: 'Iniciando o compartilhamento' }) as HTMLButtonElement
    expect(button.disabled).toBe(true)
    expect(button.getAttribute('aria-busy')).toBe('true')
    expect(button.querySelector('.animate-spin')).not.toBeNull()
    // The camera button is not affected.
    expect(screen.getByRole('button', { name: 'Ligar Câmera' }).querySelector('.animate-spin')).toBeNull()
    expect(container.querySelectorAll('.animate-spin')).toHaveLength(1)
  })

  it('shows a spinner and blocks the camera button while the camera starts', () => {
    renderBar({ isStartingVideo: true })

    const button = screen.getByRole('button', { name: 'Ligando a câmera' }) as HTMLButtonElement
    expect(button.disabled).toBe(true)
    expect(button.getAttribute('aria-busy')).toBe('true')
    expect(button.querySelector('.animate-spin')).not.toBeNull()
    expect(screen.getByRole('button', { name: 'Compartilhar Tela' }).querySelector('.animate-spin')).toBeNull()
  })

  it('shows no spinner when nothing is starting', () => {
    const { container } = renderBar()

    expect(container.querySelector('.animate-spin')).toBeNull()
  })
})
