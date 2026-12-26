import { useEffect, useState } from 'react'

/**
 * The colors a chart draws with, read from the app's theme tokens (themes.css), so the canvas
 * follows the theme like the rest of the page. ECharts paints on a canvas and cannot use CSS
 * variables itself.
 *
 * The one data color is the brand (validated against each theme's card surface with the dataviz
 * validator: dark, AMOLED and light pass; the high-contrast theme's lighter brand is above the
 * categorical lightness band but well above 3:1, which is that theme's point). The previous period
 * is neutral gray: the current one is the story, the old one the reference.
 */
export interface ChartTokens {
  series: string
  previous: string
  surface: string
  text: string
  textSecondary: string
  muted: string
  grid: string
}

const FALLBACK: ChartTokens = {
  series: '#7667F5',
  previous: '#858B98',
  surface: '#2B2D33',
  text: '#F2F3F5',
  textSecondary: '#B5BAC3',
  muted: '#858B98',
  grid: '#34363E',
}

export function readChartTokens(root: HTMLElement = document.documentElement): ChartTokens {
  const css = getComputedStyle(root)
  const v = (name: string, fallback: string) => css.getPropertyValue(name).trim() || fallback
  return {
    series: v('--color-brand', FALLBACK.series),
    previous: v('--color-text-muted', FALLBACK.previous),
    surface: v('--color-bg-surface', FALLBACK.surface),
    text: v('--color-text-primary', FALLBACK.text),
    textSecondary: v('--color-text-secondary', FALLBACK.textSecondary),
    muted: v('--color-text-muted', FALLBACK.muted),
    grid: v('--color-bg-active', FALLBACK.grid),
  }
}

/** The chart tokens, read again whenever the theme (`data-theme` on <html>) changes. */
export function useChartTokens(): ChartTokens {
  const [tokens, setTokens] = useState(() => (typeof document === 'undefined' ? FALLBACK : readChartTokens()))
  useEffect(() => {
    const root = document.documentElement
    const observer = new MutationObserver(() => setTokens(readChartTokens(root)))
    observer.observe(root, { attributes: true, attributeFilter: ['data-theme', 'class', 'style'] })
    return () => observer.disconnect()
  }, [])
  return tokens
}

/** `color` mixed into `base` by `amount` (0..1), as hex: the light end of a one-hue ramp. */
export function mix(base: string, color: string, amount: number): string {
  const parse = (hex: string) => {
    const h = hex.replace('#', '')
    const full = h.length === 3 ? h.split('').map((c) => c + c).join('') : h.slice(0, 6)
    return [0, 2, 4].map((i) => parseInt(full.slice(i, i + 2), 16))
  }
  const a = parse(base)
  const b = parse(color)
  if (a.some(Number.isNaN) || b.some(Number.isNaN)) return color
  return `#${a.map((x, i) => Math.round(x + (b[i] - x) * amount).toString(16).padStart(2, '0')).join('')}`
}
