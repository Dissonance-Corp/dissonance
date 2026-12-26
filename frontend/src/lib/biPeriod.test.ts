import { describe, expect, it } from 'vitest'
import { addDays, change, clampRange, daysBetween, formatMinutes, isIsoDate, MAX_DAYS, periodStats, presetOf, presetRange, today } from './biPeriod'

// 01:30 UTC on Nov 13 is still Nov 12 in São Paulo (UTC−3).
const LATE_NIGHT = new Date('2026-11-13T01:30:00Z')

describe('biPeriod', () => {
  it('takes "today" in São Paulo, not in UTC', () => {
    expect(today(LATE_NIGHT)).toBe('2026-11-12')
    expect(today(new Date('2026-11-13T12:00:00Z'))).toBe('2026-11-13')
  })

  it('builds the presets ending today', () => {
    expect(presetRange('7d', LATE_NIGHT)).toEqual({ from: '2026-11-06', to: '2026-11-12' })
    expect(presetRange('30d', LATE_NIGHT)).toEqual({ from: '2026-10-14', to: '2026-11-12' })
    expect(presetRange('month', LATE_NIGHT)).toEqual({ from: '2026-11-01', to: '2026-11-12' })
    expect(daysBetween('2026-08-15', presetRange('90d', LATE_NIGHT).to)).toBe(90)
  })

  it('recognises a preset from its dates', () => {
    expect(presetOf('2026-11-06', '2026-11-12', LATE_NIGHT)).toBe('7d')
    expect(presetOf('2026-11-05', '2026-11-12', LATE_NIGHT)).toBeNull()
  })

  it('counts days across months and leap years', () => {
    expect(addDays('2028-02-28', 1)).toBe('2028-02-29')
    expect(addDays('2026-03-01', -1)).toBe('2026-02-28')
    expect(daysBetween('2026-01-01', '2026-12-31')).toBe(365)
  })

  it('puts a typed period in order and caps it at a year', () => {
    expect(clampRange('2026-11-12', '2026-11-01')).toEqual({ from: '2026-11-01', to: '2026-11-12' })
    const r = clampRange('2020-01-01', '2026-11-12')
    expect(daysBetween(r.from, r.to)).toBe(MAX_DAYS)
    expect(r.to).toBe('2026-11-12')
  })

  it('accepts only real dates', () => {
    expect(isIsoDate('2026-02-28')).toBe(true)
    expect(isIsoDate('2026-02-30')).toBe(false)
    expect(isIsoDate('13/11/2026')).toBe(false)
  })

  it('describes the change from the period before', () => {
    expect(change(150, 100)).toEqual({ kind: 'up', percent: 50 })
    expect(change(75, 100)).toEqual({ kind: 'down', percent: 25 })
    expect(change(100, 100)).toEqual({ kind: 'same' })
    expect(change(5, 0)).toEqual({ kind: 'new' })
    expect(change(0, 0)).toEqual({ kind: 'none' })
  })

  it('writes minutes in voice as hours and minutes', () => {
    expect(formatMinutes(45, 'pt-BR')).toBe('45 min')
    expect(formatMinutes(120, 'pt-BR')).toBe('2 h')
    expect(formatMinutes(125, 'pt-BR')).toBe('2 h 05 min')
    expect(formatMinutes(60_000, 'pt-BR')).toBe('1.000 h')
  })
})

describe('periodStats', () => {
  it('finds the average, the peak day and the best weekday', () => {
    // 2026-03-09 was a Monday.
    const s = periodStats([
      { date: '2026-03-09', value: 2 },
      { date: '2026-03-10', value: 8 },
      { date: '2026-03-11', value: 0 },
      { date: '2026-03-16', value: 4 },
      { date: '2026-03-17', value: 6 },
    ])
    expect(s.average).toBe(4)
    expect(s.peak).toEqual({ date: '2026-03-10', value: 8 })
    // Tuesdays: (8 + 6) / 2 = 7; Mondays: (2 + 4) / 2 = 3.
    expect(s.bestWeekday).toEqual({ weekday: 2, average: 7 })
  })

  it('has no peak nor best weekday when nothing happened', () => {
    expect(periodStats([{ date: '2026-03-09', value: 0 }])).toEqual({ average: 0, peak: null, bestWeekday: null })
    expect(periodStats([])).toEqual({ average: 0, peak: null, bestWeekday: null })
  })

  it('a tie keeps the first day', () => {
    expect(periodStats([{ date: '2026-03-09', value: 5 }, { date: '2026-03-10', value: 5 }]).peak?.date).toBe('2026-03-09')
  })
})
