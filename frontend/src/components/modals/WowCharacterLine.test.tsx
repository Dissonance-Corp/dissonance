import { describe, it, expect } from 'vitest'
import { render, screen } from '@testing-library/react'
import { WowCharacterLine } from './WowCharacterLine'

describe('WowCharacterLine', () => {
  it('shows class, race with faction crest, level, name and map', () => {
    render(
      <WowCharacterLine
        character={{
          name: 'Assefalu',
          race: 'Morto-vivo',
          raceFile: 'Scourge',
          class: 'Mago',
          classFile: 'MAGE',
          level: 10,
          zone: 'Thousand Needles',
        }}
      />
    )

    expect(screen.getByTestId('wow-class').textContent).toBe('Mago')
    expect(screen.getByTestId('wow-character-line').querySelector('svg.lucide')).toBeTruthy()
    expect(screen.getByTestId('wow-race').textContent).toBe('Morto-vivo')
    expect(screen.getByTestId('wow-race').querySelector('img')?.getAttribute('data-faction')).toBe('Horde')
    expect(screen.getByTestId('wow-level').textContent).toBe('10')
    expect(screen.getByTestId('wow-name').textContent).toBe('Assefalu')
    expect(screen.getByTestId('wow-zone').textContent).toBe('Thousand Needles')
  })

  it('says when the game last saved the character, and that it only saves on /reload or logout', () => {
    const at = Math.floor(Date.now() / 1000) - 12 * 60
    render(<WowCharacterLine character={{ name: 'Aa', classFile: 'MAGE', level: 3, at }} />)

    expect(screen.getByTestId('wow-updated').textContent).toBe('Atualizado há 12 min · O jogo só salva ao dar /reload ou sair')
  })

  it('leaves the save time out when it is not known', () => {
    render(<WowCharacterLine character={{ name: 'Aa', classFile: 'MAGE', level: 3 }} />)

    expect(screen.queryByTestId('wow-updated')).toBeNull()
  })

  it('uses the Alliance crest for an Alliance race', () => {
    render(<WowCharacterLine character={{ name: 'Aa', raceFile: 'Human', race: 'Humano', classFile: 'WARRIOR', level: 80 }} />)

    expect(screen.getByTestId('wow-race').querySelector('img')?.getAttribute('data-faction')).toBe('Alliance')
  })

  it('leaves out the map and the race when they are not known', () => {
    render(<WowCharacterLine character={{ name: 'Aa', classFile: 'ROGUE', level: 3 }} />)

    expect(screen.getByTestId('wow-class').textContent).toBe('Ladino')
    expect(screen.queryByTestId('wow-race')).toBeNull()
    expect(screen.queryByTestId('wow-zone')).toBeNull()
  })
})
