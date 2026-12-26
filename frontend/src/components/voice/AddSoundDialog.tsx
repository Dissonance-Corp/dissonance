/**
 * "Novo som": pick an audio file, see its waveform, keep a stretch of up to 10 s,
 * choose an emoji, a name and a volume. The stretch is cut in the browser (WAV);
 * a file that already fits is uploaded as it is.
 */

import { useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from 'react'
import { useTranslation } from 'react-i18next'
import * as Dialog from '@radix-ui/react-dialog'
import * as Popover from '@radix-ui/react-popover'
import { Pause, Play, Scissors, Smile, Upload, X } from 'lucide-react'
import { uploadSoundFile, useCreateSound } from '@/hooks/useSounds'
import { EMOJI_CATEGORIES } from '@/lib/emojiCategories'
import {
  MAX_SOUND_SECONDS,
  clampSelection,
  computePeaks,
  decodeAudioFile,
  formatSeconds,
  initialSelection,
  trimToWav,
  type Selection,
} from '@/lib/audioTrim'
import { translateApiError } from '@/lib/apiErrors'
import { VolumeSlider } from '@/components/ui/VolumeSlider'
import { toast } from '@/stores/toastStore'

/** The original file can be longer: only the chosen stretch is uploaded. */
const MAX_SOURCE_BYTES = 20 * 1024 * 1024
/** Uploaded as it is when it already fits (keeps MP3/OGG small). */
const MAX_UPLOAD_BYTES = 2 * 1024 * 1024
// No OGG: it is often Opus (WhatsApp voice notes, for one), which the native
// desktop client can't decode. Those go through trimToWav like any other format.
const UPLOADABLE = ['audio/mpeg', 'audio/wav']
const BARS = 96

interface Loaded {
  file: File
  buffer: AudioBuffer
  peaks: number[]
}

export function AddSoundDialog({ serverId, onClose }: { serverId: string; onClose: () => void }) {
  const { t } = useTranslation()
  const createSound = useCreateSound()
  const [loaded, setLoaded] = useState<Loaded | null>(null)
  const [decoding, setDecoding] = useState(false)
  const [sel, setSel] = useState<Selection>({ start: 0, end: 0 })
  const [name, setName] = useState('')
  const [emoji, setEmoji] = useState<string | null>(null)
  const [volume, setVolume] = useState(100)
  const [problem, setProblem] = useState<string | null>(null)
  const [saving, setSaving] = useState(false)
  const inputRef = useRef<HTMLInputElement>(null)
  const preview = usePreview(loaded?.buffer ?? null)

  async function pick(f: File | undefined) {
    if (!f) return
    setProblem(null)
    if (!f.type.startsWith('audio/')) return setProblem(t('sound.pickAudio'))
    if (f.size > MAX_SOURCE_BYTES) return setProblem(t('sound.tooBig'))
    setDecoding(true)
    try {
      const buffer = await decodeAudioFile(f)
      preview.stop()
      setLoaded({ file: f, buffer, peaks: computePeaks(buffer.getChannelData(0), BARS) })
      setSel(initialSelection(buffer.duration))
      if (!name) setName(f.name.replace(/\.[^.]+$/, '').slice(0, 32))
    } catch {
      setProblem(t('sound.readFailed'))
    } finally {
      setDecoding(false)
    }
  }

  async function save() {
    if (!loaded || !name.trim()) return
    preview.stop()
    setSaving(true)
    try {
      const { file, buffer } = loaded
      const whole = sel.start <= 0.01 && sel.end >= buffer.duration - 0.01
      const fits = whole && buffer.duration <= MAX_SOUND_SECONDS + 0.05 && file.size <= MAX_UPLOAD_BYTES
      const upload = fits && UPLOADABLE.includes(file.type) ? file : trimToWav(buffer, sel, name.trim())
      const url = await uploadSoundFile(upload)
      await createSound.mutateAsync({ serverId, attrs: { name: name.trim(), emoji, url, volume: volume / 100 } })
      toast.success(t('sound.added', { name: name.trim() }))
      onClose()
    } catch (err) {
      toast.error(
        t('sound.addFailed'),
        translateApiError(err instanceof Error ? err.message : null, t('common.tryAgainSentence'))
      )
    } finally {
      setSaving(false)
    }
  }

  const length = sel.end - sel.start

  return (
    <Dialog.Root
      open
      onOpenChange={(o) => {
        if (!o) {
          preview.stop()
          onClose()
        }
      }}
    >
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[70] bg-black/70" />
        <Dialog.Content
          aria-describedby={undefined}
          className="fixed z-[70] left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 w-[min(94vw,28rem)] max-h-[92dvh] overflow-y-auto rounded-2xl border border-border bg-bg-primary p-5 text-text-primary shadow-2xl outline-none"
        >
          <div className="flex items-center justify-between">
            <Dialog.Title className="text-base font-bold">{t('sound.new')}</Dialog.Title>
            <Dialog.Close
              aria-label={t('common.close')}
              className="flex size-8 items-center justify-center rounded-md text-text-secondary hover:bg-bg-surface hover:text-white cursor-pointer"
            >
              <X size={18} />
            </Dialog.Close>
          </div>

          <input
            ref={inputRef}
            type="file"
            accept="audio/*"
            className="hidden"
            onChange={(e) => {
              pick(e.target.files?.[0])
              e.target.value = ''
            }}
          />

          {!loaded ? (
            <button
              type="button"
              onClick={() => inputRef.current?.click()}
              onDragOver={(e) => e.preventDefault()}
              onDrop={(e) => {
                e.preventDefault()
                pick(e.dataTransfer.files?.[0])
              }}
              disabled={decoding}
              className="mt-4 flex w-full flex-col items-center justify-center gap-1.5 rounded-xl border-2 border-dashed border-border px-4 py-7 text-center transition-colors hover:border-brand/70 hover:bg-brand/5 cursor-pointer disabled:cursor-wait"
            >
              <Upload size={22} className="text-text-muted" />
              <span className="text-sm font-semibold">{t(decoding ? 'sound.reading' : 'sound.choose')}</span>
              <span className="text-xs text-text-muted">{t('sound.anyLength', { s: MAX_SOUND_SECONDS })}</span>
            </button>
          ) : (
            <div className="mt-4 rounded-xl border border-border/60 bg-bg-column p-3">
              <div className="flex items-center justify-between gap-2">
                <p className="min-w-0 truncate text-xs font-semibold text-text-normal">{loaded.file.name}</p>
                <button
                  type="button"
                  onClick={() => inputRef.current?.click()}
                  className="shrink-0 text-[11px] font-semibold text-text-brand hover:text-white cursor-pointer"
                >
                  {t('sound.changeFile')}
                </button>
              </div>

              <Waveform
                peaks={loaded.peaks}
                duration={loaded.buffer.duration}
                sel={sel}
                playhead={preview.position}
                onChange={(next, moved) => setSel(clampSelection(next, loaded.buffer.duration, moved))}
              />

              <div className="mt-2 flex items-center justify-between gap-2">
                <button
                  type="button"
                  onClick={() => (preview.position !== null ? preview.stop() : preview.play(sel, volume / 100))}
                  className="flex h-8 items-center gap-1.5 rounded-lg bg-brand px-3 text-xs font-bold text-white transition-colors hover:bg-brand-hover cursor-pointer"
                >
                  {preview.position !== null ? <Pause size={13} /> : <Play size={13} />}
                  {t(preview.position !== null ? 'common.stop' : 'sound.preview')}
                </button>
                <p className="flex items-center gap-1.5 text-[11px] tabular-nums text-text-secondary">
                  <Scissors size={12} className="text-text-muted" />
                  {formatSeconds(sel.start)} – {formatSeconds(sel.end)}
                  <span className={`font-bold ${length > MAX_SOUND_SECONDS - 0.05 ? 'text-text-warning' : 'text-text-primary'}`}>
                    {length.toFixed(1)}s
                  </span>
                </p>
              </div>
              {loaded.buffer.duration > MAX_SOUND_SECONDS && (
                <p className="mt-1.5 text-[11px] text-text-muted">
                  {t('sound.dragHint', { s: MAX_SOUND_SECONDS })}
                </p>
              )}
            </div>
          )}
          {problem && <p className="mt-2 text-xs text-danger">{problem}</p>}

          <div className="mt-4 grid grid-cols-[4.5rem_1fr] gap-2">
            <div>
              <span className="text-[11px] font-bold uppercase tracking-wider text-text-secondary">{t('sound.emoji')}</span>
              <EmojiSelect value={emoji} onChange={setEmoji} />
            </div>
            <label className="block">
              <span className="text-[11px] font-bold uppercase tracking-wider text-text-secondary">{t('common.name')}</span>
              <input
                value={name}
                onChange={(e) => setName(e.target.value.slice(0, 32))}
                placeholder={t('sound.nameExample')}
                aria-label={t('sound.nameAria')}
                className="mt-1 h-10 w-full rounded-lg border border-border/60 bg-bg-column px-3 text-sm outline-none focus:border-brand"
              />
            </label>
          </div>

          <div className="mt-4">
            <span className="text-[11px] font-bold uppercase tracking-wider text-text-secondary">{t('sound.volume')}</span>
            <VolumeSlider min={10} value={volume} onValueChange={setVolume} label={t('sound.volumeAria')} className="mt-1" />
          </div>

          <div className="mt-5 flex justify-end gap-2">
            <Dialog.Close className="h-9 rounded-md px-4 text-sm font-medium text-text-normal hover:underline cursor-pointer">
              {t('common.cancel')}
            </Dialog.Close>
            <button
              type="button"
              onClick={save}
              disabled={!loaded || !name.trim() || saving}
              className="h-9 rounded-md bg-brand px-4 text-sm font-bold text-white hover:bg-brand-hover cursor-pointer disabled:cursor-not-allowed disabled:opacity-50"
            >
              {t(saving ? 'common.uploading' : 'sound.add')}
            </button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}

// ---------------------------------------------------------------------------
// Waveform with a draggable selection
// ---------------------------------------------------------------------------

type Drag = { moved: 'start' | 'end' | 'both'; grab: number; from: Selection }

function Waveform({
  peaks,
  duration,
  sel,
  playhead,
  onChange,
}: {
  peaks: number[]
  duration: number
  sel: Selection
  playhead: number | null
  onChange: (sel: Selection, moved: 'start' | 'end' | 'both') => void
}) {
  const { t } = useTranslation()
  const ref = useRef<HTMLDivElement>(null)
  const drag = useRef<Drag | null>(null)
  const pct = (t: number) => `${(t / duration) * 100}%`

  function timeAt(clientX: number) {
    const rect = ref.current!.getBoundingClientRect()
    return Math.min(duration, Math.max(0, ((clientX - rect.left) / rect.width) * duration))
  }

  function begin(e: ReactPointerEvent, moved: Drag['moved']) {
    e.preventDefault()
    e.stopPropagation()
    ref.current?.setPointerCapture(e.pointerId)
    drag.current = { moved, grab: timeAt(e.clientX), from: sel }
  }

  function move(e: ReactPointerEvent) {
    const d = drag.current
    if (!d) return
    const t = timeAt(e.clientX)
    if (d.moved === 'start') onChange({ ...d.from, start: t }, 'start')
    else if (d.moved === 'end') onChange({ ...d.from, end: t }, 'end')
    else onChange({ start: d.from.start + t - d.grab, end: d.from.end + t - d.grab }, 'both')
  }

  // Clicking outside the stretch moves it there (centred on the click).
  function jump(e: ReactPointerEvent) {
    const t = timeAt(e.clientX)
    const len = sel.end - sel.start
    onChange({ start: t - len / 2, end: t + len / 2 }, 'both')
    begin(e, 'both')
  }

  const handleKeys = (edge: 'start' | 'end') => (e: React.KeyboardEvent) => {
    const step = e.shiftKey ? 1 : 0.1
    const delta = e.key === 'ArrowLeft' ? -step : e.key === 'ArrowRight' ? step : 0
    if (!delta) return
    e.preventDefault()
    onChange({ ...sel, [edge]: sel[edge] + delta }, edge)
  }

  return (
    <div
      ref={ref}
      onPointerDown={jump}
      onPointerMove={move}
      onPointerUp={() => (drag.current = null)}
      onPointerCancel={() => (drag.current = null)}
      className="relative mt-2.5 h-20 touch-none select-none cursor-pointer"
    >
      {/* Bars: bright inside the stretch, dim outside */}
      <div className="absolute inset-0 flex items-center gap-[2px]">
        {peaks.map((p, i) => {
          const t = ((i + 0.5) / peaks.length) * duration
          const inside = t >= sel.start && t <= sel.end
          return (
            <span
              key={i}
              className={`flex-1 rounded-full transition-colors ${inside ? 'bg-text-brand' : 'bg-border'}`}
              style={{ height: `${Math.max(6, p * 100)}%` }}
            />
          )
        })}
      </div>

      {/* Stretch */}
      <div
        onPointerDown={(e) => begin(e, 'both')}
        className="absolute inset-y-0 cursor-grab rounded-md border-y-2 border-brand bg-brand/15 active:cursor-grabbing"
        style={{ left: pct(sel.start), width: pct(sel.end - sel.start) }}
      />
      {(['start', 'end'] as const).map((edge) => (
        <div
          key={edge}
          role="slider"
          tabIndex={0}
          aria-label={t(edge === 'start' ? 'sound.trimStart' : 'sound.trimEnd')}
          aria-valuemin={0}
          aria-valuemax={Math.round(duration * 10) / 10}
          aria-valuenow={Math.round(sel[edge] * 10) / 10}
          onPointerDown={(e) => begin(e, edge)}
          onKeyDown={handleKeys(edge)}
          className="absolute inset-y-0 z-10 flex w-3 -translate-x-1/2 cursor-ew-resize items-center justify-center rounded-full bg-brand shadow-[0_0_10px_-2px_#7667F5] outline-none focus-visible:ring-2 focus-visible:ring-white"
          style={{ left: pct(sel[edge]) }}
        >
          <span className="h-5 w-0.5 rounded-full bg-white/80" />
        </div>
      ))}

      {playhead !== null && (
        <div className="pointer-events-none absolute inset-y-0 z-20 w-0.5 bg-white" style={{ left: pct(playhead) }} />
      )}
    </div>
  )
}

// ---------------------------------------------------------------------------
// Preview of the stretch, with a moving playhead
// ---------------------------------------------------------------------------

function usePreview(buffer: AudioBuffer | null) {
  const [position, setPosition] = useState<number | null>(null)
  const playing = useRef<{ ctx: AudioContext; source: AudioBufferSourceNode; frame: number } | null>(null)

  function stop() {
    const p = playing.current
    if (!p) return
    playing.current = null
    cancelAnimationFrame(p.frame)
    p.source.onended = null
    try {
      p.source.stop()
    } catch {
      // already stopped
    }
    p.ctx.close().catch(() => {})
    setPosition(null)
  }

  function play(sel: Selection, volume: number) {
    if (!buffer) return
    stop()
    const ctx = new AudioContext()
    const source = ctx.createBufferSource()
    const gain = ctx.createGain()
    source.buffer = buffer
    gain.gain.value = volume
    source.connect(gain).connect(ctx.destination)
    const startedAt = ctx.currentTime
    source.start(0, sel.start, sel.end - sel.start)
    source.onended = stop
    const tick = () => {
      if (!playing.current) return
      setPosition(sel.start + (ctx.currentTime - startedAt))
      playing.current.frame = requestAnimationFrame(tick)
    }
    playing.current = { ctx, source, frame: requestAnimationFrame(tick) }
    setPosition(sel.start)
  }

  // Stop when the dialog closes or the file changes.
  useEffect(() => stop, [buffer])

  return { position, play, stop }
}

// ---------------------------------------------------------------------------
// Emoji select
// ---------------------------------------------------------------------------

export function EmojiSelect({ value, onChange }: { value: string | null; onChange: (emoji: string | null) => void }) {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger asChild>
        <button
          type="button"
          aria-label={value ? t('sound.emojiOf', { emoji: value }) : t('sound.pickEmoji')}
          className={`mt-1 flex h-10 w-full items-center justify-center rounded-lg border bg-bg-column text-xl transition-colors cursor-pointer ${
            open ? 'border-brand' : 'border-border/60 hover:border-border'
          }`}
        >
          {value ?? <Smile size={18} className="text-text-muted" />}
        </button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          side="bottom"
          align="start"
          sideOffset={6}
          collisionPadding={12}
          className="z-[80] flex max-h-72 w-72 flex-col overflow-hidden rounded-xl border border-border bg-bg-rail shadow-2xl outline-none"
        >
          <div className="min-h-0 flex-1 overflow-y-auto p-2">
            {EMOJI_CATEGORIES.map((cat) => (
              <div key={cat.name} className="pb-1">
                <p className="px-1 py-1 text-[10px] font-bold uppercase tracking-wider text-text-muted">{t(cat.name)}</p>
                <div className="grid grid-cols-8 gap-0.5">
                  {cat.emojis.map((e) => (
                    <button
                      key={e}
                      type="button"
                      onClick={() => {
                        onChange(e)
                        setOpen(false)
                      }}
                      aria-label={e}
                      className={`flex size-8 items-center justify-center rounded-md text-xl transition-colors cursor-pointer ${
                        value === e ? 'bg-brand/30' : 'hover:bg-bg-surface'
                      }`}
                    >
                      {e}
                    </button>
                  ))}
                </div>
              </div>
            ))}
          </div>
          {value && (
            <button
              type="button"
              onClick={() => {
                onChange(null)
                setOpen(false)
              }}
              className="border-t border-border/60 py-2 text-xs font-semibold text-text-secondary hover:bg-bg-surface hover:text-white cursor-pointer"
            >
              {t('sound.noEmoji')}
            </button>
          )}
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  )
}
