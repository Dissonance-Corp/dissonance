import { describe, it, expect, vi, beforeEach } from 'vitest'
import { render, screen, fireEvent } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { AudioPlayer, VideoPlayer } from './MediaPlayers'
import { formatMediaTime } from '@/lib/mediaTime'

const audio = { id: 'a1', url: '/uploads/a1.mp3', filename: 'voz.mp3', size: 1024, contentType: 'audio/mpeg' }
const video = { id: 'v1', url: '/uploads/v1.mp4', filename: 'clipe.mp4', size: 4096, contentType: 'video/mp4' }

describe('formatMediaTime', () => {
  it('m:ss, h:mm:ss from an hour, 0:00 when unknown', () => {
    expect(formatMediaTime(0)).toBe('0:00')
    expect(formatMediaTime(7.9)).toBe('0:07')
    expect(formatMediaTime(83)).toBe('1:23')
    expect(formatMediaTime(3725)).toBe('1:02:05')
    expect(formatMediaTime(Infinity)).toBe('0:00')
    expect(formatMediaTime(NaN)).toBe('0:00')
  })
})

describe('AudioPlayer', () => {
  beforeEach(() => {
    // jsdom has no media playback: play/pause fire the events a browser would.
    vi.spyOn(HTMLMediaElement.prototype, 'play').mockImplementation(function (this: HTMLMediaElement) {
      Object.defineProperty(this, 'paused', { value: false, configurable: true })
      this.dispatchEvent(new Event('play'))
      return Promise.resolve()
    })
    vi.spyOn(HTMLMediaElement.prototype, 'pause').mockImplementation(function (this: HTMLMediaElement) {
      Object.defineProperty(this, 'paused', { value: true, configurable: true })
      this.dispatchEvent(new Event('pause'))
    })
  })

  it('name, size, download and the controls', () => {
    const { container } = render(<AudioPlayer attachment={audio} size="1 KB" />)
    expect(screen.getByRole('link', { name: 'voz.mp3' }).getAttribute('href')).toBe(audio.url)
    expect(screen.getByText('1 KB')).toBeTruthy()
    expect(container.querySelector('audio')?.getAttribute('src')).toBe(audio.url)
    expect(screen.getByRole('button', { name: 'Reproduzir' })).toBeTruthy()
    expect(screen.getByRole('slider', { name: 'Posição' })).toBeTruthy()
    expect(screen.getByRole('slider', { name: 'Volume' })).toBeTruthy()
  })

  it('play turns into pause; the clock shows the length once known', async () => {
    const { container } = render(<AudioPlayer attachment={audio} size="1 KB" />)
    const el = container.querySelector('audio')!
    Object.defineProperty(el, 'duration', { value: 83, configurable: true })
    fireEvent.loadedMetadata(el)
    expect(screen.getByText('0:00 / 1:23')).toBeTruthy()
    await userEvent.click(screen.getByRole('button', { name: 'Reproduzir' }))
    expect(screen.getByRole('button', { name: 'Pausar' })).toBeTruthy()
    await userEvent.click(screen.getByRole('button', { name: 'Pausar' }))
    expect(screen.getByRole('button', { name: 'Reproduzir' })).toBeTruthy()
  })

  it('starting a second player pauses the first', async () => {
    const { container } = render(
      <>
        <AudioPlayer attachment={audio} size="1 KB" />
        <AudioPlayer attachment={{ ...audio, id: 'a2', url: '/uploads/a2.mp3', filename: 'outra.mp3' }} size="1 KB" />
      </>
    )
    const [first, second] = container.querySelectorAll('audio')
    const [play1, play2] = screen.getAllByRole('button', { name: 'Reproduzir' })
    await userEvent.click(play1)
    expect(first.paused).toBe(false)
    await userEvent.click(play2)
    expect(first.paused).toBe(true)
    expect(second.paused).toBe(false)
  })

  it('mute button silences it', async () => {
    const { container } = render(<AudioPlayer attachment={audio} size="1 KB" />)
    await userEvent.click(screen.getByRole('button', { name: 'Silenciar' }))
    expect(container.querySelector('audio')!.muted).toBe(true)
    expect(screen.getByRole('button', { name: 'Ativar som' })).toBeTruthy()
  })
})

describe('VideoPlayer', () => {
  it('the browser controls on our file', () => {
    const { container } = render(<VideoPlayer attachment={video} />)
    const el = container.querySelector('video')!
    expect(el.getAttribute('src')).toBe(video.url)
    expect(el.hasAttribute('controls')).toBe(true)
    expect(el.getAttribute('preload')).toBe('metadata')
  })
})
