/**
 * Live audio track of one person's voice, drawn behind the voice panel. Reads the
 * spectrum the speaking detector already measures and paints it on a canvas every
 * frame, so React never re-renders for it. Silent (or muted), the track fades away.
 *
 * It ignores "reduce motion" on purpose: it is a live level meter (like the mic test
 * bar), not decoration, and Windows turns that preference on just by disabling its
 * animation effects, which left people with no track at all.
 */

import { useEffect, useRef } from 'react'
import { readVoiceSpectrum } from '@/hooks/useVoice'
import { WAVE_REST, smoothBars, spectrumToBars } from '@/lib/voiceWave'

const BAR_WIDTH = 3
const BAR_GAP = 5

export function VoiceWave({ identity, color, className }: { identity: string | null; color: string; className?: string }) {
  const canvasRef = useRef<HTMLCanvasElement>(null)

  useEffect(() => {
    const canvas = canvasRef.current
    const ctx = canvas?.getContext('2d')
    if (!canvas || !ctx) return
    const spectrum = new Uint8Array(512)
    let bars: number[] = []
    let frame = 0

    const draw = () => {
      const dpr = window.devicePixelRatio || 1
      const width = canvas.clientWidth
      const height = canvas.clientHeight
      if (canvas.width !== Math.round(width * dpr) || canvas.height !== Math.round(height * dpr)) {
        canvas.width = Math.round(width * dpr)
        canvas.height = Math.round(height * dpr)
      }
      const count = Math.max(1, Math.floor((width + BAR_GAP) / (BAR_WIDTH + BAR_GAP)))
      const live = identity !== null && readVoiceSpectrum(identity, spectrum)
      const target = live ? spectrumToBars(spectrum, count) : new Array(count).fill(WAVE_REST)
      bars = bars.length === count ? smoothBars(bars, target) : target

      ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
      ctx.clearRect(0, 0, width, height)
      ctx.fillStyle = color
      const offset = (width - (count * (BAR_WIDTH + BAR_GAP) - BAR_GAP)) / 2
      bars.forEach((h, i) => {
        // Bars fade out as they settle, so silence leaves nothing behind the text.
        ctx.globalAlpha = Math.min(1, Math.max(0, (h - WAVE_REST) / 0.12))
        if (ctx.globalAlpha === 0) return
        const barHeight = Math.max(BAR_WIDTH, h * height * 0.9)
        ctx.beginPath()
        ctx.roundRect(offset + i * (BAR_WIDTH + BAR_GAP), (height - barHeight) / 2, BAR_WIDTH, barHeight, BAR_WIDTH / 2)
        ctx.fill()
      })
      frame = requestAnimationFrame(draw)
    }
    draw()
    return () => cancelAnimationFrame(frame)
  }, [identity, color])

  return <canvas ref={canvasRef} aria-hidden="true" className={className} />
}
