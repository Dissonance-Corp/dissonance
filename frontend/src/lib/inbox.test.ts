import { describe, it, expect } from 'vitest'
import i18n from '@/i18n'
import { itemAvatar, itemTarget, itemText, type InboxItem } from './inbox'

const at = '2026-11-19T10:00:00Z'
const t = i18n.t.bind(i18n)

describe('inbox items', () => {
  it('a mention goes to its message; a thread opens beside its channel', () => {
    const mention: InboxItem = {
      id: '1',
      kind: 'mention',
      read: false,
      createdAt: at,
      data: { serverId: 's', channelId: 'c', channelName: 'geral', serverName: 'Gaming Night', messageId: 'm', authorName: 'Ana', authorAvatar: '/a.png', preview: 'oi @Bia' },
    }
    expect(itemTarget(mention)).toEqual({ path: '/app/servers/s/channels/c', messageId: 'm' })
    expect(itemAvatar(mention)).toEqual({ name: 'Ana', url: '/a.png' })

    const inThread: InboxItem = { ...mention, data: { ...mention.data, channelId: 't', parentChannelId: 'c' } }
    expect(itemTarget(inThread)).toEqual({
      path: '/app/servers/s/channels/c',
      messageId: 'm',
      thread: { id: 't', parentChannelId: 'c' },
    })

    const text = itemText(mention, t)
    expect(text.title).toContain('Ana')
    expect(text.title).toContain('#geral')
    expect(text.body).toBe('oi @Bia')
    expect(text.place).toBe('Gaming Night')
  })

  it('a message with only an attachment still says something', () => {
    const reply: InboxItem = {
      id: '2',
      kind: 'reply',
      read: false,
      createdAt: at,
      data: { serverId: 's', channelId: 'c', messageId: 'm', preview: '' },
    }
    expect(itemText(reply, t).body).toBe(t('inbox.attachment'))
  })

  it('reminders, calendar and friends go to their place', () => {
    const dmReminder: InboxItem = {
      id: '3',
      kind: 'reminder',
      read: false,
      createdAt: at,
      data: { scope: 'dm', serverId: null, channelId: 'conv', messageId: 'm', authorName: 'Ana', preview: 'pagar' },
    }
    expect(itemTarget(dmReminder)).toEqual({ path: '/app/dm/conv', messageId: 'm' })
    expect(itemAvatar(dmReminder)).toBeNull()

    const event: InboxItem = {
      id: '4',
      kind: 'calendar',
      read: false,
      createdAt: at,
      data: { notice: 'invited', eventId: 'e', title: 'Raid', startsAt: at, by: 'Ana' },
    }
    expect(itemTarget(event)).toEqual({ path: '/app/calendar?event=e' })
    expect(itemText(event, t).title).toBe(t('calendar.notice.invited', { name: 'Ana', title: 'Raid' }))

    const request: InboxItem = {
      id: '5',
      kind: 'friend_request',
      read: false,
      createdAt: at,
      data: { fromId: 'u', fromName: 'Ana', fromAvatar: null, friendshipId: 'f' },
    }
    expect(itemTarget(request)).toEqual({ path: '/app/friends?tab=pending' })
    expect(itemText(request, t).title).toBe(t('notif.friendRequestFrom', { name: 'Ana' }))
  })

  it('a notice about the plan of a server goes to the server and says what happened', () => {
    const notice = (kind: string): InboxItem =>
      ({ id: '9', kind: 'billing', read: false, createdAt: at, data: { notice: kind, serverId: 's1', serverName: 'Casa' } }) as InboxItem

    expect(itemTarget(notice('payment_failed'))).toEqual({ path: '/app/servers/s1' })
    expect(itemAvatar(notice('payment_failed'))).toBeNull()

    expect(itemText(notice('payment_failed'), t)).toEqual({
      title: 'O pagamento das vagas de Casa falhou',
      body: 'A cobrança será tentada de novo. Confira o cartão para o servidor não voltar ao plano gratuito.',
    })
    expect(itemText(notice('trial_ending'), t).title).toBe('O teste de Casa acaba amanhã')
    expect(itemText(notice('back_to_free'), t)).toEqual({
      title: 'Casa voltou ao plano gratuito',
      body: 'Nada foi apagado. O que passa dos limites gratuitos só não pode crescer.',
    })
    // A notice a newer server may send: read as the plainest one.
    expect(itemText(notice('something_new'), t).title).toBe('Casa voltou ao plano gratuito')
  })

  it('a notice about supporters names who pays and how many seats', () => {
    const notice = (kind: string, name: string | null): InboxItem =>
      ({ id: '9', kind: 'billing', read: false, createdAt: at, data: { notice: kind, serverId: 's1', serverName: 'Casa', seats: 2, name } }) as InboxItem

    expect(itemText(notice('supporter_ended', 'Bruno'), t)).toEqual({
      title: 'As vagas de um apoiador de Casa acabaram',
      body: 'Eram pagas por Bruno. Vagas pagas agora: 2. Ninguém é removido.',
    })
    // Someone whose account is gone.
    expect(itemText(notice('supporter_ended', null), t).body).toContain('Eram pagas por Alguém que saiu.')
    expect(itemText(notice('seats_kept', 'Ana'), t)).toEqual({
      title: 'Ana continua pagando vagas de Casa',
      body: 'Essas vagas são de Ana, não suas: acabam se Ana cancelar ou sair. Vagas: 2.',
    })
    expect(itemTarget(notice('seats_kept', 'Ana'))).toEqual({ path: '/app/servers/s1' })
  })
})
