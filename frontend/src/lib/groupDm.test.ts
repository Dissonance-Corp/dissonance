import { describe, expect, it } from 'vitest'
import { canRemoveMember, conversationTitle, groupLineText, isGroupLine, otherMembers, roomLeft, GROUP_MAX } from './groupDm'

const ana = { id: 'a', displayName: 'Ana' }
const bruno = { id: 'b', displayName: 'Bruno' }
const carla = { id: 'c', displayName: 'Carla' }

// Echoes the key and its values, so the tests read what was asked for.
const t = (key: string, options?: Record<string, unknown>) =>
  `${key}${options ? ' ' + Object.entries(options).map(([k, v]) => `${k}=${v}`).join(' ') : ''}`

describe('conversationTitle', () => {
  it('a one-to-one conversation is called after the other person', () => {
    expect(conversationTitle({ kind: 'direct', recipient: bruno }, 'a')).toBe('Bruno')
    // Conversations from before groups have no kind.
    expect(conversationTitle({ recipient: bruno }, 'a')).toBe('Bruno')
  })

  it('a group is called by its name', () => {
    expect(conversationTitle({ kind: 'group', name: ' Jogatina ', members: [ana, bruno, carla] }, 'a')).toBe('Jogatina')
  })

  it('a group without a name is called after the other people', () => {
    expect(conversationTitle({ kind: 'group', name: null, members: [ana, bruno, carla] }, 'a')).toBe('Bruno, Carla')
    expect(conversationTitle({ kind: 'group', name: '   ', members: [ana, bruno, carla] }, 'c')).toBe('Ana, Bruno')
  })

  it('nothing to call yet', () => {
    expect(conversationTitle(undefined, 'a')).toBe('')
    expect(conversationTitle({ kind: 'direct', recipient: null }, 'a')).toBe('')
  })
})

describe('who may do what', () => {
  const group = { kind: 'group' as const, ownerId: 'a', members: [ana, bruno, carla] }

  it('only the owner removes someone else, and never themselves that way', () => {
    expect(canRemoveMember(group, 'a', 'b')).toBe(true)
    expect(canRemoveMember(group, 'a', 'a')).toBe(false)
    expect(canRemoveMember(group, 'b', 'c')).toBe(false)
    expect(canRemoveMember({ kind: 'direct', ownerId: 'a' }, 'a', 'b')).toBe(false)
    expect(canRemoveMember(group, undefined, 'b')).toBe(false)
  })

  it('a group holds ten people', () => {
    expect(GROUP_MAX).toBe(10)
    expect(roomLeft(group)).toBe(7)
    expect(roomLeft({ kind: 'group', members: Array.from({ length: 10 }, (_, i) => ({ id: String(i), displayName: 'x' })) })).toBe(0)
  })

  it('the others are everyone but me', () => {
    expect(otherMembers([ana, bruno, carla], 'b')).toEqual([ana, carla])
    expect(otherMembers(undefined, 'b')).toEqual([])
  })
})

describe('lines about the group', () => {
  it('tells them from messages', () => {
    expect(isGroupLine('member_added')).toBe(true)
    expect(isGroupLine('renamed')).toBe(true)
    expect(isGroupLine('default')).toBe(false)
    expect(isGroupLine('welcome')).toBe(false)
    expect(isGroupLine(undefined)).toBe(false)
  })

  it('says who did what to whom', () => {
    const users = [
      { id: 'b', name: 'Bruno' },
      { id: 'c', name: 'Carla' },
    ]
    expect(groupLineText(t, 'member_added', 'Ana', { users })).toBe('dm.line.added actor=Ana names=Bruno, Carla')
    expect(groupLineText(t, 'member_removed', 'Ana', { users: [users[0]] })).toBe('dm.line.removed actor=Ana names=Bruno')
    expect(groupLineText(t, 'member_left', 'Carla', {})).toBe('dm.line.left actor=Carla')
  })

  it('a rename shows the new name, or that the name was taken away', () => {
    expect(groupLineText(t, 'renamed', 'Ana', { name: 'Sexta' })).toBe('dm.line.renamed actor=Ana name=Sexta')
    expect(groupLineText(t, 'renamed', 'Ana', { name: null })).toBe('dm.line.unnamed actor=Ana')
  })

  it('someone whose name is gone still gets a word', () => {
    expect(groupLineText(t, 'member_added', 'Ana', { users: [{ id: 'x', name: null }] })).toBe('dm.line.added actor=Ana names=chat.unknownUser')
  })
})
