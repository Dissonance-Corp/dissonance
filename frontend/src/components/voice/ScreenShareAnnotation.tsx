import { useEffect, useRef, useState, useCallback, useLayoutEffect } from 'react'
import { useTranslation } from 'react-i18next'
import { Pencil, Sparkles, Eraser, Undo2, Trash2, Eye, EyeOff, X } from 'lucide-react'
import { Room, RoomEvent, type RemoteParticipant } from 'livekit-client'
import { fromNormalized, toNormalized, videoContentRect, type Box, type VideoFit } from '@/lib/videoContentRect'
import { useDrawStore } from '@/stores/drawStore'
import {
  allows,
  applyDraw,
  drawPacket,
  inkOpacity,
  inkUnder,
  myInk,
  parseDraw,
  stillShown,
  lifetime,
  LIVE_EVERY_MS,
  underPolicy,
  withoutAuthor,
  type DrawMessage,
  type DrawStroke,
} from '@/lib/drawStrokes'

export type { DrawStroke, StrokePoint } from '@/lib/drawStrokes'

export type DrawTool = 'laser' | 'pen' | 'eraser' | 'off'

interface Props {
  room: Room | null
  targetSharerId: string
  /** The tool in hand; the toolbar only shows while one is picked ('off' = just watching). */
  tool: DrawTool
  onToolChange: (tool: DrawTool) => void
}

// The app's own colours: red, yellow, green, purple, cyan and white.
const COLORS = ['#FF6B6E', '#F4B942', '#35C98A', '#7667F5', '#4FB8DC', '#FFFFFF']
/** How long the name of whoever drew a stroke stays at its end. */
const NAME_MS = 2600
/** How close (px) the eraser must pass to a stroke. */
const ERASER_RADIUS = 10

/** The pointer while drawing: a ring in the chosen colour, centred on the tip. */
function colorCursor(color: string) {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="18" height="18"><circle cx="9" cy="9" r="6" fill="none" stroke="rgba(0,0,0,.55)" stroke-width="4"/><circle cx="9" cy="9" r="6" fill="none" stroke="${color}" stroke-width="2"/></svg>`
  return `url("data:image/svg+xml,${encodeURIComponent(svg)}") 9 9, crosshair`
}

/** The eraser: a round tip the size of what it erases. */
const ERASER_CURSOR = `url("data:image/svg+xml,${encodeURIComponent(
  `<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><circle cx="12" cy="12" r="${ERASER_RADIUS}" fill="rgba(255,255,255,.12)" stroke="rgba(0,0,0,.6)" stroke-width="3"/><circle cx="12" cy="12" r="${ERASER_RADIUS}" fill="none" stroke="#fff" stroke-width="1.5"/></svg>`,
)}") 12 12, cell`

/**
 * Where the shared picture is, in the canvas's own coordinates. Strokes are stored 0..1 over
 * the PICTURE, not over this tile: the tile has bars (object-contain), a border and a size of
 * its own for each viewer, while the picture is the same for everyone.
 */
function pictureBox(canvas: HTMLCanvasElement): Box {
  const own = canvas.getBoundingClientRect()
  const video = canvas.parentElement?.parentElement?.querySelector('video')
  if (!video) return { left: 0, top: 0, width: own.width, height: own.height }
  const fit: VideoFit = getComputedStyle(video).objectFit === 'cover' ? 'cover' : 'contain'
  const el = video.getBoundingClientRect()
  const pic = videoContentRect(el, video.videoWidth, video.videoHeight, fit)
  return { left: pic.left - own.left, top: pic.top - own.top, width: pic.width, height: pic.height }
}

/** The same box in client (page) coordinates, which is what pointer events use. */
function clientPictureBox(canvas: HTMLCanvasElement): Box {
  const own = canvas.getBoundingClientRect()
  const pic = pictureBox(canvas)
  return { left: own.left + pic.left, top: own.top + pic.top, width: pic.width, height: pic.height }
}

/** Text that reads on a stroke colour: dark on the light ones. */
function inkText(color: string) {
  return ['#FFFFFF', '#F4B942', '#35C98A', '#4FB8DC'].includes(color.toUpperCase()) ? '#111214' : '#FFFFFF'
}

export function ScreenShareAnnotation({ room, targetSharerId, tool: activeTool, onToolChange }: Props) {
  const { t } = useTranslation()
  const rootRef = useRef<HTMLDivElement>(null)
  const canvasRef = useRef<HTMLCanvasElement>(null)

  const [selectedColor, setSelectedColor] = useState<string>(COLORS[0])
  const [visible, setVisible] = useState(true)
  // Whether I have pen strokes here (undo / erase mine are off without them).
  const [hasMine, setHasMine] = useState(false)
  // The bar hangs under the corner keys, its caret on the "Draw" key.
  const [anchor, setAnchor] = useState<{ top: number; caret: number } | null>(null)

  const strokesRef = useRef<DrawStroke[]>([])
  const isDrawingRef = useRef(false)
  const isErasingRef = useRef(false)
  const currentStrokeRef = useRef<DrawStroke | null>(null)
  // How much of the stroke being drawn the others have, and when it last went out.
  const sentRef = useRef({ count: 0, at: 0 })
  // Something on the layer changed: the next frame draws it (the others draw nothing).
  const dirtyRef = useRef(true)

  const me = room?.localParticipant?.identity ?? ''
  // Who may draw here and how long pen strokes stay, as the person sharing chose; and their
  // "clear everything" from this app.
  const policy = useDrawStore((s) => s.policies[targetSharerId] ?? 'all')
  const fade = useDrawStore((s) => s.fades[targetSharerId] ?? 0)
  const cleared = useDrawStore((s) => s.cleared[targetSharerId] ?? 0)
  const policyRef = useRef(policy)
  policyRef.current = policy
  const fadeRef = useRef(fade)
  fadeRef.current = fade
  const penAllowed = allows(policy, false)

  const setStrokes = useCallback(
    (next: DrawStroke[]) => {
      strokesRef.current = next
      dirtyRef.current = true
      setHasMine(myInk(next, me).length > 0)
    },
    [me],
  )

  // Send one drawing message to everyone, tagged with whose live it is on.
  const broadcast = useCallback(
    (message: DrawMessage) => {
      if (!room || !room.localParticipant) return
      try {
        room.localParticipant.publishData(drawPacket(targetSharerId, message), { reliable: true })
      } catch (err) {
        console.warn('Failed to publish draw data:', err)
      }
    },
    [room, targetSharerId],
  )

  // Apply a message of mine here at once, and send it.
  const mine = useCallback(
    (message: DrawMessage) => {
      setStrokes(applyDraw(strokesRef.current, message, me, targetSharerId))
      broadcast(message)
    },
    [broadcast, me, setStrokes, targetSharerId],
  )

  const eraseIds = useCallback(
    (ids: string[]) => {
      if (ids.length) mine({ type: 'erase', ids })
    },
    [mine],
  )

  const undo = useCallback(() => {
    const last = myInk(strokesRef.current, me).at(-1)
    if (last) eraseIds([last.id])
  }, [eraseIds, me])

  const eraseMine = useCallback(() => eraseIds(myInk(strokesRef.current, me).map((s) => s.id)), [eraseIds, me])

  // Keyboard shortcuts: Ctrl+P pen, Ctrl+L laser, E eraser, Ctrl+Z undo, Esc puts the tool away.
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (
        e.target instanceof HTMLInputElement ||
        e.target instanceof HTMLTextAreaElement ||
        (e.target as HTMLElement)?.isContentEditable
      ) {
        return
      }

      const isModifier = e.ctrlKey || e.metaKey
      const key = e.key.toLowerCase()
      if (isModifier && key === 'p' && penAllowed) {
        e.preventDefault()
        onToolChange(activeTool === 'pen' ? 'off' : 'pen')
      } else if (isModifier && key === 'l' && policy !== 'off') {
        e.preventDefault()
        onToolChange(activeTool === 'laser' ? 'off' : 'laser')
      } else if (isModifier && key === 'z' && activeTool !== 'off') {
        e.preventDefault()
        undo()
      } else if (!isModifier && key === 'e' && activeTool !== 'off' && penAllowed) {
        onToolChange('eraser')
      } else if (e.key === 'Escape' && activeTool !== 'off') {
        onToolChange('off')
      }
    }

    window.addEventListener('keydown', handleKeyDown)
    return () => window.removeEventListener('keydown', handleKeyDown)
  }, [activeTool, onToolChange, undo, penAllowed, policy])

  // The person sharing changed who may draw: what's no longer allowed goes, and so does a tool.
  useEffect(() => {
    setStrokes(underPolicy(strokesRef.current, policy))
    if (policy === 'off' && activeTool !== 'off') onToolChange('off')
    else if (policy === 'laser' && (activeTool === 'pen' || activeTool === 'eraser')) onToolChange('laser')
  }, [policy, activeTool, onToolChange, setStrokes])

  // The person sharing cleared their live from this app.
  const seenClear = useRef(cleared)
  useEffect(() => {
    if (cleared === seenClear.current) return
    seenClear.current = cleared
    setStrokes([])
  }, [cleared, setStrokes])

  // Clear canvas whenever the target stream changes
  useEffect(() => {
    setStrokes([])
  }, [targetSharerId, setStrokes])

  // Drawings from the others, and whoever leaves takes theirs along.
  useEffect(() => {
    if (!room) return

    const handleDataReceived = (payload: Uint8Array, participant?: RemoteParticipant) => {
      const draw = parseDraw(payload)
      if (!draw || !participant || draw.target !== targetSharerId) return
      setStrokes(applyDraw(strokesRef.current, draw.message, participant.identity, targetSharerId, policyRef.current))
    }
    const handleLeft = (participant: RemoteParticipant) => {
      setStrokes(withoutAuthor(strokesRef.current, participant.identity))
    }

    room.on(RoomEvent.DataReceived, handleDataReceived)
    room.on(RoomEvent.ParticipantDisconnected, handleLeft)
    return () => {
      room.off(RoomEvent.DataReceived, handleDataReceived)
      room.off(RoomEvent.ParticipantDisconnected, handleLeft)
    }
  }, [room, targetSharerId, setStrokes])

  // Place the bar under the corner keys, with its caret on the "Draw" key. Without that key
  // over the picture (phones keep it outside), the bar sits in the top right corner. The keys
  // live on the whole stage (`data-draw-stage`), not necessarily next to this layer.
  const drawing = activeTool !== 'off'
  useLayoutEffect(() => {
    if (!drawing) return
    const root = rootRef.current
    const stage = root?.closest<HTMLElement>('[data-draw-stage]') ?? root?.parentElement
    if (!root || !stage) return
    const place = () => {
      const key = stage.querySelector<HTMLElement>('[data-draw-key]')
      const own = root.getBoundingClientRect()
      if (!key) {
        setAnchor(null)
        return
      }
      const k = key.getBoundingClientRect()
      setAnchor({ top: k.bottom - own.top + 10, caret: Math.max(10, own.right - 12 - (k.left + k.width / 2) - 6) })
    }
    place()
    const observer = new ResizeObserver(place)
    observer.observe(stage)
    return () => observer.disconnect()
  }, [drawing])

  // Canvas render loop: laser ink fades, pen ink too when the person sharing set a time, names
  // fade, others' ink dims under the eraser.
  useEffect(() => {
    let animId: number
    // Ink with a time (laser, pen on a live with one) or a name tag is on: draw every frame.
    let animating = true
    dirtyRef.current = true

    const render = () => {
      const canvas = canvasRef.current
      const ctx = canvas?.getContext('2d')
      if (!canvas || !ctx) {
        animId = requestAnimationFrame(render)
        return
      }

      const rect = canvas.getBoundingClientRect()
      if (canvas.width !== rect.width || canvas.height !== rect.height) {
        canvas.width = rect.width
        canvas.height = rect.height
        dirtyRef.current = true
      }

      // Nothing new and nothing fading: the picture on the canvas is still right.
      if (!dirtyRef.current && !animating) {
        animId = requestAnimationFrame(render)
        return
      }
      dirtyRef.current = false

      ctx.clearRect(0, 0, canvas.width, canvas.height)

      if (!visible) {
        animating = false
        animId = requestAnimationFrame(render)
        return
      }

      const now = Date.now()
      const fade = fadeRef.current
      // Ink past its time is dropped (laser always; pen when the person sharing set a time).
      const live = stillShown(strokesRef.current, fade, now)
      if (live !== strokesRef.current) setStrokes(live)

      const allStrokes = currentStrokeRef.current ? [...live, currentStrokeRef.current] : live
      animating = live.some((s) => s.live || lifetime(s, fade) !== Infinity || (s.author !== me && now - s.createdAt <= NAME_MS))
      const pic = pictureBox(canvas)
      const at = (p: { x: number; y: number }) => fromNormalized(p.x, p.y, pic)
      const erasing = activeTool === 'eraser'

      for (const stroke of allStrokes) {
        if (stroke.points.length < 2) continue
        // The stroke being drawn stays solid until it's done.
        let opacity = stroke === currentStrokeRef.current ? 1 : inkOpacity(stroke, fade, now)
        if (erasing && stroke.author !== me) opacity *= 0.3

        ctx.save()
        ctx.strokeStyle = stroke.color
        ctx.globalAlpha = opacity
        ctx.lineWidth = stroke.width
        ctx.lineCap = 'round'
        ctx.lineJoin = 'round'
        if (stroke.isLaser) {
          ctx.shadowColor = stroke.color
          ctx.shadowBlur = 8
        }
        ctx.beginPath()
        const first = at(stroke.points[0])
        ctx.moveTo(first.x, first.y)
        for (let i = 1; i < stroke.points.length; i++) {
          const p = at(stroke.points[i])
          ctx.lineTo(p.x, p.y)
        }
        ctx.stroke()
        ctx.restore()
      }

      // Who drew it: a tag at the end of each new stroke from someone else.
      ctx.font = '700 11px Inter, sans-serif'
      for (const stroke of live) {
        const age = now - stroke.createdAt
        if (!stroke.author || stroke.author === me || age > NAME_MS || stroke.points.length === 0) continue
        const name = room?.remoteParticipants.get(stroke.author)?.name || stroke.author
        const end = at(stroke.points[stroke.points.length - 1])
        const w = ctx.measureText(name).width + 12
        const x = Math.min(end.x + 8, canvas.width - w - 4)
        const y = Math.max(end.y - 22, 4)
        ctx.save()
        ctx.globalAlpha = Math.min(1, (NAME_MS - age) / 600)
        ctx.fillStyle = stroke.color
        ctx.beginPath()
        ctx.roundRect(x, y, w, 18, 9)
        ctx.fill()
        ctx.fillStyle = inkText(stroke.color)
        ctx.fillText(name, x + 6, y + 13)
        ctx.restore()
      }

      animId = requestAnimationFrame(render)
    }

    animId = requestAnimationFrame(render)
    return () => cancelAnimationFrame(animId)
  }, [visible, activeTool, me, room, setStrokes])

  const eraseUnder = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const canvas = canvasRef.current
    if (!canvas) return
    const own = canvas.getBoundingClientRect()
    const pic = pictureBox(canvas)
    const point = { x: e.clientX - own.left, y: e.clientY - own.top }
    eraseIds(inkUnder(strokesRef.current, me, point, ERASER_RADIUS, (p) => fromNormalized(p.x, p.y, pic)))
  }

  // Mouse / Pointer handlers
  const handlePointerDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (activeTool === 'off' || !allows(policy, activeTool === 'laser')) return
    const canvas = canvasRef.current
    if (!canvas) return

    if (activeTool === 'eraser') {
      isErasingRef.current = true
      eraseUnder(e)
      return
    }

    const { x, y } = toNormalized(e.clientX, e.clientY, clientPictureBox(canvas))
    isDrawingRef.current = true
    sentRef.current = { count: 0, at: 0 }
    dirtyRef.current = true
    currentStrokeRef.current = {
      id: Math.random().toString(36).substring(2, 9),
      points: [{ x, y }],
      color: selectedColor,
      width: activeTool === 'laser' ? 4 : 3,
      isLaser: activeTool === 'laser',
      createdAt: Date.now(),
      author: me,
    }
  }

  const handlePointerMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (isErasingRef.current) {
      eraseUnder(e)
      return
    }
    if (!isDrawingRef.current || !currentStrokeRef.current) return
    const canvas = canvasRef.current
    if (!canvas) return

    const stroke = currentStrokeRef.current
    const p = toNormalized(e.clientX, e.clientY, clientPictureBox(canvas))
    const last = stroke.points[stroke.points.length - 1]
    // A point on top of the last one adds nothing but bytes.
    if (!last || Math.abs(last.x - p.x) > 0.002 || Math.abs(last.y - p.y) > 0.002) {
      stroke.points.push(p)
      dirtyRef.current = true
    }
    // The others see it as it is drawn: its new points, about once a frame.
    const sent = sentRef.current
    const now = performance.now()
    if (stroke.points.length > sent.count && now - sent.at >= LIVE_EVERY_MS) {
      broadcast({ type: 'live', stroke: { ...stroke, points: stroke.points.slice(sent.count) }, from: sent.count })
      sentRef.current = { count: stroke.points.length, at: now }
    }
  }

  const handlePointerUp = () => {
    isErasingRef.current = false
    if (!isDrawingRef.current || !currentStrokeRef.current) return
    isDrawingRef.current = false

    const completedStroke = { ...currentStrokeRef.current, createdAt: Date.now() }
    currentStrokeRef.current = null
    dirtyRef.current = true
    mine({ type: 'stroke', stroke: completedStroke })
  }

  const toolKey = (on: boolean) =>
    `flex h-[30px] items-center gap-1.5 rounded-[9px] px-2.5 text-xs font-extrabold transition-colors cursor-pointer disabled:cursor-not-allowed disabled:opacity-35 disabled:hover:bg-transparent ${
      on ? 'bg-brand text-white' : 'text-text-normal hover:bg-white/10'
    }`
  const iconKey =
    'flex size-[30px] items-center justify-center rounded-[9px] text-text-secondary transition-colors cursor-pointer hover:bg-white/10 hover:text-text-primary disabled:cursor-not-allowed disabled:opacity-35 disabled:hover:bg-transparent'

  const cursor = activeTool === 'eraser' ? ERASER_CURSOR : colorCursor(selectedColor)

  return (
    <div ref={rootRef} className="absolute inset-0 pointer-events-none z-20 overflow-hidden">
      {/* Interactive Drawing Canvas */}
      <canvas
        ref={canvasRef}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        onPointerLeave={handlePointerUp}
        className={`w-full h-full ${drawing ? 'pointer-events-auto' : 'pointer-events-none'}`}
        style={drawing ? { cursor } : undefined}
      />

      {/* The drawing bar, while a tool is in hand: under the corner keys, pointing at "Draw" */}
      {drawing && (
        <div
          data-stage-controls
          data-fixed-dark
          data-testid="draw-bar"
          style={{ top: anchor?.top ?? 12, ['--caret' as string]: `${anchor?.caret ?? 0}px` }}
          className={`absolute right-3 max-w-[calc(100%-1.5rem)] pointer-events-auto flex flex-wrap items-center justify-end gap-0.5 p-1 rounded-[13px] bg-[rgba(17,18,20,0.86)] backdrop-blur-md shadow-[inset_0_0_0_1px_rgba(255,255,255,0.08),0_10px_28px_rgba(0,0,0,0.45)] ${
            anchor
              ? "before:absolute before:-top-1.5 before:right-[var(--caret)] before:size-3 before:rotate-45 before:rounded-[2px] before:bg-[rgba(17,18,20,0.86)] before:shadow-[-1px_-1px_0_rgba(255,255,255,0.08)] before:content-['']"
              : ''
          }`}
        >
          <div className="flex p-0.5 rounded-[11px] bg-white/[0.06]" role="radiogroup" aria-label={t('draw.tool')}>
            <button
              type="button"
              role="radio"
              aria-checked={activeTool === 'laser'}
              onClick={() => onToolChange('laser')}
              className={toolKey(activeTool === 'laser')}
              title={t('draw.laserTip')}
            >
              <Sparkles size={15} />
              {t('draw.laser')}
            </button>
            <button
              type="button"
              role="radio"
              aria-checked={activeTool === 'pen'}
              onClick={() => onToolChange('pen')}
              disabled={!penAllowed}
              className={toolKey(activeTool === 'pen')}
              title={t(penAllowed ? 'draw.penTip' : 'draw.onlyLaser')}
            >
              <Pencil size={15} />
              {t('draw.pen')}
            </button>
            <button
              type="button"
              role="radio"
              aria-checked={activeTool === 'eraser'}
              onClick={() => onToolChange('eraser')}
              disabled={!penAllowed}
              className={toolKey(activeTool === 'eraser')}
              title={t(penAllowed ? 'draw.eraserTip' : 'draw.onlyLaser')}
            >
              <Eraser size={15} />
              {t('draw.eraser')}
            </button>
          </div>

          <span aria-hidden className="mx-1 h-[18px] w-px bg-white/[0.12]" />

          <div className="flex items-center gap-[7px] px-1.5" role="radiogroup" aria-label={t('draw.color')}>
            {COLORS.map((c) => (
              <button
                key={c}
                type="button"
                role="radio"
                aria-checked={selectedColor === c}
                aria-label={t('draw.colorOf', { color: c })}
                onClick={() => {
                  setSelectedColor(c)
                  // A colour is for drawing: the eraser goes back to the pen.
                  if (activeTool === 'eraser') onToolChange('pen')
                }}
                className="size-3.5 rounded-full cursor-pointer transition-transform hover:scale-110"
                style={{
                  background: c,
                  boxShadow:
                    selectedColor === c ? `0 0 0 2px #111214, 0 0 0 4px ${c}` : 'inset 0 0 0 1px rgba(0,0,0,0.25)',
                }}
              />
            ))}
          </div>

          <span aria-hidden className="mx-1 h-[18px] w-px bg-white/[0.12]" />

          <button type="button" onClick={undo} disabled={!hasMine} className={iconKey} title={t('draw.undoTip')} aria-label={t('draw.undo')}>
            <Undo2 size={15} />
          </button>
          <button type="button" onClick={eraseMine} disabled={!hasMine} className={iconKey} title={t('draw.clearMine')} aria-label={t('draw.clearMine')}>
            <Trash2 size={15} />
          </button>
          <button
            type="button"
            onClick={() => setVisible(!visible)}
            className={iconKey}
            title={t(visible ? 'draw.hide' : 'draw.show')}
            aria-label={t(visible ? 'draw.hide' : 'draw.show')}
          >
            {visible ? <Eye size={15} /> : <EyeOff size={15} />}
          </button>
          <button type="button" onClick={() => onToolChange('off')} className={iconKey} title={t('draw.stopTip')} aria-label={t('draw.stop')}>
            <X size={15} />
          </button>
        </div>
      )}
    </div>
  )
}
