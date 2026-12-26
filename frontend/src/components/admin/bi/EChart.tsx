import { useEffect, useRef } from 'react'
import * as echarts from 'echarts/core'
import { HeatmapChart, LineChart } from 'echarts/charts'
import { AriaComponent, GridComponent, LegendComponent, TooltipComponent, VisualMapComponent } from 'echarts/components'
import { CanvasRenderer } from 'echarts/renderers'

// Only what the BI draws: the admin page is lazy-loaded, and this keeps its chunk small.
echarts.use([LineChart, HeatmapChart, GridComponent, TooltipComponent, LegendComponent, VisualMapComponent, AriaComponent, CanvasRenderer])

/**
 * One ECharts canvas: created on mount, given a new option on every change (the whole option, so
 * nothing from the last one lingers), resized with its box, disposed on unmount.
 */
export function EChart({
  option,
  height,
  className = '',
  testId,
}: {
  option: echarts.EChartsCoreOption
  height: number
  className?: string
  testId?: string
}) {
  const box = useRef<HTMLDivElement>(null)
  const chart = useRef<echarts.ECharts | null>(null)

  useEffect(() => {
    const el = box.current
    if (!el) return
    const instance = echarts.init(el, undefined, { renderer: 'canvas' })
    chart.current = instance
    const observer = new ResizeObserver(() => instance.resize())
    observer.observe(el)
    return () => {
      observer.disconnect()
      instance.dispose()
      chart.current = null
    }
  }, [])

  useEffect(() => {
    chart.current?.setOption(option, { notMerge: true, lazyUpdate: true })
  }, [option])

  // The height includes the axis labels: no nested scroll inside the card.
  return <div ref={box} style={{ height }} className={`w-full ${className}`} data-testid={testId} />
}
