/* tslint:disable */
/* eslint-disable */

/** A device of a person. `domain`: the person's home instance, when it is not the
 * conversation's hub (docs/federation.md 9.3); absent for everyone of the hub's instance. */
export interface Identity { user: string; device: string; domain?: string }
/** A device and the public key it signs with. */
export interface Member extends Identity { signatureKey: Uint8Array }
/** A commit to send to the server, with the group information of the epoch it starts:
 *  pending until confirmCommit (when the server relays it back) or discardCommit. */
export interface Commit { commit: Uint8Array; welcome?: Uint8Array; epoch: number; groupInfo: Uint8Array }
export interface ExternalJoin { group: string; commit: Uint8Array; epoch: number; groupInfo: Uint8Array }
/** Entries to write and keys to delete, before sending what the operation produced. */
export interface Changes { put: Array<[Uint8Array, Uint8Array]>; delete: Uint8Array[] }
export interface Attachment {
    url: string; key: Uint8Array; sha256: Uint8Array; name: string; contentType: string
    size: number; width?: number; height?: number
}
/** A file ready to upload (`bytes`), and what its message carries for it to be opened. */
export interface SealedAttachment { bytes: Uint8Array; key: Uint8Array; sha256: Uint8Array }
export type Envelope =
| { type: 'text'; text: string; attachments?: Attachment[] }
| { type: 'edit'; target: string; text: string }
| { type: 'unsupported'; version: number; kind: string }
export type Incoming =
| { kind: 'message'; from: Identity; envelope: Envelope }
| { kind: 'commit'; from: Identity; epoch: number; added: Identity[]; removed: Identity[]; removedSelf: boolean }
| { kind: 'proposal'; from: Identity }
| { kind: 'own' }
export type Problem = 'notInConversation' | 'notListed' | 'keyMismatch'
export interface Review { unexpected: Array<Member & { problem: Problem }>; missing: Identity[] }
export interface Inspected {
    kind: 'message' | 'proposal' | 'commit' | 'welcome' | 'groupInfo' | 'keyPackage'
    group?: string; epoch?: number
}

/** How the page makes a request of the server's API, as the signed-in session:
 *  `path` starts with /api/, `body` is JSON text. Resolves with the answer's status and
 *  its body as text, whatever the status; rejects when the server was not reached. */
export type Transport = (method: 'GET' | 'POST' | 'PUT' | 'DELETE', path: string, body?: string) =>
Promise<{ status: number; body?: string }>

/** How far the device read a conversation's sequence, and of which group. */
export interface Cursor { generation: number; seq: number }
/** One thing to write. A `value` is opaque: keep it (encrypted) and hand it back as is. */
export type StoreOp =
| { op: 'setCursor'; conversationId: string; generation: number; seq: number }
| { op: 'clearCursor'; conversationId: string }
| { op: 'putMessage'; messageId: string; conversationId: string; seq: number; value: Uint8Array }
| { op: 'deleteMessage'; messageId: string }
| { op: 'putOutbox'; hash: Uint8Array; conversationId: string; value: Uint8Array }
| { op: 'deleteOutbox'; hash: Uint8Array }
| { op: 'addNotice'; conversationId: string; seq: number; value: Uint8Array }
/** This account compared its safety number with `user`, whose fingerprint was `value`. */
| { op: 'setVerified'; user: string; value: Uint8Array }
| { op: 'clearVerified'; user: string }
/** This device has the account's backup open: `value` is its root key (keep it encrypted,
 *  like the device's state). Kept on `resetDevice`. */
| { op: 'setBackupRoot'; value: Uint8Array }
/** Forgets the backup's root key and every queued record. */
| { op: 'clearBackup' }
/** `user`'s account key as the server last listed it (docs/e2ee.md §15); none: they have none. */
| { op: 'setAccountKey'; user: string; value?: Uint8Array }
/** Records to upload to the backup, and records uploaded (a set of ids). */
| { op: 'queueBackup'; ids: string[] }
| { op: 'dequeueBackup'; ids: string[] }
| { op: 'resetDevice' }
| { op: 'wipe' }
/** Everything one operation changes. `put` and `delete` are entries of the device's
 *  state: the values hold private keys. */
export interface Batch { put: Array<[Uint8Array, Uint8Array]>; delete: Uint8Array[]; ops: StoreOp[] }
/** Where the page keeps the device's state and the messages it decrypted. */
export interface Store {
    /** Every entry of the device's state written and not deleted, as [key, value]. */
    stateEntries(): Promise<Array<[Uint8Array, Uint8Array]>>
    cursor(conversationId: string): Promise<Cursor | undefined>
    /** The value of the message with this id. */
    message(messageId: string): Promise<Uint8Array | undefined>
    /** The values of a conversation's messages, by seq. */
    messages(conversationId: string): Promise<Uint8Array[]>
    /** The values of a conversation's notices, in the order they were added. */
    notices(conversationId: string): Promise<Uint8Array[]>
    /** The value kept under this hash of something being sent. */
    outbox(hash: Uint8Array): Promise<Uint8Array | undefined>
    /** The value of the last `setVerified` for `user` (none after `clearVerified`). */
    verified(user: string): Promise<Uint8Array | undefined>
    /** Everyone with a `setVerified` (and no `clearVerified` since). */
    verifiedUsers(): Promise<string[]>
    /** The ids of every message kept, of every conversation. */
    messageIds(): Promise<string[]>
    /** The value of the last `setAccountKey` for `user` (none when it had no value). Stays on `resetDevice`. */
    accountKey(user: string): Promise<Uint8Array | undefined>
    /** The value of the last `setBackupRoot` (none after `clearBackup` or `wipe`). */
    backupRoot(): Promise<Uint8Array | undefined>
    /** The ids queued and not dequeued. */
    backupPending(): Promise<string[]>
    /** Writes a batch whole, or nothing of it. In this order: `resetDevice` (erases the
     *  device's state, the cursors and the outbox; verifications and the backup stay) and
     *  `wipe` (erases everything), then
     *  `put` and `delete`, then the other ops as listed. `putMessage` replaces the
     *  message with the same id. */
    write(batch: Batch): Promise<void>
}

export type Body =
| { type: 'text'; text: string; attachments: Attachment[]; edited: boolean }
/** Sent by a newer app. */
| { type: 'unsupported'; version: number; kind: string }
/** It could not be decrypted, and never will be on this device. */
| { type: 'unreadable' }
/** A decrypted message. `author` is the account MLS authenticated, not what the server said. */
export interface StoredMessage { messageId: string; conversationId: string; seq: number; author: string; body: Body }
/** Something that happened to a conversation's group, to show in the conversation. */
export type Notice = { conversationId: string; seq: number } & (
| { kind: 'deviceAdded' | 'deviceRemoved'; user: string; device: string; by: string }
| { kind: 'suspicious'; user: string; device: string; problem: 'notInConversation' | 'keyMismatch' | 'unsigned' }
| { kind: 'rejoined' }
/** Someone whose safety number this account compared has other devices now. */
| { kind: 'verificationChanged'; user: string }
/** The account key this device knew for someone was replaced, or is no longer listed. */
| { kind: 'accountKeyChanged'; user: string })
/** What two people compare (docs/e2ee.md §6): 60 digits, and what a QR code of it carries. */
export interface SafetyNumber { digits: string; scannable: Uint8Array }
/** Whether this account compared safety numbers with someone, and whether it still holds. */
export type Trust = 'unverified' | 'verified' | 'changed'
/** The account's backup (docs/e2ee.md §15), for this device: `off` (the account has none),
 *  `locked` (it has one this device has not opened: ask for the recovery key) or `on`.
 *  `pending`: records this device has still to upload. */
export interface BackupStatus { state: 'off' | 'locked' | 'on'; records: number; bytes: number; maxBytes: number; pending: number }
/** The key of a call in an encrypted conversation (docs/e2ee.md §16): `key` is the text to
 *  give LiveKit (stretched with PBKDF2, as passphrases are), `index` its slot in LiveKit's key
 *  ring, from the group's `epoch`. */
export interface CallKey { epoch: number; index: number; key: string }
export type Update = { kind: 'message'; message: StoredMessage } | { kind: 'notice'; notice: Notice }
/** One item of a conversation's sequence, as the server numbered it. `message` is the
 *  message it created, as the server shows it (no text). */
export interface SequenceItem {
    seq: number; generation: number; kind: string; epoch: number
    senderId?: string; senderDevice?: string; messageId?: string; message?: unknown
}
export interface Sent { updates: Update[]; event: SequenceItem }
/** What an Engine call rejects with. `Server`: the server refused, or was not reached;
 *  `message` is the `error` of its answer when it had one (`rate_limited`, `forbidden`, …).
 *  `users`: with MembersWithoutDevices, who they are. */
export interface EngineFailure extends Error {
    code:
    | 'WrongEpoch' | 'Conflict' | 'DeviceExists' | 'Unsupported' | 'Server'
    | 'MembersWithoutDevices' | 'NobodyToAdd' | 'NotEncrypted' | 'Busy' | 'Protocol' | 'Store' | 'Closed' | 'NotInGroup'
    | 'NoBackup' | 'BackupExists' | 'WrongRecoveryKey' | 'BackupFull' | 'NotSigned'
    | 'UnknownGroup' | 'NotAMember' | 'BadIdentity' | 'NotInDirectory' | 'ProposalsPending' | 'NoSuchMember'
    | 'Malformed' | 'Unreadable' | 'Envelope' | 'State' | 'Mls'
    users?: string[]
}



/**
 * One browser profile of one person (see `dissonance_e2ee::Device`).
 */
export class Device {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    /**
     * A commit adding the devices of these key packages. Each must be in `directory`.
     */
    add(group: string, keyPackages: Uint8Array[], directory: Member[]): Commit;
    commitProposals(group: string): Commit;
    /**
     * The server accepted the pending commit. Returns the new group information.
     */
    confirmCommit(group: string): Uint8Array;
    createGroup(group: string): void;
    /**
     * A new device, with a fresh signing key.
     */
    static create(user: string, device: string): Device;
    discardCommit(group: string): void;
    encrypt(group: string, envelope: Envelope): Uint8Array;
    epoch(group: string): number;
    forgetGroup(group: string): void;
    groupInfo(group: string): Uint8Array;
    groups(): string[];
    hasPendingCommit(group: string): boolean;
    hasProposals(group: string): boolean;
    identity(): Identity;
    isMember(group: string): boolean;
    joinExternal(groupInfo: Uint8Array | number[]): ExternalJoin;
    /**
     * Joins the group a welcome invites this device to. Returns its id.
     */
    join(welcome: Uint8Array | number[]): string;
    keyPackages(count: number): Uint8Array[];
    lastResortKeyPackage(): Uint8Array;
    /**
     * This device asks to leave. Returns the proposal; another member commits it.
     */
    leave(group: string): Uint8Array;
    members(group: string): Member[];
    process(group: string, message: Uint8Array | number[]): Incoming;
    refresh(group: string): Commit;
    remove(group: string, devices: Identity[]): Commit;
    /**
     * The device as last saved: every entry written and not deleted, as [key, value].
     */
    static restore(entries: Array<[Uint8Array, Uint8Array]>): Device;
    /**
     * The group compared with the server's device list for the conversation's people.
     */
    review(group: string, directory: Member[], users: string[]): Review;
    signatureKey(): Uint8Array;
    /**
     * What changed since the last call. Save it before sending what the operation made.
     */
    takeChanges(): Changes;
}

/**
 * This browser profile's device at work (see `dissonance_e2ee::engine::Engine`): it
 * joins the groups of the person's encrypted conversations, reads each conversation's
 * sequence in order, sends, and looks after the groups.
 *
 * Calls may be made at any time: each waits for the ones made before it.
 */
export class Engine {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    /**
     * Uploads some of what is queued for the backup. Resolves with how many records are
     * still queued: call it again (now and then) until none are.
     */
    backUp(): Promise<number>;
    /**
     * Where the account's backup stands for this device.
     */
    backupStatus(): Promise<BackupStatus>;
    /**
     * The key of a call in this conversation when it is encrypted (catching up first),
     * or null when it is not (docs/e2ee.md §16). Rejects when the conversation is encrypted
     * and this browser has no key for it (`NotSigned`, `NotEncrypted`).
     */
    callKey(conversationId: string): Promise<CallKey | null>;
    /**
     * Catches up with a conversation and compares its group with the server's device
     * list. Call it when the person opens the conversation.
     */
    check(conversationId: string): Promise<Update[]>;
    /**
     * Turns the backup off for the account: the server deletes it.
     */
    disableBackup(): Promise<void>;
    /**
     * Turns the backup on for the account. Resolves with the recovery key, to show once
     * (52 characters in groups of 4). Rejects with `BackupExists` when the account has one.
     */
    enableBackup(): Promise<string>;
    /**
     * Turns encryption on in a conversation (or joins the group if someone just did).
     * `reset` starts a new group in a conversation that is already encrypted.
     */
    enable(conversationId: string, reset: boolean): Promise<Update[]>;
    /**
     * Whether `user`'s safety number comes from their account key (docs/e2ee.md §15).
     */
    hasAccountKey(user: string): Promise<boolean>;
    /**
     * An item of the conversation's sequence arrived on the socket: the payload of
     * `e2ee_event`, as it came.
     */
    ingest(conversationId: string, event: unknown): Promise<Update[]>;
    /**
     * What this device decrypted of one message, if it did.
     */
    message(messageId: string): Promise<StoredMessage | undefined>;
    /**
     * What this device decrypted of a conversation, by seq.
     */
    messages(conversationId: string): Promise<StoredMessage[]>;
    /**
     * A new recovery key for the backup this device has open; the old one stops working.
     */
    newRecoveryKey(): Promise<string>;
    /**
     * What happened to a conversation's group, in order.
     */
    notices(conversationId: string): Promise<Notice[]>;
    /**
     * Opens the account's backup with the recovery key the person typed, and restores
     * what it holds. Resolves with the messages it restored; rejects with
     * `WrongRecoveryKey` when the key does not open it.
     */
    openBackup(recoveryKey: string): Promise<StoredMessage[]>;
    /**
     * Opens this account's device: the one in `store`, or a new one. Registers it with
     * the server and makes sure key packages are published. Rejects with `Unsupported`
     * on a server without end-to-end encryption.
     */
    static open(transport: Transport, store: Store, userId: string): Promise<Engine>;
    /**
     * Tops up the key packages others take to add this device (call now and then).
     */
    refreshKeyPackages(): Promise<void>;
    /**
     * The safety number of this account and `user` in a conversation (docs/e2ee.md §6).
     */
    safetyNumber(conversationId: string, user: string): Promise<SafetyNumber>;
    /**
     * Encrypts and sends a message or an edit. It is settled (and in `updates`) once
     * the server took it.
     */
    send(conversationId: string, envelope: Envelope, replyTo?: string | null): Promise<Sent>;
    /**
     * Signing out: asks to leave every group, stops being a device, erases the store.
     * Every later call rejects with `Closed`.
     */
    signOut(): Promise<void>;
    /**
     * Catches up with a conversation: joins its group if this device is not in it, and
     * reads what it has not read of the sequence. Call it when a welcome arrives
     * (`e2ee_welcome`) and after reconnecting.
     */
    sync(conversationId: string): Promise<Update[]>;
    /**
     * Whether this account compared safety numbers with `user`, and whether it still holds.
     */
    trust(conversationId: string, user: string): Promise<Trust>;
    /**
     * Forgets that the safety number with `user` was compared.
     */
    unverify(user: string): Promise<void>;
    /**
     * The person compared the safety number with `user` and it matched.
     */
    verify(conversationId: string, user: string): Promise<void>;
    /**
     * This device's id on the server.
     */
    readonly deviceId: string;
}

/**
 * What kind of MLS message some bytes are, and its group and epoch, without decrypting.
 */
export function inspect(bytes: Uint8Array | number[]): Inspected;

/**
 * Decrypts a file downloaded from the server, with the key and the hash its message
 * carried. Throws (`Unreadable`) for anything that is not exactly what the sender
 * uploaded.
 */
export function openAttachment(sealed: Uint8Array | number[], key: Uint8Array | number[], sha256: Uint8Array | number[]): Uint8Array;

/**
 * Encrypts a file of a message with a key made for it alone (docs/e2ee.md §7). `bytes`
 * is what to upload; `key` and `sha256` go in the message's `Attachment`, with the path
 * the server gave the upload.
 */
export function sealAttachment(file: Uint8Array | number[]): SealedAttachment;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_device_free: (a: number, b: number) => void;
    readonly __wbg_engine_free: (a: number, b: number) => void;
    readonly device_add: (a: number, b: number, c: number, d: number, e: any, f: any) => void;
    readonly device_commitProposals: (a: number, b: number, c: number, d: number) => void;
    readonly device_confirmCommit: (a: number, b: number, c: number, d: number) => void;
    readonly device_create: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly device_createGroup: (a: number, b: number, c: number, d: number) => void;
    readonly device_discardCommit: (a: number, b: number, c: number, d: number) => void;
    readonly device_encrypt: (a: number, b: number, c: number, d: number, e: any) => void;
    readonly device_epoch: (a: number, b: number, c: number, d: number) => void;
    readonly device_forgetGroup: (a: number, b: number, c: number, d: number) => void;
    readonly device_groupInfo: (a: number, b: number, c: number, d: number) => void;
    readonly device_groups: (a: number) => any;
    readonly device_hasPendingCommit: (a: number, b: number, c: number, d: number) => void;
    readonly device_hasProposals: (a: number, b: number, c: number, d: number) => void;
    readonly device_identity: (a: number) => any;
    readonly device_isMember: (a: number, b: number, c: number, d: number) => void;
    readonly device_join: (a: number, b: number, c: number, d: number) => void;
    readonly device_joinExternal: (a: number, b: number, c: number, d: number) => void;
    readonly device_keyPackages: (a: number, b: number, c: number) => void;
    readonly device_lastResortKeyPackage: (a: number, b: number) => void;
    readonly device_leave: (a: number, b: number, c: number, d: number) => void;
    readonly device_members: (a: number, b: number, c: number, d: number) => void;
    readonly device_process: (a: number, b: number, c: number, d: number, e: number, f: number) => void;
    readonly device_refresh: (a: number, b: number, c: number, d: number) => void;
    readonly device_remove: (a: number, b: number, c: number, d: number, e: any) => void;
    readonly device_restore: (a: number, b: any) => void;
    readonly device_review: (a: number, b: number, c: number, d: number, e: any, f: any) => void;
    readonly device_signatureKey: (a: number, b: number) => void;
    readonly device_takeChanges: (a: number) => any;
    readonly engine_backUp: (a: number) => any;
    readonly engine_backupStatus: (a: number) => any;
    readonly engine_callKey: (a: number, b: number, c: number) => any;
    readonly engine_check: (a: number, b: number, c: number) => any;
    readonly engine_deviceId: (a: number, b: number) => void;
    readonly engine_disableBackup: (a: number) => any;
    readonly engine_enable: (a: number, b: number, c: number, d: number) => any;
    readonly engine_enableBackup: (a: number) => any;
    readonly engine_hasAccountKey: (a: number, b: number, c: number) => any;
    readonly engine_ingest: (a: number, b: number, c: number, d: number, e: any) => void;
    readonly engine_message: (a: number, b: number, c: number) => any;
    readonly engine_messages: (a: number, b: number, c: number) => any;
    readonly engine_newRecoveryKey: (a: number) => any;
    readonly engine_notices: (a: number, b: number, c: number) => any;
    readonly engine_open: (a: number, b: any, c: any, d: number, e: number) => void;
    readonly engine_openBackup: (a: number, b: number, c: number) => any;
    readonly engine_refreshKeyPackages: (a: number) => any;
    readonly engine_safetyNumber: (a: number, b: number, c: number, d: number, e: number) => any;
    readonly engine_send: (a: number, b: number, c: number, d: number, e: any, f: number, g: number) => void;
    readonly engine_signOut: (a: number) => any;
    readonly engine_sync: (a: number, b: number, c: number) => any;
    readonly engine_trust: (a: number, b: number, c: number, d: number, e: number) => any;
    readonly engine_unverify: (a: number, b: number, c: number) => any;
    readonly engine_verify: (a: number, b: number, c: number, d: number, e: number) => any;
    readonly inspect: (a: number, b: number, c: number) => void;
    readonly openAttachment: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => void;
    readonly sealAttachment: (a: number, b: number, c: number) => void;
    readonly __wasm_bindgen_func_elem_2541: (a: number, b: number, c: number, d: any) => void;
    readonly __wasm_bindgen_func_elem_2575: (a: number, b: number, c: any, d: any) => void;
    readonly __wbindgen_export: (a: number, b: number) => number;
    readonly __wbindgen_export2: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_export3: (a: number, b: number, c: number) => void;
    readonly __wbindgen_export4: (a: number) => void;
    readonly __wbindgen_export5: () => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_export6: (a: number, b: number) => void;
    readonly __wbindgen_export7: (a: number, b: number) => void;
    readonly __wbindgen_add_to_stack_pointer: (a: number) => number;
    readonly __wbindgen_export8: (a: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
