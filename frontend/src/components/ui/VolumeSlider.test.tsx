import { describe, it, expect } from 'vitest'
import { useState } from 'react'
import { fireEvent, render, screen } from '@testing-library/react'
import { VolumeSlider } from './VolumeSlider'

function Harness({ initial = 70, min }: { initial?: number; min?: number }) {
  const [value, setValue] = useState(initial)
  return <VolumeSlider value={value} min={min} onValueChange={setValue} label="Volume" />
}

describe('VolumeSlider', () => {
  it('shows the value inside and changes with the slider', () => {
    render(<Harness />)
    expect(screen.getByText('70%')).toBeTruthy()

    fireEvent.change(screen.getByRole('slider', { name: 'Volume' }), { target: { value: '40' } })
    expect(screen.getByText('40%')).toBeTruthy()
  })

  it('mutes to 0 from the icon and brings the old volume back', () => {
    render(<Harness initial={65} />)

    fireEvent.click(screen.getByRole('button', { name: 'Mutar: Volume' }))
    expect(screen.getByText('0%')).toBeTruthy()

    fireEvent.click(screen.getByRole('button', { name: 'Desmutar: Volume' }))
    expect(screen.getByText('65%')).toBeTruthy()
  })

  it('has no mute button when it cannot reach 0', () => {
    render(<Harness initial={50} min={10} />)
    expect(screen.queryByRole('button')).toBeNull()
  })
})
