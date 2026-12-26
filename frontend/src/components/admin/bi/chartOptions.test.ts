import { describe, expect, it } from 'vitest'
import { busiest, compact, dailyChartOption, heatmapOption } from './chartOptions'
import { mix, type ChartTokens } from './chartTheme'

const tokens: ChartTokens = {
  series: '#7667F5',
  previous: '#858B98',
  surface: '#2B2D33',
  text: '#F2F3F5',
  textSecondary: '#B5BAC3',
  muted: '#858B98',
  grid: '#34363E',
}

type Any = Record<string, any> // eslint-disable-line @typescript-eslint/no-explicit-any

describe('dailyChartOption', () => {
  const base = {
    labels: ['1 nov.', '2 nov.'],
    values: [10, 20],
    names: { current: 'Este período', previous: 'Período anterior' },
    format: (n: number) => String(n),
    tokens,
    ariaLabel: 'Atividade por dia',
  }

  it('draws the period before in gray behind the current one, with a legend', () => {
    const o = dailyChartOption({ ...base, previous: { labels: ['25 out.', '26 out.'], values: [5, 8] } }) as Any
    expect(o.series.map((s: Any) => [s.name, s.lineStyle.color, s.lineStyle.width])).toEqual([
      ['Período anterior', tokens.previous, 2],
      ['Este período', tokens.series, 2],
    ])
    expect(o.legend.data).toEqual(['Este período', 'Período anterior'])
    // Text in text tokens, never the series color.
    expect(o.legend.textStyle.color).toBe(tokens.textSecondary)
  })

  it('has a single y-axis and no legend for one series', () => {
    const o = dailyChartOption({ ...base, previous: null }) as Any
    expect(Array.isArray(o.yAxis)).toBe(false)
    expect(o.legend).toBeUndefined()
    expect(o.series).toHaveLength(1)
  })

  it('says both periods in the tooltip, day by day', () => {
    const o = dailyChartOption({ ...base, previous: { labels: ['25 out.', '26 out.'], values: [5, 8] } }) as Any
    const html = o.tooltip.formatter([{ dataIndex: 1 }])
    expect(html).toContain('2 nov.')
    expect(html).toContain('20')
    expect(html).toContain('Período anterior (26 out.): 8')
  })
})

describe('heatmapOption', () => {
  const input = {
    cells: [
      { weekday: 1, hour: 9, messages: 3 },
      { weekday: 5, hour: 21, messages: 12 },
    ],
    weekdayNames: ['seg', 'ter', 'qua', 'qui', 'sex', 'sáb', 'dom'],
    less: 'menos',
    more: 'mais',
    cellLabel: (w: number, h: number, n: number) => `${w}/${h}: ${n}`,
    tokens,
    ariaLabel: 'Quando a turma conversa',
  }

  it('fills every weekday × hour, Monday on top', () => {
    const o = heatmapOption(input) as Any
    const data = o.series[0].data as [number, number, number][]
    expect(data).toHaveLength(7 * 24)
    expect(data).toContainEqual([21, 4, 12])
    expect(data).toContainEqual([0, 6, 0])
    expect(o.yAxis.inverse).toBe(true)
    expect(o.yAxis.data[0]).toBe('seg')
  })

  it('uses one hue, from nearly the card color to the brand, with a gap between cells', () => {
    const o = heatmapOption(input) as Any
    const colors = o.visualMap.inRange.color as string[]
    expect(colors[0]).toBe(mix(tokens.surface, tokens.series, 0.08))
    expect(colors[colors.length - 1]).toBe(tokens.series)
    expect(o.visualMap.max).toBe(12)
    expect(o.series[0].itemStyle).toMatchObject({ borderColor: tokens.surface, borderWidth: 2 })
  })

  it('names the cell in the tooltip', () => {
    const o = heatmapOption(input) as Any
    expect(o.tooltip.formatter({ value: [21, 4, 12] })).toBe('5/21: 12')
  })
})

describe('helpers', () => {
  it('finds the busiest hour', () => {
    expect(busiest([{ weekday: 2, hour: 1, messages: 1 }, { weekday: 3, hour: 4, messages: 9 }])).toEqual({ weekday: 3, hour: 4, messages: 9 })
    expect(busiest([])).toBeNull()
  })

  it('shortens big axis numbers', () => {
    expect(compact(950)).toBe('950')
    expect(compact(1500)).toBe('1.5k')
    expect(compact(250_000)).toBe('250k')
    expect(compact(3_400_000)).toBe('3.4M')
  })

  it('mixes two colors, from one end to the other', () => {
    expect(mix(tokens.surface, tokens.series, 0)).toBe(tokens.surface.toLowerCase())
    expect(mix(tokens.surface, tokens.series, 1)).toBe(tokens.series.toLowerCase())
    expect(mix(tokens.surface, tokens.series, 0.5)).not.toBe(mix(tokens.surface, tokens.series, 0.2))
  })
})
