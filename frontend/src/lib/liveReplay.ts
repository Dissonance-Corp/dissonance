import { KEY_EVERY_US, ReplayBuffer, type ReplayPacket, type ReplaySlice } from '@/lib/replayBuffer'

/**
 * "Clipar": while a live is on my screen, its last seconds are kept, already encoded, so a click
 * saves them as a video (WebM: VP9 and Opus). Everything stays on this computer: the frames come
 * from the track I already receive, nothing is sent or stored anywhere until I choose to.
 *
 * The picture is scaled to at most 1280×720 and 30 frames per second, and encoded with a key frame
 * every 2 s, in VP9 (under half the size of VP8 for the same look; VP8 where VP9 can't be encoded). The sound is the call's
 * (`replayAudio.ts`): everyone's mic, the live's sound and the soundboard.
 */

/** Largest picture kept. */
export const MAX_WIDTH = 1280
export const MAX_HEIGHT = 720
const FRAME_US = 1_000_000 / 30
/**
 * VP9 at 1.2 Mbit/s: measured on 10 s of a game-like picture at 720p (PSNR against the
 * original frames), it is under half the size of VP8 at 2.5 Mbit/s (4.0–4.6 MB against 9.4 MB
 * for 30 s) and a little sharper (36.5 against 35.8 dB). VP9's constant-quality mode was tried
 * and dropped: in the browser's real-time encoder it hardly saves and balloons on fine detail.
 */
const VP9_BITRATE = 1_200_000
/** Where VP9 can't be encoded. */
const VP8_BITRATE = 2_500_000

export type ClipCodec = 'vp9' | 'vp8'

/** The encoder settings, best first. */
export function encoderChoices(width: number, height: number): { config: VideoEncoderConfig; codec: ClipCodec }[] {
  const base = { width, height, framerate: 30, latencyMode: 'realtime' as const }
  return [
    { config: { ...base, codec: 'vp09.00.10.08', bitrate: VP9_BITRATE, bitrateMode: 'variable' }, codec: 'vp9' },
    { config: { ...base, codec: 'vp8', bitrate: VP8_BITRATE }, codec: 'vp8' },
  ]
}

async function bestEncoder(width: number, height: number, only?: ClipCodec) {
  const choices = encoderChoices(width, height).filter((c) => !only || c.codec === only)
  for (const choice of choices) {
    const supported = await VideoEncoder.isConfigSupported(choice.config).catch(() => null)
    if (supported?.supported) return choice
  }
  return choices[choices.length - 1]
}
const AUDIO_BITRATE = 128_000

// MediaStreamTrackProcessor is not in TypeScript's DOM types yet.
interface TrackProcessor<T> {
  readable: ReadableStream<T>
}
type TrackProcessorConstructor = new <T>(init: { track: MediaStreamTrack }) => TrackProcessor<T>

function trackProcessor(): TrackProcessorConstructor | null {
  const ctor = (globalThis as unknown as { MediaStreamTrackProcessor?: TrackProcessorConstructor }).MediaStreamTrackProcessor
  return ctor ?? null
}

/** Whether this browser can keep a replay (Chromium, so the desktop app and Chrome/Edge). */
export function replaySupported(): boolean {
  return (
    trackProcessor() !== null &&
    typeof VideoEncoder !== 'undefined' &&
    typeof AudioEncoder !== 'undefined' &&
    typeof OffscreenCanvas !== 'undefined'
  )
}

/** The size the picture is kept at: the live's shape, scaled down to fit 1280×720, even sides. */
export function keptSize(width: number, height: number): { width: number; height: number } {
  const scale = Math.min(1, MAX_WIDTH / width, MAX_HEIGHT / height)
  const even = (n: number) => Math.max(2, Math.round((n * scale) / 2) * 2)
  return { width: even(width), height: even(height) }
}

export interface LiveRecorder {
  /** Seconds kept so far (up to 30). */
  seconds(): number
  /** The kept seconds as a WebM file, or null when there is no picture yet. */
  clip(): Promise<Blob | null>
  stop(): void
}

/** Starts keeping the last seconds of `video` (and its `audio`, when the live has sound). */
export function startReplay(video: MediaStreamTrack, audio: MediaStreamTrack | null, options: { only?: ClipCodec } = {}): LiveRecorder {
  const Found = trackProcessor()
  if (!Found) throw new Error('replay not supported')
  const Processor: TrackProcessorConstructor = Found
  const buffer = new ReplayBuffer()
  const t0 = performance.now()
  const nowUs = () => Math.round((performance.now() - t0) * 1000)
  let stopped = false
  let videoConfig: VideoDecoderConfig | undefined
  let videoCodec: ClipCodec = 'vp8'
  let audioConfig: AudioDecoderConfig | undefined
  const readers: ReadableStreamDefaultReader<unknown>[] = []

  const keep = (push: (p: ReplayPacket) => void) => (chunk: EncodedVideoChunk | EncodedAudioChunk) => {
    const data = new Uint8Array(chunk.byteLength)
    chunk.copyTo(data)
    push({ data, timestamp: chunk.timestamp, duration: chunk.duration ?? 0, key: chunk.type === 'key' })
  }

  // --- Picture ---------------------------------------------------------------------------
  const videoEncoder = new VideoEncoder({
    output: (chunk, meta) => {
      if (meta?.decoderConfig) videoConfig = meta.decoderConfig
      keep((p) => buffer.pushVideo({ ...p, duration: p.duration || FRAME_US }))(chunk)
    },
    error: (e) => console.warn('[Dissonance:Replay] video encoder:', e),
  })
  let canvas: OffscreenCanvas | null = null
  let ctx: OffscreenCanvasRenderingContext2D | null = null
  let lastFrame = -Infinity
  let lastKey = -Infinity

  async function readVideo() {
    const reader = new Processor<VideoFrame>({ track: video }).readable.getReader()
    readers.push(reader as ReadableStreamDefaultReader<unknown>)
    for (;;) {
      const { value: frame, done } = await reader.read()
      if (done || !frame) return
      const ts = nowUs()
      // 30 per second at most, and none while the encoder is behind.
      if (stopped || ts - lastFrame < FRAME_US * 0.9 || videoEncoder.encodeQueueSize > 4) {
        frame.close()
        continue
      }
      lastFrame = ts
      if (!canvas) {
        const size = keptSize(frame.displayWidth, frame.displayHeight)
        canvas = new OffscreenCanvas(size.width, size.height)
        ctx = canvas.getContext('2d', { alpha: false })
        const choice = await bestEncoder(size.width, size.height, options.only)
        videoCodec = choice.codec
        videoEncoder.configure(choice.config)
      }
      // The received size changes with the network (and the window): it is always fitted, centred.
      const scale = Math.min(canvas.width / frame.displayWidth, canvas.height / frame.displayHeight)
      const w = frame.displayWidth * scale
      const h = frame.displayHeight * scale
      ctx!.fillStyle = '#000'
      ctx!.fillRect(0, 0, canvas.width, canvas.height)
      ctx!.drawImage(frame, (canvas.width - w) / 2, (canvas.height - h) / 2, w, h)
      frame.close()
      const out = new VideoFrame(canvas, { timestamp: ts, duration: FRAME_US })
      const keyFrame = ts - lastKey >= KEY_EVERY_US
      if (keyFrame) lastKey = ts
      videoEncoder.encode(out, { keyFrame })
      out.close()
    }
  }

  // --- Sound -----------------------------------------------------------------------------
  const audioEncoder = new AudioEncoder({
    output: (chunk, meta) => {
      if (meta?.decoderConfig) audioConfig = meta.decoderConfig
      keep((p) => buffer.pushAudio(p))(chunk)
    },
    error: (e) => console.warn('[Dissonance:Replay] audio encoder:', e),
  })
  let audioNext: number | null = null

  async function readAudio(track: MediaStreamTrack) {
    const reader = new Processor<AudioData>({ track }).readable.getReader()
    readers.push(reader as ReadableStreamDefaultReader<unknown>)
    for (;;) {
      const { value: data, done } = await reader.read()
      if (done || !data) return
      if (stopped || data.numberOfChannels > 2) {
        data.close()
        continue
      }
      if (audioEncoder.state === 'unconfigured') {
        audioEncoder.configure({ codec: 'opus', sampleRate: data.sampleRate, numberOfChannels: data.numberOfChannels, bitrate: AUDIO_BITRATE })
      }
      // The sound's own clock runs apart from the picture's: it is placed on the shared clock,
      // continuous, and moved again only when it drifts (a gap in the stream).
      const now = nowUs()
      if (audioNext === null || Math.abs(now - audioNext) > 200_000) audioNext = now
      const restamped = restamp(data, audioNext)
      audioNext += (data.numberOfFrames / data.sampleRate) * 1_000_000
      data.close()
      audioEncoder.encode(restamped)
      restamped.close()
    }
  }

  readVideo().catch((e) => console.warn('[Dissonance:Replay] picture stopped:', e))
  if (audio) readAudio(audio).catch((e) => console.warn('[Dissonance:Replay] sound stopped:', e))

  return {
    seconds: () => buffer.slice()?.seconds ?? 0,
    async clip() {
      const slice = buffer.slice()
      if (!slice || !videoConfig) return null
      return muxClip(slice, videoConfig, slice.audio.length > 0 ? audioConfig : undefined, videoCodec)
    },
    stop() {
      if (stopped) return
      stopped = true
      for (const r of readers) r.cancel().catch(() => {})
      for (const enc of [videoEncoder, audioEncoder]) {
        if (enc.state !== 'closed') enc.close()
      }
      buffer.clear()
    },
  }
}

/** A copy of `data` with another timestamp (AudioData's timestamp can't be changed in place). */
function restamp(data: AudioData, timestamp: number): AudioData {
  const planar = data.format?.endsWith('-planar') ?? false
  const planes = planar ? data.numberOfChannels : 1
  const sizes = Array.from({ length: planes }, (_, i) => data.allocationSize({ planeIndex: i }))
  const bytes = new Uint8Array(sizes.reduce((a, b) => a + b, 0))
  let offset = 0
  for (let i = 0; i < planes; i++) {
    data.copyTo(bytes.subarray(offset, offset + sizes[i]), { planeIndex: i })
    offset += sizes[i]
  }
  return new AudioData({
    format: data.format!,
    sampleRate: data.sampleRate,
    numberOfFrames: data.numberOfFrames,
    numberOfChannels: data.numberOfChannels,
    timestamp,
    data: bytes,
  })
}

/** Writes a slice as a WebM file. Mediabunny is loaded only now, the first time someone clips. */
export async function muxClip(
  slice: ReplaySlice,
  video: VideoDecoderConfig,
  audio?: AudioDecoderConfig,
  codec: ClipCodec = 'vp8'
): Promise<Blob> {
  const mb = await import('mediabunny')
  const target = new mb.BufferTarget()
  const output = new mb.Output({ format: new mb.WebMOutputFormat(), target })
  const videoSource = new mb.EncodedVideoPacketSource(codec)
  output.addVideoTrack(videoSource, { frameRate: 30 })
  const audioSource = audio ? new mb.EncodedAudioPacketSource('opus') : null
  if (audioSource) output.addAudioTrack(audioSource)
  await output.start()

  // Both tracks in time order, each in its own order.
  const packets = [
    ...slice.video.map((p) => ({ p, kind: 'video' as const })),
    ...(audioSource ? slice.audio.map((p) => ({ p, kind: 'audio' as const })) : []),
  ].sort((a, b) => a.p.timestamp - b.p.timestamp)
  let firstVideo = true
  let firstAudio = true
  for (const { p, kind } of packets) {
    const packet = new mb.EncodedPacket(p.data, p.key ? 'key' : 'delta', p.timestamp / 1e6, p.duration / 1e6)
    if (kind === 'video') {
      await videoSource.add(packet, firstVideo ? { decoderConfig: video } : undefined)
      firstVideo = false
    } else {
      await audioSource!.add(packet, firstAudio ? { decoderConfig: audio! } : undefined)
      firstAudio = false
    }
  }
  await output.finalize()
  return new Blob([target.buffer!], { type: 'video/webm' })
}
