/**
 * ECharts options for the BI, built from data and theme tokens only (pure, so tests can check them
 * without a canvas). Conventions (dataviz skill): one y-axis per chart, 2px lines, solid hairline
 * grid, text in text tokens (never the series color), a legend only with two or more series, a
 * one-hue ramp for magnitude, a tooltip on every mark.
 */

import type { EChartsCoreOption } from 'echarts/core'
import { mix, type ChartTokens } from './chartTheme'

const FONT = 'system-ui, -apple-system, "Segoe UI", sans-serif'

export interface DailyChartInput {
  /** Axis labels, one per day of the period ("12 nov."). */
  labels: string[]
  values: number[]
  /** The period before, day 1 with day 1; null to draw only the current one. */
  previous: { labels: string[]; values: number[] } | null
  names: { current: string; previous: string }
  format: (n: number) => string
  tokens: ChartTokens
  ariaLabel: string
}

export function dailyChartOption(input: DailyChartInput): EChartsCoreOption {
  const { tokens: t, format } = input
  const withPrevious = input.previous !== null
  const axisText = { color: t.muted, fontFamily: FONT, fontSize: 11 }

  return {
    animationDuration: 250,
    aria: { enabled: true, label: { description: input.ariaLabel } },
    textStyle: { fontFamily: FONT },
    grid: { left: 8, right: 16, top: withPrevious ? 36 : 16, bottom: 8, containLabel: true },
    legend: withPrevious
      ? {
          top: 0,
          left: 0,
          icon: 'roundRect',
          itemWidth: 14,
          itemHeight: 4,
          textStyle: { color: t.textSecondary, fontFamily: FONT, fontSize: 12 },
          data: [input.names.current, input.names.previous],
        }
      : undefined,
    tooltip: {
      trigger: 'axis',
      axisPointer: { type: 'line', lineStyle: { color: t.muted, width: 1 } },
      backgroundColor: t.surface,
      borderColor: t.grid,
      textStyle: { color: t.text, fontFamily: FONT, fontSize: 12 },
      formatter: (params: { dataIndex: number }[]) => {
        const i = params[0]?.dataIndex ?? 0
        const rows = [`<b>${input.labels[i] ?? ''}</b>: ${format(input.values[i] ?? 0)}`]
        if (input.previous) {
          rows.push(
            `<span style="color:${t.textSecondary}">${input.names.previous} (${input.previous.labels[i] ?? ''}): ${format(input.previous.values[i] ?? 0)}</span>`
          )
        }
        return rows.join('<br/>')
      },
    },
    xAxis: {
      type: 'category',
      data: input.labels,
      boundaryGap: false,
      axisLine: { lineStyle: { color: t.grid } },
      axisTick: { show: false },
      axisLabel: { ...axisText, hideOverlap: true },
    },
    yAxis: {
      type: 'value',
      minInterval: 1,
      splitLine: { lineStyle: { color: t.grid, type: 'solid', width: 1 } },
      axisLabel: { ...axisText, formatter: (n: number) => compact(n) },
    },
    series: [
      ...(input.previous
        ? [
            {
              name: input.names.previous,
              type: 'line',
              data: input.previous.values,
              showSymbol: false,
              lineStyle: { width: 2, color: t.previous },
              itemStyle: { color: t.previous },
              emphasis: { disabled: true },
              // Over the current period's area, or it would hide wherever it runs lower.
              z: 3,
            },
          ]
        : []),
      {
        name: input.names.current,
        type: 'line',
        data: input.values,
        showSymbol: false,
        symbol: 'circle',
        symbolSize: 8,
        lineStyle: { width: 2, color: t.series },
        itemStyle: { color: t.series, borderColor: t.surface, borderWidth: 2 },
        areaStyle: { color: mix(t.surface, t.series, 0.14), opacity: 1 },
        z: 2,
      },
    ],
  }
}

export interface HeatmapInput {
  cells: { weekday: number; hour: number; messages: number }[]
  /** Monday first, as the server numbers them (1 = Monday … 7 = Sunday). */
  weekdayNames: string[]
  less: string
  more: string
  cellLabel: (weekday: number, hour: number, messages: number) => string
  tokens: ChartTokens
  ariaLabel: string
}

export const HOURS = Array.from({ length: 24 }, (_, h) => String(h).padStart(2, '0'))

export function heatmapOption(input: HeatmapInput): EChartsCoreOption {
  const { tokens: t } = input
  const byCell = new Map(input.cells.map((c) => [`${c.weekday}:${c.hour}`, c.messages]))
  // Every cell, the empty ones too: a quiet hour is information.
  const data: [number, number, number][] = []
  for (let w = 1; w <= 7; w++) for (let h = 0; h < 24; h++) data.push([h, w - 1, byCell.get(`${w}:${h}`) ?? 0])
  const max = Math.max(1, ...data.map((d) => d[2]))
  const axisText = { color: t.muted, fontFamily: FONT, fontSize: 11 }

  return {
    animation: false,
    aria: { enabled: true, label: { description: input.ariaLabel } },
    textStyle: { fontFamily: FONT },
    grid: { left: 8, right: 8, top: 4, bottom: 44, containLabel: true },
    tooltip: {
      backgroundColor: t.surface,
      borderColor: t.grid,
      textStyle: { color: t.text, fontFamily: FONT, fontSize: 12 },
      formatter: (p: { value: [number, number, number] }) => input.cellLabel(p.value[1] + 1, p.value[0], p.value[2]),
    },
    xAxis: {
      type: 'category',
      data: HOURS,
      splitArea: { show: false },
      axisLine: { show: false },
      axisTick: { show: false },
      axisLabel: { ...axisText, interval: 2 },
    },
    yAxis: {
      type: 'category',
      data: input.weekdayNames,
      inverse: true,
      axisLine: { show: false },
      axisTick: { show: false },
      axisLabel: axisText,
    },
    visualMap: {
      min: 0,
      max,
      orient: 'horizontal',
      left: 'center',
      bottom: 0,
      itemWidth: 10,
      itemHeight: 140,
      calculable: false,
      text: [input.more, input.less],
      textStyle: { color: t.muted, fontFamily: FONT, fontSize: 11 },
      // One hue, from almost the card's own color (nothing) to the brand (the busiest hour).
      inRange: { color: [mix(t.surface, t.series, 0.08), mix(t.surface, t.series, 0.45), t.series] },
    },
    series: [
      {
        type: 'heatmap',
        data,
        itemStyle: { borderColor: t.surface, borderWidth: 2, borderRadius: 3 },
        emphasis: { itemStyle: { borderColor: t.text, borderWidth: 1 } },
      },
    ],
  }
}

/** The busiest weekday × hour, or null when there was nothing. */
export function busiest(cells: HeatmapInput['cells']): HeatmapInput['cells'][number] | null {
  return cells.reduce<HeatmapInput['cells'][number] | null>((best, c) => (c.messages > 0 && (!best || c.messages > best.messages) ? c : best), null)
}

/** 1.2k / 3.4M style for axis ticks. */
export function compact(n: number): string {
  if (Math.abs(n) >= 1_000_000) return `${trim(n / 1_000_000)}M`
  if (Math.abs(n) >= 1_000) return `${trim(n / 1_000)}k`
  return String(n)
}

function trim(n: number): string {
  return n >= 100 ? String(Math.round(n)) : n.toFixed(1).replace(/\.0$/, '')
}
