/**
 * Tests for TypingIndicator component.
 */

import { describe, it, expect } from 'vitest'
import { render, screen } from '@testing-library/react'
import { TypingIndicator } from './TypingIndicator'

describe('TypingIndicator', () => {
  it('takes no height, empty, when no users are typing', () => {
    render(<TypingIndicator users={[]} />)
    const row = screen.getByTestId('typing-indicator')
    expect(row).toBeEmptyDOMElement()
    expect(row).toHaveClass('h-0', 'shrink-0')
  })

  it('shows one user typing', () => {
    render(<TypingIndicator users={[{ userId: 'u1', displayName: 'Alice' }]} />)
    expect(screen.getByText(/Alice está digitando/i)).toBeInTheDocument()
  })

  it('shows two users typing', () => {
    render(
      <TypingIndicator
        users={[
          { userId: 'u1', displayName: 'Alice' },
          { userId: 'u2', displayName: 'Bob' },
        ]}
      />
    )
    expect(screen.getByText(/Alice e Bob estão digitando/i)).toBeInTheDocument()
  })

  it('shows generic message for 3+ users', () => {
    render(
      <TypingIndicator
        users={[
          { userId: 'u1', displayName: 'Alice' },
          { userId: 'u2', displayName: 'Bob' },
          { userId: 'u3', displayName: 'Charlie' },
        ]}
      />
    )
    expect(screen.getByText(/Várias pessoas estão digitando/i)).toBeInTheDocument()
  })
})
