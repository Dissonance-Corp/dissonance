import { describe, expect, it } from 'vitest'
import { logActionKey, logRoleChange, logSubject } from './adminLogActions'
import pages from '@/i18n/catalog/pages.json'

describe('admin log labels', () => {
  it('names the team actions inside servers, and every key exists', () => {
    const cases: Record<string, string> = {
      'team.member.kick': 'admin.logs.action.team.kick',
      'team.member.voice_move': 'admin.logs.action.team.voiceMove',
      'team.message.unpin': 'admin.logs.action.team.pin',
      'team.role.update': 'admin.logs.action.team.roles',
      'team.sound.create': 'admin.logs.action.team.media',
      'team.something.new': 'admin.logs.action.team.other',
      'server.enter_hidden': 'admin.logs.action.enterHidden',
      'user.role': 'admin.logs.action.role',
      'user.suspend': 'admin.logs.action.suspend',
      'user.unsuspend': 'admin.logs.action.unsuspend',
    }
    for (const [action, key] of Object.entries(cases)) {
      expect(logActionKey(action)).toBe(key)
      expect(pages).toHaveProperty([key])
    }
    expect(logActionKey('made.up')).toBeNull()
  })

  it('says where and to whom', () => {
    expect(logSubject({ name: 'Casa Azul', channel: 'geral', target: 'Ana' })).toBe('Casa Azul #geral · Ana')
    expect(logSubject({ name: 'Casa Azul', target: 'Ana', ip: '1.2.3.4' })).toBe('Casa Azul · Ana')
    expect(logSubject({ email: 'a@b.c' })).toBe('a@b.c')
    expect(logSubject(null)).toBe('')
  })

  it('reads a role change, and every role has a label', () => {
    expect(logRoleChange({ name: 'Ana', from: 'member', to: 'staff' })).toEqual({ from: 'member', to: 'staff' })
    expect(logRoleChange({ name: 'Ana' })).toBeNull()
    for (const role of ['owner', 'admin', 'staff', 'member']) expect(pages).toHaveProperty([`admin.role.${role}`])
  })
})
