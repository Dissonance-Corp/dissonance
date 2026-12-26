/**
 * What an encrypted conversation shows (docs/e2ee.md): the server's copy of a message has
 * no text, so the text is put in from what this browser decrypted, and what happened to
 * the conversation's devices becomes lines of it, like "Ana added Bruno" in a group.
 *
 * Pure: the engine's answers come in as arguments (session.ts asks for them). The native
 * app does the same in `dissonance-core/src/e2ee/glue.rs`.
 */
import { translateApiError } from '@/lib/apiErrors'
import type { Attachment as ShownFile, Message } from '@/stores/messagingStore'
import { shownType } from './fileTypes'
import type { Attachment, Failure, Notice, StoredMessage, Update } from './protocol'

type Translate = (key: string, options?: Record<string, unknown>) => string

export interface Person {
  id: string
  displayName: string
  /** Across instances: the name the engine knows them by (docs/federation.md 9.3). */
  person?: string
}

/** The member a person of the engine's is: by the conversation's name across instances. */
export function memberNamed<P extends Person>(people: P[], name: string): P | undefined {
  return people.find((p) => p.person === name) ?? people.find((p) => !p.person && p.id === name)
}

/** How the conversation names one of its members, for the engine. */
export function personOf(people: Person[], userId: string): string {
  return people.find((p) => p.id === userId)?.person ?? userId
}

export type E2eeLineKind =
  | 'e2ee_device_added'
  | 'e2ee_device_removed'
  | 'e2ee_suspicious'
  | 'e2ee_rejoined'
  | 'e2ee_verification_changed'
  | 'e2ee_account_key_changed'

const LINE_KINDS: readonly string[] = [
  'e2ee_device_added',
  'e2ee_device_removed',
  'e2ee_suspicious',
  'e2ee_rejoined',
  'e2ee_verification_changed',
  'e2ee_account_key_changed',
]

/** Whether a message is a line about the conversation's encryption. */
export function isE2eeLine(kind: string | undefined | null): kind is E2eeLineKind {
  return typeof kind === 'string' && LINE_KINDS.includes(kind)
}

/** The text of such a line. `name` is whose device it is about. */
export function e2eeLineText(t: Translate, kind: E2eeLineKind, name: string): string {
  switch (kind) {
    case 'e2ee_device_added':
      return t('e2ee.line.deviceAdded', { name })
    case 'e2ee_device_removed':
      return t('e2ee.line.deviceRemoved', { name })
    case 'e2ee_suspicious':
      return t('e2ee.line.suspicious', { name })
    case 'e2ee_rejoined':
      return t('e2ee.line.rejoined')
    case 'e2ee_verification_changed':
      return t('e2ee.line.verificationChanged', { name })
    case 'e2ee_account_key_changed':
      return t('e2ee.line.accountKeyChanged', { name })
  }
}

/**
 * What an encrypted message says when this browser has no text for it. `available`: the
 * engine is running here (when it is not, nothing can be read at all). `locked`: the
 * account has a backup this browser has not opened, so it is kept out of the account's
 * encrypted conversations until the recovery key is typed (docs/e2ee.md §15).
 */
function note(t: Translate, stored: StoredMessage | undefined, available: boolean, locked: boolean): string {
  if (stored?.body.type === 'unsupported') return t('e2ee.unsupported')
  if (stored || !available) return t('e2ee.unreadable')
  if (locked) return t('e2ee.lockedHere')
  // Never read by this device: it was sent before it joined.
  return t('e2ee.beforeJoin')
}

/** An encrypted message with what this browser decrypted of it (others come back as they are). */
export function fill(t: Translate, message: Message, stored: StoredMessage | undefined, available = true, locked = false): Message {
  if (!message.encrypted || message.deleted) return message
  if (stored?.body.type === 'text') {
    // The server does not always know of an edit made inside the encryption.
    const editedAt = stored.body.edited ? (message.editedAt ?? new Date().toISOString()) : message.editedAt
    const attachments = files(message.attachments ?? [], stored.body.attachments)
    return { ...message, content: stored.body.text, undecrypted: false, editedAt, attachments }
  }
  // What the server lists are encrypted bytes nobody here can open.
  return { ...message, content: note(t, stored, available, locked), undecrypted: true, attachments: [] }
}

const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('')

/** A stable id for a file of an encrypted message: the hash of its encrypted bytes. */
export const fileId = (sha256: Uint8Array) => `e2ee-${hex(sha256)}`

/**
 * The files of an encrypted message, as the app shows them: name, type, size and
 * dimensions from the envelope, with the key and hash that open them (docs/e2ee.md §7).
 *
 * The type is the sender's word, which the server never saw: it is kept only when it is a
 * picture, audio or video the browser merely shows, and is an opaque file otherwise
 * (`shownType`). A file called SVG or HTML is a download, never something the app opens.
 *
 * Where each is downloaded from is the server's attachment at the same place in the list
 * (with signed links on it is a private path, not the one in the envelope); the envelope's
 * path otherwise. Either way it is a file of this server, and the hash says whether what
 * comes back is the file the message refers to.
 */
export function files(served: ShownFile[], kept: Attachment[]): ShownFile[] {
  return kept
    .filter((file) => file.key.length === 32 && file.sha256.length === 32)
    .map((file) => {
      const at = kept.indexOf(file)
      const own = served[at]?.url?.startsWith('/uploads/') ? served[at] : undefined
      return {
        id: fileId(file.sha256),
        url: own?.url ?? file.url,
        filename: file.name,
        size: file.size,
        contentType: shownType(file.contentType),
        width: file.width ?? null,
        height: file.height ?? null,
        sealed: { key: file.key, sha256: file.sha256 },
      }
    })
}

const noticeKind = (notice: Notice): E2eeLineKind =>
  notice.kind === 'deviceAdded'
    ? 'e2ee_device_added'
    : notice.kind === 'deviceRemoved'
      ? 'e2ee_device_removed'
      : notice.kind === 'suspicious'
        ? 'e2ee_suspicious'
        : notice.kind === 'verificationChanged'
          ? 'e2ee_verification_changed'
          : notice.kind === 'accountKeyChanged'
            ? 'e2ee_account_key_changed'
            : 'e2ee_rejoined'

/** A notice as a line of the conversation. The same notice always gets the same id. */
export function noticeLine(notice: Notice, people: Person[], at: string): Message {
  const user = notice.kind === 'rejoined' ? '' : notice.user
  const device = notice.kind === 'rejoined' || notice.kind === 'verificationChanged' || notice.kind === 'accountKeyChanged' ? '' : notice.device
  return {
    id: `e2ee-notice:${notice.conversationId}:${notice.seq}:${notice.kind}:${device}`,
    content: '',
    channelId: notice.conversationId,
    // The engine's name for them, shown as this app's account.
    authorId: memberNamed(people, user)?.id ?? user,
    // Someone who is not in the conversation has no name here.
    authorName: memberNamed(people, user)?.displayName ?? null,
    authorAvatar: null,
    replyToId: null,
    editedAt: null,
    deleted: false,
    reactions: [],
    insertedAt: at,
    kind: noticeKind(notice),
  }
}

export interface Kept {
  messages: StoredMessage[]
  notices: Notice[]
  /** The account's backup is locked here (see `note`). */
  locked?: boolean
}

/**
 * A page of a conversation's history, as loaded from the server: the text of its encrypted
 * messages filled in, and the lines about its devices where they happened. `latest`: the
 * page is the newest one (lines after its last message belong to it).
 */
export function showPage(t: Translate, page: Message[], kept: Kept | null, people: Person[], latest: boolean): Message[] {
  const byId = new Map((kept?.messages ?? []).map((m) => [m.messageId, m]))
  const filled = page.map((m) => fill(t, m, byId.get(m.id), kept !== null, kept?.locked === true))
  const notices = kept?.notices ?? []
  const seqOf = (m: Message) => byId.get(m.id)?.seq
  const first = filled.map(seqOf).find((seq) => seq !== undefined)
  if (notices.length === 0 || first === undefined) return filled

  // A line goes after the last message that came before it in the conversation's
  // sequence, never first in the list (the list's first id is what "load older" asks
  // from), and those older than this page are left for the page they belong to.
  const pending = notices.filter((n) => n.seq > first)
  const out: Message[] = []
  for (const message of filled) {
    const seq = seqOf(message)
    while (seq !== undefined && pending.length > 0 && pending[0].seq < seq) {
      const notice = pending.shift() as Notice
      if (out.length > 0) out.push(noticeLine(notice, people, message.insertedAt))
    }
    out.push(message)
  }
  if (latest) {
    const at = out[out.length - 1]?.insertedAt ?? new Date().toISOString()
    for (const notice of pending) out.push(noticeLine(notice, people, at))
  }
  return out
}

/**
 * What the engine read, for a conversation that is on screen: an edit (or a text that
 * arrived late) replaces what a message shows, a notice becomes a line. A new message is
 * shown when the server's `new_message` for it arrives, not here.
 */
export function applyUpdates(t: Translate, shown: Message[], updates: Update[], people: Person[]): Message[] {
  if (shown.length === 0 || updates.length === 0) return shown
  let out = shown
  for (const update of updates) {
    if (update.kind === 'message') {
      const stored = update.message
      const at = out.findIndex((m) => m.id === stored.messageId)
      if (at === -1) continue
      const next = fill(t, { ...out[at], encrypted: true }, stored)
      if (next.content !== out[at].content || next.editedAt !== out[at].editedAt || next.undecrypted !== out[at].undecrypted) {
        out = [...out.slice(0, at), next, ...out.slice(at + 1)]
      }
    } else {
      const line = noticeLine(update.notice, people, new Date().toISOString())
      if (!out.some((m) => m.id === line.id)) out = [...out, line]
    }
  }
  return out
}

/** What the conversation list shows for an encrypted last message. */
export function previewText(t: Translate, stored: StoredMessage | undefined): string {
  return stored?.body.type === 'text' ? stored.body.text : t('e2ee.preview')
}

/** Why something could not be done, in words for a toast. */
export function explain(t: Translate, failure: Partial<Failure> | null | undefined, people: Person[]): string {
  switch (failure?.code) {
    case 'MembersWithoutDevices': {
      const names = (failure.users ?? []).map((id) => people.find((p) => p.id === id)?.displayName ?? t('chat.unknownUser'))
      return t('e2ee.error.membersWithoutDevices', { names: names.join(', ') })
    }
    case 'NobodyToAdd':
      return t('e2ee.error.nobodyToAdd')
    // The account has an account key and this browser is not signed by it (docs/e2ee.md §15).
    case 'NotSigned':
      return t('e2ee.error.notSigned')
    case 'Unsupported':
    case 'Unavailable':
    case 'Closed':
      return t('e2ee.error.unavailable')
    // What the server answered, in the app's words when it has them.
    case 'Server':
      return translateApiError(failure.message ?? null, t('e2ee.error.generic'))
    default:
      return t('e2ee.error.generic')
  }
}

/** A safety number's 60 digits in 12 groups of 5, three lines of four: how they are read aloud. */
export function groupedDigits(digits: string): string[] {
  const groups = digits.match(/.{1,5}/g) ?? []
  return [0, 4, 8].map((at) => groups.slice(at, at + 4).join('  ')).filter(Boolean)
}
