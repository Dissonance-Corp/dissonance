/**
 * What travels between a page and its encryption worker, and between the workers of the
 * tabs an account has open (docs/e2ee.md §8).
 */
import type { BackupStatus, CallKey, Envelope, Notice, SafetyNumber, Sent, StoredMessage, Trust, Update } from './pkg/dissonance_e2ee_wasm'

export type { Attachment, BackupStatus, Body, CallKey, Envelope, Notice, SafetyNumber, Sent, SequenceItem, StoredMessage, Trust, Update } from './pkg/dissonance_e2ee_wasm'

/** Each thing a page can ask of the engine: its arguments and what it answers. */
export interface Calls {
  /** Makes sure this browser's device is open. Rejects with `Unsupported` on a server without encryption. */
  open: { args: []; result: { deviceId: string } }
  /** Turns encryption on in a conversation; `reset` starts a new group in one that has it. */
  enable: { args: [conversationId: string, reset: boolean]; result: Update[] }
  /** Catches up and compares the group with the server's device list: on opening a conversation. */
  check: { args: [conversationId: string]; result: Update[] }
  /** Catches up: when a welcome arrives and after reconnecting. */
  sync: { args: [conversationId: string]; result: Update[] }
  /** The payload of an `e2ee_event` the socket pushed, as it came. */
  ingest: { args: [conversationId: string, event: unknown]; result: Update[] }
  send: { args: [conversationId: string, envelope: Envelope, replyTo?: string]; result: Sent }
  messages: { args: [conversationId: string]; result: StoredMessage[] }
  message: { args: [messageId: string]; result: StoredMessage | undefined }
  notices: { args: [conversationId: string]; result: Notice[] }
  refreshKeyPackages: { args: []; result: void }
  /** What this account and `user` compare (docs/e2ee.md §6). */
  safetyNumber: { args: [conversationId: string, user: string]; result: SafetyNumber }
  /** The person compared the number with `user` and it matched. */
  verify: { args: [conversationId: string, user: string]; result: void }
  unverify: { args: [user: string]; result: void }
  trust: { args: [conversationId: string, user: string]; result: Trust }
  /** Whether `user`'s safety number comes from their account key (docs/e2ee.md §15). */
  hasAccountKey: { args: [user: string]; result: boolean }
  /** The key of a call in this conversation (docs/e2ee.md §16), or null when it is not encrypted. */
  callKey: { args: [conversationId: string]; result: CallKey | null }
  /** The account's backup (docs/e2ee.md §15), for this browser. */
  backupStatus: { args: []; result: BackupStatus }
  /** Turns the backup on: the recovery key, to show once. */
  enableBackup: { args: []; result: string }
  /** A new recovery key for the backup; the old one stops working. */
  newRecoveryKey: { args: []; result: string }
  /** Opens the account's backup with the key the person typed: how many messages it restored. */
  openBackup: { args: [recoveryKey: string]; result: number }
  /** Turns the backup off: the server deletes it. */
  disableBackup: { args: []; result: void }
  /** Leaves every group, stops being a device and erases what this browser kept. */
  signOut: { args: []; result: void }
}
export type Op = keyof Calls

/**
 * Asking again does no harm, so these are asked again when the tab that had the engine
 * closes halfway. The others are not: the page is told, and decides.
 */
export const REPEATABLE: ReadonlySet<Op> = new Set<Op>([
  'open', 'check', 'sync', 'ingest', 'messages', 'message', 'notices', 'refreshKeyPackages', 'safetyNumber', 'verify', 'unverify', 'trust',
  'backupStatus', 'hasAccountKey', 'callKey',
])

/**
 * Why a call failed. `code` is the engine's (`Unsupported`, `NotEncrypted`,
 * `MembersWithoutDevices`, `Server`, …) or one of this layer's:
 * - `Unavailable`: the engine could not start in this browser (no IndexedDB, no WebCrypto);
 * - `Interrupted`: the tab that had the engine closed before answering;
 * - `Closed`: the account signed out.
 */
export interface Failure {
  code: string
  message: string
  /** With `MembersWithoutDevices`: who they are. */
  users?: string[]
}

export class E2eeError extends Error implements Failure {
  readonly code: string
  readonly users?: string[]
  constructor(failure: Failure) {
    super(failure.message)
    this.name = 'E2eeError'
    this.code = failure.code
    this.users = failure.users
  }
}

/** What a thrown value says, in a shape that crosses `postMessage`. */
export function failureOf(thrown: unknown): Failure {
  const error = thrown as Partial<Failure> | null | undefined
  const message = typeof error?.message === 'string' ? error.message : String(thrown)
  const code = typeof error?.code === 'string' ? error.code : 'Unavailable'
  return Array.isArray(error?.users) ? { code, message, users: error.users } : { code, message }
}

export type Answer = { ok: unknown } | { error: Failure }

/** Page to worker. */
export type FromPage =
  | { type: 'start'; userId: string }
  | { type: 'call'; id: number; op: Op; args: unknown[] }
  /**
   * A file of a message (docs/e2ee.md §7), done by this tab's worker itself: it needs no
   * engine, only the package. `seal`: encrypt `bytes` with a new key. `open`: download
   * `url` and decrypt it, refusing anything that is not the file `sha256` names.
   */
  | { type: 'seal'; id: number; bytes: Uint8Array }
  | { type: 'open'; id: number; url: string; key: Uint8Array; sha256: Uint8Array }

/** A file encrypted for upload, and what its message carries for it to be opened. */
export interface SealedFile {
  bytes: Uint8Array
  key: Uint8Array
  sha256: Uint8Array
}

/** Worker to page. */
export type ToPage =
  | ({ type: 'answer'; id: number } & Answer)
  /** Something changed in a conversation (whichever tab caused it). */
  | { type: 'updates'; conversationId: string; updates: Update[] }

/**
 * Between the workers of an account's tabs. Only one of them runs the engine: the one
 * that holds the account's lock. The others ask it.
 */
export type BetweenTabs =
  /** A new tab: who has the engine? */
  | { type: 'hello' }
  /** I do. */
  | { type: 'leader'; tab: string }
  | { type: 'request'; id: string; op: Op; args: unknown[] }
  | ({ type: 'response'; id: string } & Answer)
  | { type: 'updates'; conversationId: string; updates: Update[] }
  /** The account signed out: every tab stops. */
  | { type: 'closed' }
