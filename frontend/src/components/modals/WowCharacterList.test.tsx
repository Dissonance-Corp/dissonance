import { describe, it, expect } from 'vitest'
import { render, screen, fireEvent } from '@testing-library/react'
import { WowCharacterList } from './WowCharacterList'
import type { ProfileWowCharacter } from '@/hooks/useUserProfile'

function entry(key: string, name: string, playingNow = false): ProfileWowCharacter {
  return {
    key,
    playingNow,
    lastPlayedAt: '2025-01-01T00:00:00Z',
    character: { name, classFile: 'MAGE', level: 10 },
  }
}

describe('WowCharacterList', () => {
  it('shows only the most recent character and hides the rest behind a toggle', () => {
    render(<WowCharacterList userId="u1" characters={[entry('a', 'Primeiro', true), entry('b', 'Segundo'), entry('c', 'Terceiro')]} />)

    expect(screen.getAllByTestId('wow-character-entry')).toHaveLength(1)
    expect(screen.getByTestId('wow-name').textContent).toBe('Primeiro')
    expect(screen.getByTestId('wow-characters-toggle').textContent).toContain('2')

    fireEvent.click(screen.getByTestId('wow-characters-toggle'))

    expect(screen.getAllByTestId('wow-character-entry')).toHaveLength(3)
    expect(screen.getAllByTestId('wow-name').map((n) => n.textContent)).toEqual(['Primeiro', 'Segundo', 'Terceiro'])
    expect(screen.getAllByTestId('wow-armory-button')).toHaveLength(3)
  })

  it('has no toggle with a single character', () => {
    render(<WowCharacterList userId="u1" characters={[entry('a', 'Unico', true)]} />)

    expect(screen.getAllByTestId('wow-character-entry')).toHaveLength(1)
    expect(screen.queryByTestId('wow-characters-toggle')).toBeNull()
  })

  it('marks the one being played now only when there are several', () => {
    const { rerender } = render(<WowCharacterList userId="u1" characters={[entry('a', 'Unico', true)]} />)
    expect(screen.queryByText('Jogando agora')).toBeNull()

    rerender(<WowCharacterList userId="u1" characters={[entry('a', 'Primeiro', true), entry('b', 'Segundo')]} />)
    expect(screen.getAllByText('Jogando agora')).toHaveLength(1)
  })
})
