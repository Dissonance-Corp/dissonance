import { describe, it, expect, vi, beforeEach } from 'vitest'
import { fireEvent, render, screen } from '@testing-library/react'
import { MemoryRouter, Route, Routes, useLocation } from 'react-router-dom'
import type { Track } from 'livekit-client'
import { FloatingLive } from './FloatingLive'
import { useVoiceStore, type VoiceParticipant } from '@/stores/voiceStore'

const attach = vi.fn()
const detach = vi.fn()
const screenTrack = { attach, detach } as unknown as Track

function participant(over: Partial<VoiceParticipant>): VoiceParticipant {
  return {
    identity: 'u2',
    name: 'Ana',
    isLocal: false,
    isSpeaking: false,
    isMuted: false,
    isDeafened: false,
    isVideoEnabled: false,
    isScreenSharing: true,
    screenTrack,
    ...over,
  }
}

function Where() {
  return <p data-testid="where">{useLocation().pathname}</p>
}

function renderAt(path: string) {
  return render(
    <MemoryRouter initialEntries={[path]}>
      <Routes>
        <Route path="*" element={<><FloatingLive /><Where /></>} />
      </Routes>
    </MemoryRouter>,
  )
}

beforeEach(() => {
  attach.mockReset()
  detach.mockReset()
  useVoiceStore.setState({
    isConnected: true,
    activeChannelId: 'v1',
    activeServerId: 's1',
    activeChannelName: 'Sala de voz',
    focusSharerId: null,
    participants: [participant({}), participant({ identity: 'me', name: 'Eu', isLocal: true, screenTrack: undefined, isScreenSharing: false })],
  })
})

describe('FloatingLive', () => {
  it('aparece com a live de outra pessoa quando você está em outra tela', () => {
    renderAt('/app/servers/s1/channels/text1')
    expect(screen.getByTestId('floating-live')).toBeTruthy()
    expect(screen.getByText('Ana')).toBeTruthy()
    expect(screen.getByText('Sala de voz')).toBeTruthy()
    expect(attach).toHaveBeenCalledTimes(1)
  })

  it('aparece também nas telas fora de servidores', () => {
    renderAt('/app/dm/c1')
    expect(screen.getByTestId('floating-live')).toBeTruthy()
  })

  it('não aparece dentro do canal de voz da live', () => {
    renderAt('/app/servers/s1/channels/v1')
    expect(screen.queryByTestId('floating-live')).toBeNull()
  })

  it('não aparece sem live, fora da chamada, ou só com a sua própria tela', () => {
    useVoiceStore.setState({ participants: [participant({ isLocal: true })] })
    const own = renderAt('/app/dm/c1')
    expect(screen.queryByTestId('floating-live')).toBeNull()
    own.unmount()

    useVoiceStore.setState({ participants: [participant({})], isConnected: false })
    renderAt('/app/dm/c1')
    expect(screen.queryByTestId('floating-live')).toBeNull()
  })

  it('volta para a chamada e pede o foco na live', () => {
    renderAt('/app/dm/c1')
    fireEvent.click(screen.getByRole('button', { name: 'Voltar para a chamada' }))

    expect(screen.getByTestId('where').textContent).toBe('/app/servers/s1/channels/v1')
    expect(useVoiceStore.getState().focusSharerId).toBe('u2')
  })

  it('um clique na própria live também volta para ela na chamada', () => {
    renderAt('/app/dm/c1')
    fireEvent.click(screen.getByTestId('floating-live'))

    expect(screen.getByTestId('where').textContent).toBe('/app/servers/s1/channels/v1')
    expect(useVoiceStore.getState().focusSharerId).toBe('u2')
  })

  it('fecha a live e só volta quando outra live começa', () => {
    renderAt('/app/dm/c1')
    fireEvent.click(screen.getByRole('button', { name: 'Fechar a live' }))
    expect(screen.queryByTestId('floating-live')).toBeNull()
    expect(detach).toHaveBeenCalled()
  })
})
