/**
 * The picture in the image preview, with zoom like the native app's viewer: the
 * wheel (or a pinch) zooms in and out around the pointer, a drag moves the zoomed
 * picture, and a double click goes from fitted to 3× and back. It starts fitted
 * each time the preview opens.
 */
import { useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from 'react'
import { DOUBLE_CLICK_ZOOM, fit, visible, zoomAt, type Point, type Size } from '@/lib/imageZoom'

// The dialog's room: max-w-[calc(100%-2rem)] and max-h-[calc(100dvh-8rem)].
function room(): Size {
  return { w: Math.max(window.innerWidth - 32, 64), h: Math.max(window.innerHeight - 128, 64) }
}

export function ZoomableImage({ src, alt, onError }: { src: string; alt: string; onError?: () => void }) {
  const [natural, setNatural] = useState<Size | null>(null)
  const [max, setMax] = useState(room)
  const [state, setState] = useState({ zoom: 1, center: { x: 0.5, y: 0.5 } as Point })
  const [dragging, setDragging] = useState(false)
  const box = useRef<HTMLDivElement>(null)
  const last = useRef<Point | null>(null)

  useEffect(() => {
    const resize = () => setMax(room())
    window.addEventListener('resize', resize)
    return () => window.removeEventListener('resize', resize)
  }, [])

  const fitted = natural ? fit(natural, max) : null

  // Where the pointer is, 0–1 across what is shown.
  const at = (clientX: number, clientY: number): Point => {
    const r = box.current?.getBoundingClientRect()
    if (!r || !r.width || !r.height) return { x: 0.5, y: 0.5 }
    const clamp = (v: number) => Math.min(Math.max(v, 0), 1)
    return { x: clamp((clientX - r.left) / r.width), y: clamp((clientY - r.top) / r.height) }
  }

  // The wheel: a listener of our own, since React's can't stop the page from scrolling.
  useEffect(() => {
    const el = box.current
    if (!el || !fitted) return
    const wheel = (e: WheelEvent) => {
      e.preventDefault()
      const px = e.deltaMode === 1 ? e.deltaY * 16 : e.deltaY
      const factor = Math.exp(-px * (e.ctrlKey ? 0.01 : 0.002))
      const point = at(e.clientX, e.clientY)
      setState((s) => zoomAt(s, fitted, max, factor, point))
    }
    el.addEventListener('wheel', wheel, { passive: false })
    return () => el.removeEventListener('wheel', wheel)
  })

  if (!natural || !fitted) {
    return (
      <img
        src={src}
        alt={alt}
        onError={onError}
        onLoad={(e) => setNatural({ w: e.currentTarget.naturalWidth || 1, h: e.currentTarget.naturalHeight || 1 })}
        className="min-h-0 max-h-[calc(100dvh-8rem)] max-w-full rounded-md object-contain"
      />
    )
  }

  const { view, shown } = visible(fitted, max, state.zoom, state.center)
  const content = { w: fitted.w * state.zoom, h: fitted.h * state.zoom }
  const zoomed = state.zoom > 1

  const down = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (!zoomed || e.button !== 0) return
    e.currentTarget.setPointerCapture(e.pointerId)
    last.current = { x: e.clientX, y: e.clientY }
    setDragging(true)
  }
  const move = (e: ReactPointerEvent<HTMLDivElement>) => {
    const prev = last.current
    if (!prev) return
    const d = { x: e.clientX - prev.x, y: e.clientY - prev.y }
    last.current = { x: e.clientX, y: e.clientY }
    setState((s) => {
      const c = { x: s.center.x - d.x / (fitted.w * s.zoom), y: s.center.y - d.y / (fitted.h * s.zoom) }
      // `visible` keeps it inside the picture.
      const v = visible(fitted, max, s.zoom, c).view
      return { ...s, center: { x: v.x + v.w / 2, y: v.y + v.h / 2 } }
    })
  }
  const up = () => {
    last.current = null
    setDragging(false)
  }

  return (
    <div
      ref={box}
      data-testid="zoomable-image"
      className="relative shrink-0 overflow-hidden rounded-md select-none"
      style={{
        width: shown.w,
        height: shown.h,
        cursor: !zoomed ? 'zoom-in' : dragging ? 'grabbing' : 'grab',
        touchAction: 'none',
      }}
      onPointerDown={down}
      onPointerMove={move}
      onPointerUp={up}
      onPointerCancel={up}
      onDoubleClick={(e) => {
        const point = at(e.clientX, e.clientY)
        setState((s) => zoomAt(s, fitted, max, s.zoom > 1 ? 1 / s.zoom : DOUBLE_CLICK_ZOOM, point))
      }}
    >
      <img
        src={src}
        alt={alt}
        onError={onError}
        draggable={false}
        className="absolute max-w-none"
        style={{ width: content.w, height: content.h, left: -view.x * content.w, top: -view.y * content.h }}
      />
    </div>
  )
}
