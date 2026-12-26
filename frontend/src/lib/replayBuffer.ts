/**
 * The last seconds of a live, already encoded, kept in memory for "Clipar" (`liveReplay.ts`).
 * Video and sound are kept apart, in arrival order, on one clock (microseconds). Old packets
 * fall off the front; the video always starts on a key frame, so a clip can start there.
 */

export interface ReplayPacket {
  data: Uint8Array
  /** Microseconds, on the recorder's clock (shared by video and sound). */
  timestamp: number
  duration: number
  key: boolean
}

/** What a clip holds: both tracks moved so the first video frame is at 0. */
export interface ReplaySlice {
  video: ReplayPacket[]
  audio: ReplayPacket[]
  /** Seconds, from the first video frame to the end of the last packet. */
  seconds: number
}

/** How much a clip holds. */
export const CLIP_SECONDS = 30
/** A key frame this often, so a clip starts at most this late in its window. */
export const KEY_EVERY_US = 2_000_000

export class ReplayBuffer {
  private video: ReplayPacket[] = []
  private audio: ReplayPacket[] = []

  /** Kept: the clip's length plus one key frame interval, so a full clip always fits. */
  constructor(private readonly keepUs = (CLIP_SECONDS * 1_000_000) + KEY_EVERY_US) {}

  pushVideo(packet: ReplayPacket) {
    // A buffer that starts mid-picture can't be decoded: wait for a key frame.
    if (this.video.length === 0 && !packet.key) return
    this.video.push(packet)
    this.prune(packet.timestamp)
  }

  pushAudio(packet: ReplayPacket) {
    this.audio.push(packet)
    this.prune(packet.timestamp)
  }

  get empty() {
    return this.video.length === 0
  }

  /** Bytes held (the memory it costs). */
  get bytes() {
    let n = 0
    for (const p of this.video) n += p.data.byteLength
    for (const p of this.audio) n += p.data.byteLength
    return n
  }

  clear() {
    this.video = []
    this.audio = []
  }

  /** Drops what is older than the window, keeping the video starting on a key frame. */
  private prune(nowUs: number) {
    const oldest = nowUs - this.keepUs
    // The latest key frame at or before `oldest`: everything before it can go.
    let cut = 0
    for (let i = 0; i < this.video.length; i++) {
      if (this.video[i].timestamp > oldest) break
      if (this.video[i].key) cut = i
    }
    if (cut > 0) this.video = this.video.slice(cut)
    // Sound is kept from where the picture starts (or the window, before the first key frame).
    const audioFrom = this.video[0]?.timestamp ?? oldest
    const audioCut = this.audio.findIndex((p) => p.timestamp >= audioFrom)
    if (audioCut > 0) this.audio = this.audio.slice(audioCut)
    else if (audioCut === -1) this.audio = []
  }

  /**
   * The last `seconds` (or a little more: from the key frame just before the window),
   * moved to start at 0. Null while there is no picture yet.
   */
  slice(seconds = CLIP_SECONDS): ReplaySlice | null {
    if (this.video.length === 0) return null
    const last = this.video[this.video.length - 1]
    const end = last.timestamp + last.duration
    const from = end - seconds * 1_000_000
    let start = 0
    for (let i = 0; i < this.video.length; i++) {
      if (this.video[i].timestamp > from) break
      if (this.video[i].key) start = i
    }
    const video = this.video.slice(start)
    const zero = video[0].timestamp
    const audio = this.audio.filter((p) => p.timestamp >= zero && p.timestamp < end)
    const move = (p: ReplayPacket) => ({ ...p, timestamp: p.timestamp - zero })
    return { video: video.map(move), audio: audio.map(move), seconds: (end - zero) / 1_000_000 }
  }
}
