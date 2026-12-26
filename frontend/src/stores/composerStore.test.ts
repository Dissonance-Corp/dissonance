import { describe, it, expect, beforeEach } from 'vitest'
import { useComposerStore } from './composerStore'

const store = () => useComposerStore.getState()

describe('composerStore drafts', () => {
  beforeEach(() => {
    localStorage.clear()
    useComposerStore.setState({ owner: null, drafts: {}, files: {}, replies: {}, returned: {}, editRequest: null })
  })

  it("keeps each account's drafts across a restart", () => {
    store().setOwner('ana')
    store().setDraft('c1', 'meio escrito')
    store().setDraft('c2', 'outro')

    // A "restart": the store forgets, the browser doesn't.
    useComposerStore.setState({ owner: null, drafts: {} })
    store().setOwner('ana')
    expect(store().drafts).toEqual({ c1: 'meio escrito', c2: 'outro' })
  })

  it('another account sees none of them', () => {
    store().setOwner('ana')
    store().setDraft('c1', 'da ana')
    store().setReply('c1', null)
    store().setOwner('bruno')
    expect(store().drafts).toEqual({})
    expect(store().replies).toEqual({})
  })

  it('an emptied draft is forgotten', () => {
    store().setOwner('ana')
    store().setDraft('c1', 'x')
    store().setDraft('c1', '   ')
    expect(store().drafts.c1).toBeUndefined()
    expect(JSON.parse(localStorage.getItem('dissonance.drafts.v1.ana') ?? '{}')).toEqual({})
  })

  it('signed out: nothing is written', () => {
    store().setDraft('c1', 'sem dono')
    expect(localStorage.length).toBe(0)
  })
})
