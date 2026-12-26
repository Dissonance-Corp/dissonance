/**
 * End-to-end encryption for the account that is signed in (docs/e2ee.md): one client for
 * the whole app, started once the account is known and ended with the session.
 *
 * The rest of the app asks here, never the worker: everything in this file answers even
 * when encryption cannot run in this browser (it then says so, and encrypted messages
 * show that they cannot be read here).
 */
import { create } from 'zustand'
import i18n from '@/i18n'
import type { Attachment as ShownFile, Message } from '@/stores/messagingStore'
import { E2ee, type UpdatesListener } from './client'
import { fileId, fill, showPage, type Person } from './dm'
import { shownType } from './fileTypes'
import type { BackupStatus, StoredMessage } from './protocol'

export type E2eeStatus =
  /** Nobody is signed in, or the engine has not been started yet. */
  | 'off'
  | 'starting'
  /** This browser's device is open: registered, with key packages published. */
  | 'ready'
  /** Not in this browser, or not on this server. */
  | 'unavailable'

interface E2eeState {
  status: E2eeStatus
  /**
   * The account's backup (docs/e2ee.md §15), as this browser last heard: null until the
   * engine is ready, or when asking failed.
   */
  backup: BackupStatus | null
  /** This browser showed an encrypted conversation: the moment to offer the backup. */
  seenEncrypted: boolean
}

export const useE2eeStore = create<E2eeState>(() => ({
  status: 'off',
  backup: null,
  seenEncrypted: false,
}))

/** Asks the engine where the backup stands, and keeps the answer in the store. */
export async function refreshBackup(): Promise<BackupStatus | null> {
  const client = e2ee()
  let backup: BackupStatus | null = null
  try {
    backup = client ? await client.backupStatus() : null
  } catch {
    // Not known: the screens offer nothing until it is.
  }
  if (e2ee() === client) useE2eeStore.setState({ backup })
  return backup
}

/** An encrypted conversation is on screen. */
export function sawEncrypted() {
  if (!useE2eeStore.getState().seenEncrypted) useE2eeStore.setState({ seenEncrypted: true })
}

/**
 * What this browser remembers of the backup's prompts, per account: that it offered to
 * turn the backup on (`offered`), and that it asked for the recovery key (`asked`). Each is
 * shown once; the settings always have both.
 */
export function prompted(userId: string, what: 'offered' | 'asked'): boolean {
  try {
    return localStorage.getItem(`dissonance.e2ee.backup.${what}:${userId}`) === '1'
  } catch {
    return false
  }
}

export function markPrompted(userId: string, what: 'offered' | 'asked') {
  try {
    localStorage.setItem(`dissonance.e2ee.backup.${what}:${userId}`, '1')
  } catch {
    // Private mode: asked again next time.
  }
}

let current: { userId: string; client: E2ee; stopListening: () => void } | null = null
const listeners = new Set<UpdatesListener>()

/**
 * Starts encryption for the account: opens this browser's device in the background. Safe
 * to call again for the same account. `make` is for tests.
 */
export function startE2ee(userId: string, make: (userId: string) => E2ee = (id) => new E2ee(id)): void {
  if (current?.userId === userId) return
  stopE2ee()
  let client: E2ee
  try {
    client = make(userId)
  } catch {
    // No workers here.
    useE2eeStore.setState({ status: 'unavailable' })
    return
  }
  const stopListening = client.onUpdates((conversationId, updates) => {
    for (const listener of listeners) listener(conversationId, updates)
  })
  current = { userId, client, stopListening }
  useE2eeStore.setState({ status: 'starting' })
  client.open().then(
    () => {
      if (current?.client !== client) return
      useE2eeStore.setState({ status: 'ready' })
      void refreshBackup()
    },
    () => current?.client === client && useE2eeStore.setState({ status: 'unavailable' }),
  )
}

/** The account's client, or null when encryption is not running. */
export function e2ee(): E2ee | null {
  return current?.client ?? null
}

/**
 * Files of encrypted messages this page decrypted, as addresses it can show or save
 * (`blob:`), by file. Only in memory, and only for as long as the account is signed in
 * here.
 */
const opened = new Map<string, Promise<string>>()

/**
 * Downloads a file of an encrypted message from `url` (its link as it is now), checks it
 * against the hash its message carried and decrypts it (docs/e2ee.md §7). Each file is
 * fetched once; a failure is not kept, so asking again tries again.
 *
 * The address it gives is a `blob:` of this app's own origin, so the blob's type is never
 * the sender's word as it came: `shownType` keeps what a browser only paints or plays and
 * makes everything else an opaque download. A blob typed SVG or HTML, opened in a tab,
 * would run its scripts as the app.
 */
export function openFile(file: ShownFile, url: string): Promise<string> {
  const client = e2ee()
  if (!file.sealed || !client) return Promise.reject(new Error('unavailable'))
  const id = fileId(file.sealed.sha256)
  const known = opened.get(id)
  if (known) return known
  const opening = client.openFile(url, file.sealed.key, file.sealed.sha256).then((bytes) =>
    URL.createObjectURL(new Blob([bytes as Uint8Array<ArrayBuffer>], { type: shownType(file.contentType) })),
  )
  opened.set(id, opening)
  opening.catch(() => opened.delete(id))
  return opening
}

function forgetFiles() {
  for (const url of opened.values()) void url.then(URL.revokeObjectURL, () => undefined)
  opened.clear()
}

/** Stops without signing the device out (the page is done with the account). */
export function stopE2ee(): void {
  forgetFiles()
  if (!current) return
  current.stopListening()
  current.client.close()
  current = null
  useE2eeStore.setState({ status: 'off', backup: null, seenEncrypted: false })
}

/**
 * Before the session ends: this browser stops being a device of the account and erases
 * what it kept, in every tab. Never holds the sign-out back for long.
 */
export async function signOutE2ee(patienceMs = 5000): Promise<void> {
  const client = current?.client
  if (!client) return
  const gaveUp = new Promise<void>((resolve) => setTimeout(resolve, patienceMs))
  await Promise.race([client.signOut().catch(() => undefined), gaveUp])
  stopE2ee()
}

/** Told what changed in any encrypted conversation, in whichever tab it started. */
export function onE2eeUpdates(listener: UpdatesListener): () => void {
  listeners.add(listener)
  return () => listeners.delete(listener)
}

const t = (key: string, options?: Record<string, unknown>) => i18n.t(key, options)

/**
 * A page of history as loaded from the server, ready to show: catches up with the
 * conversation first when the page is the newest one (`latest`), then fills in what this
 * browser decrypted and the lines about the conversation's devices.
 */
export async function showEncrypted(conversationId: string, page: Message[], people: Person[], latest: boolean): Promise<Message[]> {
  const client = e2ee()
  if (!client) return showPage(t, page, null, people, latest)
  try {
    // Opening the conversation also compares its devices with the server's list.
    if (latest) await client.check(conversationId).catch(() => undefined)
    const [messages, notices] = await Promise.all([client.messages(conversationId), client.notices(conversationId)])
    const locked = useE2eeStore.getState().backup?.state === 'locked'
    return showPage(t, page, { messages, notices, locked }, people, latest)
  } catch {
    return showPage(t, page, null, people, latest)
  }
}

/** What this browser decrypted of one message, if anything. */
export async function decrypted(messageId: string): Promise<StoredMessage | undefined> {
  try {
    return await e2ee()?.message(messageId)
  } catch {
    return undefined
  }
}

/** One encrypted message that just arrived, with its text. */
export async function showOne(message: Message): Promise<Message> {
  if (!message.encrypted) return message
  return fill(t, message, await decrypted(message.id), e2ee() !== null, useE2eeStore.getState().backup?.state === 'locked')
}
