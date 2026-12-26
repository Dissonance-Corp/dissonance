import { describe, it, expect, vi } from 'vitest'
import { fireEvent, render, screen } from '@testing-library/react'
import { RangeSlider } from './RangeSlider'

describe('RangeSlider', () => {
  it('is a native range input that reports changes', () => {
    const onChange = vi.fn()
    render(<RangeSlider value={30} onChange={onChange} aria-label="Volume" />)
    const input = screen.getByRole('slider', { name: 'Volume' })
    expect(input).toHaveClass('dissonance-range')

    fireEvent.change(input, { target: { value: '80' } })
    expect(onChange).toHaveBeenCalled()
  })

  it('fills the groove up to the value, within min and max', () => {
    const { rerender } = render(<RangeSlider value={-50} min={-100} max={0} onChange={() => {}} aria-label="s" />)
    const fill = () => screen.getByRole('slider').style.getPropertyValue('--fill')
    expect(fill()).toBe('calc(9px + (100% - 18px) * 0.5)')

    rerender(<RangeSlider value={300} max={200} onChange={() => {}} aria-label="s" />)
    expect(fill()).toBe('calc(9px + (100% - 18px) * 1)')
  })

  it('draws one tick per interval plus the end', () => {
    const { container } = render(<RangeSlider value={0} ticks={10} onChange={() => {}} aria-label="s" />)
    expect(container.querySelectorAll('[aria-hidden] > span')).toHaveLength(11)
  })
})
