/**
 * Adjusting a photo before it is used: the picture is dragged and zoomed under a square with
 * the photo's own rounded corners. What is inside the square becomes the photo.
 */

import { useEffect, useRef, useState } from 'react'
import * as Dialog from '@radix-ui/react-dialog'
import { X, ZoomIn, ZoomOut } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { RangeSlider } from '@/components/ui/RangeSlider'
import { MAX_ZOOM, cropSquare, cutOut, dragCrop, startCrop, zoomCrop, type Crop } from '@/lib/avatarCrop'

/** The square's side on screen, and the room around it. */
const FRAME = 224
const STAGE_HEIGHT = 288

interface Props {
  file: File
  onCancel: () => void
  /** The cropped picture. Rejecting (a failed upload) keeps the dialog open. */
  onApply: (cropped: File) => Promise<void>
  /** The browser can't open the picture. */
  onUnreadable: () => void
}

export function AvatarCropDialog({ file, onCancel, onApply, onUnreadable }: Props) {
  const { t } = useTranslation()
  const [url, setUrl] = useState<string>()
  const [size, setSize] = useState<{ width: number; height: number } | null>(null)
  const [crop, setCrop] = useState<Crop>({ zoom: 1, cx: 0, cy: 0 })
  const [busy, setBusy] = useState(false)
  const imageRef = useRef<HTMLImageElement>(null)
  // Fingers or the mouse on the picture; two of them pinch.
  const pointers = useRef(new Map<number, { x: number; y: number }>())

  useEffect(() => {
    const made = URL.createObjectURL(file)
    setUrl(made)
    setSize(null)
    return () => URL.revokeObjectURL(made)
  }, [file])

  const width = size?.width ?? 1
  const height = size?.height ?? 1
  const setZoom = (zoom: (now: number) => number) => setCrop((c) => zoomCrop(width, height, c, zoom(c.zoom)))
  const move = (dx: number, dy: number) => setCrop((c) => dragCrop(width, height, c, dx, dy, FRAME))

  function onLoad(e: React.SyntheticEvent<HTMLImageElement>) {
    const { naturalWidth, naturalHeight } = e.currentTarget
    if (!naturalWidth || !naturalHeight) return onUnreadable()
    setSize({ width: naturalWidth, height: naturalHeight })
    setCrop(startCrop(naturalWidth, naturalHeight))
  }

  const spread = () => {
    const [a, b] = [...pointers.current.values()]
    return a && b ? Math.hypot(a.x - b.x, a.y - b.y) : 0
  }

  function onPointerMove(e: React.PointerEvent) {
    const before = pointers.current.get(e.pointerId)
    if (!before) return
    const was = spread()
    const count = pointers.current.size
    pointers.current.set(e.pointerId, { x: e.clientX, y: e.clientY })
    const now = spread()
    if (was > 0 && now > 0) setZoom((z) => z * (now / was))
    // With two fingers each one moves the picture by half.
    move((e.clientX - before.x) / count, (e.clientY - before.y) / count)
  }

  const drop = (e: React.PointerEvent) => pointers.current.delete(e.pointerId)

  function onKeyDown(e: React.KeyboardEvent) {
    const step = e.shiftKey ? 24 : 8
    const by: Record<string, [number, number]> = { ArrowLeft: [step, 0], ArrowRight: [-step, 0], ArrowUp: [0, step], ArrowDown: [0, -step] }
    if (by[e.key]) move(...by[e.key])
    else if (e.key === '+' || e.key === '=') setZoom((z) => z + 0.1)
    else if (e.key === '-') setZoom((z) => z - 0.1)
    else return
    e.preventDefault()
  }

  async function apply() {
    if (!imageRef.current || !size || busy) return
    setBusy(true)
    let cropped: File
    try {
      cropped = await cutOut(imageRef.current, cropSquare(width, height, crop))
    } catch {
      return onUnreadable()
    }
    try {
      await onApply(cropped)
    } catch {
      setBusy(false)
    }
  }

  const square = cropSquare(width, height, crop)
  const scale = FRAME / square.side

  return (
    <Dialog.Root open onOpenChange={(open) => !open && !busy && onCancel()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[80] bg-black/70" />
        <Dialog.Content
          aria-describedby={undefined}
          className="fixed z-[80] left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 w-[min(94vw,26rem)] max-h-[96dvh] overflow-y-auto rounded-[18px] bg-bg-column shadow-[0_0_0_1px_#2B2D33,0_24px_60px_rgba(0,0,0,.5)] outline-none text-text-primary select-none"
          data-testid="avatar-crop"
        >
          <div className="flex items-center gap-2.5 p-4 border-b border-line">
            <div className="min-w-0 flex-1">
              <Dialog.Title className="text-[15px] font-black leading-tight">{t('settings.account.crop.title')}</Dialog.Title>
              <p className="mt-0.5 text-[11.5px] text-text-muted">{t('settings.account.crop.hint')}</p>
            </div>
            <Dialog.Close asChild>
              <button
                type="button"
                aria-label={t('common.close')}
                className="flex size-7 shrink-0 items-center justify-center rounded-lg bg-bg-primary text-text-secondary hover:text-text-primary cursor-pointer"
              >
                <X size={15} />
              </button>
            </Dialog.Close>
          </div>

          <div
            tabIndex={0}
            role="group"
            aria-label={t('settings.account.crop.title')}
            className="relative w-full touch-none overflow-hidden bg-bg-rail cursor-grab active:cursor-grabbing outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-brand"
            style={{ height: STAGE_HEIGHT }}
            onPointerDown={(e) => {
              pointers.current.set(e.pointerId, { x: e.clientX, y: e.clientY })
              e.currentTarget.setPointerCapture?.(e.pointerId)
            }}
            onPointerMove={onPointerMove}
            onPointerUp={drop}
            onPointerCancel={drop}
            onWheel={(e) => setZoom((z) => z * Math.exp(-e.deltaY / 500))}
            onKeyDown={onKeyDown}
            data-testid="avatar-crop-stage"
          >
            {url && (
              <img
                ref={imageRef}
                src={url}
                alt=""
                draggable={false}
                onLoad={onLoad}
                onError={onUnreadable}
                className="pointer-events-none absolute max-w-none"
                style={
                  size
                    ? {
                        width: width * scale,
                        height: height * scale,
                        left: `calc(50% - ${FRAME / 2 + square.x * scale}px)`,
                        top: STAGE_HEIGHT / 2 - FRAME / 2 - square.y * scale,
                      }
                    : { opacity: 0 }
                }
              />
            )}
            {/* Everything outside the square, darker. The corners are the photo's (22 of 100). */}
            <div
              aria-hidden
              className="pointer-events-none absolute left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 rounded-[22%]"
              style={{ width: FRAME, height: FRAME, boxShadow: '0 0 0 2px #FFFFFF, 0 0 0 9999px rgba(0,0,0,.6)' }}
            />
          </div>

          <div className="flex items-center gap-3 px-4 pt-4 text-text-muted">
            <ZoomOut size={16} aria-hidden className="shrink-0" />
            <RangeSlider
              className="min-w-0 flex-1"
              value={Math.round(crop.zoom * 100)}
              min={100}
              max={MAX_ZOOM * 100}
              disabled={!size}
              aria-label={t('settings.account.crop.zoom')}
              onChange={(e) => {
                const zoom = Number(e.target.value) / 100
                setZoom(() => zoom)
              }}
            />
            <ZoomIn size={16} aria-hidden className="shrink-0" />
          </div>

          <div className="flex justify-end gap-2 p-4">
            <button
              type="button"
              onClick={onCancel}
              disabled={busy}
              className="rounded-lg px-4 py-2 text-sm font-semibold text-text-secondary hover:text-text-primary disabled:opacity-50 cursor-pointer"
            >
              {t('common.cancel')}
            </button>
            <button
              type="button"
              onClick={() => void apply()}
              disabled={!size || busy}
              className="rounded-lg bg-brand px-4 py-2 text-sm font-bold text-white hover:opacity-90 disabled:opacity-50 cursor-pointer disabled:cursor-default"
            >
              {t('settings.account.crop.apply')}
            </button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
