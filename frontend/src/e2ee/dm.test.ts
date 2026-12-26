import { describe, expect, it } from 'vitest'
import type { Message } from '@/stores/messagingStore'
import { applyUpdates, e2eeLineText, explain, fileId, files, fill, isE2eeLine, memberNamed, noticeLine, personOf, previewText, showPage } from './dm'
import type { Attachment, Body, Notice, StoredMessage, Update } from './protocol'

// The key and what it was given: enough to tell the lines apart.
const t = (key: string, options?: Record<string, unknown>) => (options ? `${key} ${JSON.stringify(options)}` : key)

const people = [
  { id: 'ana', displayName: 'Ana' },
  { id: 'bruno', displayName: 'Bruno' },
]

const message = (id: string, extra: Partial<Message> = {}): Message => ({
  id,
  content: 'Mensagem criptografada. Atualize o Dissonance para ler.',
  channelId: 'conv',
  authorId: 'ana',
  authorName: 'Ana',
  authorAvatar: null,
  replyToId: null,
  editedAt: null,
  deleted: false,
  reactions: [],
  insertedAt: `2026-11-15T10:00:0${id.length}Z`,
  encrypted: true,
  ...extra,
})

const text = (value: string, edited = false): Body => ({ type: 'text', text: value, attachments: [], edited })
const stored = (messageId: string, seq: number, body: Body): StoredMessage => ({ messageId, conversationId: 'conv', seq, author: 'ana', body })
const added = (seq: number, device = 'd1'): Notice => ({ conversationId: 'conv', seq, kind: 'deviceAdded', user: 'bruno', device, by: 'bruno/d1' })

describe('what an encrypted message shows', () => {
  it('is what this browser decrypted', () => {
    expect(fill(t, message('m1'), stored('m1', 3, text('até as 9')))).toMatchObject({ content: 'até as 9', undecrypted: false, editedAt: null })
    // An edit the server did not date still says it was edited; one it dated keeps the date.
    expect(fill(t, message('m1'), stored('m1', 3, text('até as 10', true))).editedAt).toBeTruthy()
    const dated = message('m1', { editedAt: '2026-11-15T11:00:00Z' })
    expect(fill(t, dated, stored('m1', 3, text('até as 10', true))).editedAt).toBe('2026-11-15T11:00:00Z')
  })

  it('says why when there is no text, never the line the server keeps for old apps', () => {
    const cases: Array<[StoredMessage | undefined, boolean, string]> = [
      [stored('m1', 3, { type: 'unreadable' }), true, 'e2ee.unreadable'],
      [stored('m1', 3, { type: 'unsupported', version: 2, kind: 'text' }), true, 'e2ee.unsupported'],
      [undefined, true, 'e2ee.beforeJoin'],
      // No engine in this browser: nothing was read, and nothing will be.
      [undefined, false, 'e2ee.unreadable'],
    ]
    for (const [kept, available, expected] of cases) {
      expect(fill(t, message('m1'), kept, available)).toMatchObject({ content: expected, undecrypted: true })
    }
    // A browser kept out until the recovery key is typed (docs/e2ee.md §15) says so,
    // instead of blaming when it joined; what it did read stays as it was.
    expect(fill(t, message('m1'), undefined, true, true)).toMatchObject({ content: 'e2ee.lockedHere', undecrypted: true })
    expect(fill(t, message('m1'), stored('m1', 3, { type: 'unreadable' }), true, true).content).toBe('e2ee.unreadable')
    expect(fill(t, message('m1'), stored('m1', 3, text('lido')), true, true).content).toBe('lido')
  })

  it('leaves a deleted message and one that was never encrypted alone', () => {
    const deleted = message('m2', { deleted: true, content: '[deleted]' })
    expect(fill(t, deleted, undefined)).toBe(deleted)
    const plain = message('m3', { encrypted: false, content: 'em claro' })
    expect(fill(t, plain, stored('m3', 1, text('outra coisa')))).toBe(plain)
  })
})

describe('a page of an encrypted conversation', () => {
  const page = [message('m1'), message('m2'), message('m3')]
  const kept = [stored('m1', 2, text('um')), stored('m2', 5, text('dois')), stored('m3', 9, text('três'))]
  const shown = (notices: Notice[], latest = true) =>
    showPage(t, page, { messages: kept, notices }, people, latest).map((m) => (isE2eeLine(m.kind) ? `[${m.kind}]` : m.content))

  it('fills in the text and puts each line where it happened', () => {
    expect(shown([])).toEqual(['um', 'dois', 'três'])
    expect(shown([added(4), added(7, 'd2')])).toEqual(['um', '[e2ee_device_added]', 'dois', '[e2ee_device_added]', 'três'])
  })

  it('never starts with a line, and leaves older ones to the page they belong to', () => {
    // Seq 1 is before the first message here: it belongs to an older page.
    expect(shown([added(1), added(4)])).toEqual(['um', '[e2ee_device_added]', 'dois', 'três'])
  })

  it('ends with the lines that came after its last message only when it is the newest page', () => {
    expect(shown([added(12)])).toEqual(['um', 'dois', 'três', '[e2ee_device_added]'])
    expect(shown([added(12)], false)).toEqual(['um', 'dois', 'três'])
  })

  it('shows notes, and no lines, when the engine is not running', () => {
    const out = showPage(t, page, null, people, true)
    expect(out.map((m) => [m.content, m.undecrypted])).toEqual(Array(3).fill(['e2ee.unreadable', true]))
  })

  it('names whose device a line is about, and gives the same notice the same id', () => {
    const line = noticeLine(added(4), people, '2026-11-15T10:00:00Z')
    expect(line).toMatchObject({ kind: 'e2ee_device_added', authorId: 'bruno', authorName: 'Bruno', channelId: 'conv' })
    expect(noticeLine(added(4), people, '2026-11-15T12:00:00Z').id).toBe(line.id)
    expect(noticeLine(added(4, 'd2'), people, '2026-11-15T10:00:00Z').id).not.toBe(line.id)
    // Someone who is not in the conversation has no name here.
    const stranger: Notice = { conversationId: 'conv', seq: 6, kind: 'suspicious', user: 'mallory', device: 'd9', problem: 'notInConversation' }
    expect(noticeLine(stranger, people, 'now')).toMatchObject({ kind: 'e2ee_suspicious', authorName: null })
    expect(noticeLine({ conversationId: 'conv', seq: 8, kind: 'rejoined' }, people, 'now').kind).toBe('e2ee_rejoined')
    // The key that vouched for someone's devices was replaced or is gone: a line about them.
    const keyChanged: Notice = { conversationId: 'conv', seq: 9, kind: 'accountKeyChanged', user: 'bruno' }
    expect(noticeLine(keyChanged, people, 'now')).toMatchObject({ kind: 'e2ee_account_key_changed', authorId: 'bruno', authorName: 'Bruno' })
  })

  it('words each line', () => {
    expect(e2eeLineText(t, 'e2ee_device_added', 'Bruno')).toBe('e2ee.line.deviceAdded {"name":"Bruno"}')
    expect(e2eeLineText(t, 'e2ee_device_removed', 'Bruno')).toBe('e2ee.line.deviceRemoved {"name":"Bruno"}')
    expect(e2eeLineText(t, 'e2ee_suspicious', 'Bruno')).toBe('e2ee.line.suspicious {"name":"Bruno"}')
    expect(e2eeLineText(t, 'e2ee_rejoined', '')).toBe('e2ee.line.rejoined')
    expect(e2eeLineText(t, 'e2ee_account_key_changed', 'Bruno')).toBe('e2ee.line.accountKeyChanged {"name":"Bruno"}')
    expect(isE2eeLine('e2ee_account_key_changed')).toBe(true)
    expect(isE2eeLine('member_added')).toBe(false)
    expect(isE2eeLine(undefined)).toBe(false)
  })
})

describe('what the engine read, in a conversation that is on screen', () => {
  const shown = [message('m1', { content: 'um', undecrypted: false }), message('m2', { content: 'e2ee.beforeJoin', undecrypted: true })]
  const changed = (messageId: string, body: Body): Update => ({ kind: 'message', message: stored(messageId, 4, body) })

  it('replaces the text of an edited message, and of one that was read late', () => {
    const out = applyUpdates(t, shown, [changed('m1', text('um, editado', true)), changed('m2', text('dois'))], people)
    expect(out.map((m) => [m.content, m.undecrypted, Boolean(m.editedAt)])).toEqual([
      ['um, editado', false, true],
      ['dois', false, false],
    ])
  })

  it('adds a line once, and ignores a message that is not on screen', () => {
    const notice: Update = { kind: 'notice', notice: added(6) }
    const once = applyUpdates(t, shown, [notice, changed('m9', text('de outra página'))], people)
    expect(once.map((m) => m.kind ?? 'user')).toEqual(['user', 'user', 'e2ee_device_added'])
    expect(applyUpdates(t, once, [notice], people)).toBe(once)
  })

  it('changes nothing when nothing changed, or nothing is loaded', () => {
    expect(applyUpdates(t, shown, [changed('m1', text('um'))], people)).toBe(shown)
    expect(applyUpdates(t, [], [{ kind: 'notice', notice: added(6) }], people)).toEqual([])
  })
})

describe('words for the list and for failures', () => {
  it('previews the text this browser has, or a neutral line', () => {
    expect(previewText(t, stored('m1', 1, text('até as 9')))).toBe('até as 9')
    expect(previewText(t, stored('m1', 1, { type: 'unreadable' }))).toBe('e2ee.preview')
    expect(previewText(t, undefined)).toBe('e2ee.preview')
  })

  it('explains a failure in words a person can act on', () => {
    expect(explain(t, { code: 'MembersWithoutDevices', users: ['bruno', 'mallory'] }, people)).toBe(
      'e2ee.error.membersWithoutDevices {"names":"Bruno, chat.unknownUser"}'
    )
    expect(explain(t, { code: 'NobodyToAdd' }, people)).toBe('e2ee.error.nobodyToAdd')
    for (const code of ['Unsupported', 'Unavailable', 'Closed']) expect(explain(t, { code }, people)).toBe('e2ee.error.unavailable')
    // The server's own word, when the app has no words for it.
    expect(explain(t, { code: 'Server', message: 'something_new' }, people)).toBe('something_new')
    expect(explain(t, { code: 'Busy' }, people)).toBe('e2ee.error.generic')
    expect(explain(t, new Error('boom'), people)).toBe('e2ee.error.generic')
  })
})

describe('the files of an encrypted message', () => {
  const kept = (n: number, extra: Partial<Attachment> = {}): Attachment => ({
    url: `/uploads/${n}.bin`,
    key: new Uint8Array(32).fill(n),
    sha256: new Uint8Array(32).fill(100 + n),
    name: `foto ${n}.png`,
    contentType: 'image/png',
    size: 1000 + n,
    width: 800,
    ...extra,
  })
  // As the server serves them: a private signed link, a name and type that say nothing.
  const served = (n: number) => ({ id: `id${n}`, url: `/uploads/a/${n}.bin?e=1&s=x`, filename: 'encrypted.bin', size: 9, contentType: 'application/octet-stream' })

  it('show what the envelope says, downloaded through the links of the server', () => {
    const shown = files([served(1), served(2)], [kept(1), kept(2, { width: undefined })])
    expect(shown.map((a) => [a.url, a.filename, a.contentType, a.size, a.width, a.height])).toEqual([
      ['/uploads/a/1.bin?e=1&s=x', 'foto 1.png', 'image/png', 1001, 800, null],
      ['/uploads/a/2.bin?e=1&s=x', 'foto 2.png', 'image/png', 1002, null, null],
    ])
    expect(shown[0].sealed).toEqual({ key: new Uint8Array(32).fill(1), sha256: new Uint8Array(32).fill(101) })
    expect(shown[0].id).toBe(fileId(new Uint8Array(32).fill(101)))
  })

  it('never take the name of a type that can carry scripts: it becomes an opaque file', () => {
    const types = ['image/svg+xml', 'text/html', 'application/xhtml+xml', 'IMAGE/SVG+XML; charset=utf-8', 'image/x-made-up', '']
    const shown = files([], types.map((contentType, n) => kept(n + 1, { contentType })))
    expect(shown.map((a) => a.contentType)).toEqual(types.map(() => 'application/octet-stream'))
    // What a browser only paints or plays keeps its type, without parameters.
    expect(files([], [kept(1, { contentType: 'audio/webm;codecs=opus' })])[0].contentType).toBe('audio/webm')
  })

  it('fall back on the path in the envelope when the server has no link, or one that is not its own', () => {
    const shown = files([{ ...served(1), url: 'https://elsewhere.example/x' }], [kept(1), kept(2)])
    expect(shown.map((a) => a.url)).toEqual(['/uploads/1.bin', '/uploads/2.bin'])
  })

  it('leave out a file whose key or hash is not 32 bytes', () => {
    expect(files([], [kept(1, { key: new Uint8Array(3) }), kept(2)]).map((a) => a.filename)).toEqual(['foto 2.png'])
  })

  it('come with the message that holds them, and never as encrypted bytes', () => {
    const body: Body = { type: 'text', text: 'olha', attachments: [kept(1)], edited: false }
    const withFiles = { ...message('m1'), attachments: [served(1)] }
    expect(fill(t, withFiles, stored('m1', 1, body)).attachments?.[0].filename).toBe('foto 1.png')
    expect(fill(t, withFiles, undefined).attachments).toEqual([])
  })
})

describe('across instances (docs/federation.md 9.3)', () => {
  // The engine names people as the conversation does; the app shows its own accounts.
  const people = [
    { id: 'local-ana', displayName: 'Ana', person: 'ana-home' },
    { id: 'me', displayName: 'Eu', person: 'me@b.example' },
  ]

  it('a device line is about this app’s account for the engine’s name', () => {
    const notice: Notice = { conversationId: 'c', seq: 1, kind: 'deviceAdded', user: 'ana-home', device: 'd1', by: 'ana-home/d1' } as Notice
    expect(noticeLine(notice, people, 'now')).toMatchObject({ authorId: 'local-ana', authorName: 'Ana' })
  })

  it('names go both ways, and an account id is not taken for a name', () => {
    expect(personOf(people, 'me')).toBe('me@b.example')
    expect(personOf(people, 'someone-else')).toBe('someone-else')
    expect(memberNamed(people, 'ana-home')?.id).toBe('local-ana')
    expect(memberNamed(people, 'local-ana')).toBeUndefined()
  })
})
