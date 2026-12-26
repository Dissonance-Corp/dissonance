/**
 * Before sounds were kept in the account, each browser had a volume per group of cues
 * (`audioSettingsStore.cueVolumes`) and, per group, a file of the user's in IndexedDB
 * (`customCues`). On the first load with an account that has nothing saved, those move to the
 * account once (`soundSettingsStore.load`), then are cleared here.
 */

import type { SoundEvent } from './events'

export type LegacyGroup = 'join' | 'leave' | 'liveStart' | 'liveStop' | 'camera' | 'message' | 'nudge' | 'call' | 'controls'

/** The events each old group covered (its volume applies to all of them). */
export const LEGACY_GROUP_EVENTS: Record<LegacyGroup, SoundEvent[]> = {
  join: ['voiceJoin', 'personJoin'],
  leave: ['voiceLeave', 'personLeave'],
  liveStart: ['liveStart', 'watchStart'],
  liveStop: ['liveStop', 'watchStop'],
  camera: ['cameraOn', 'cameraOff'],
  message: ['message', 'dm', 'mention', 'reply'],
  nudge: ['nudge'],
  call: ['ring', 'calling'],
  controls: ['mute', 'unmute', 'deafen', 'undeafen'],
}

/** The events that played the group's own file (the "watching" notes and the calling beep never did). */
export const LEGACY_CUSTOM_EVENTS: Record<LegacyGroup, SoundEvent[]> = {
  ...LEGACY_GROUP_EVENTS,
  liveStart: ['liveStart'],
  liveStop: ['liveStop'],
  call: ['ring'],
  controls: [],
}

export function isLegacyGroup(key: string): key is LegacyGroup {
  return key in LEGACY_GROUP_EVENTS
}

const DB_NAME = 'dissonance-sounds'
const STORE = 'cues'

function openDb(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    if (typeof indexedDB === 'undefined') return reject(new Error('no IndexedDB'))
    const req = indexedDB.open(DB_NAME, 1)
    req.onupgradeneeded = () => req.result.createObjectStore(STORE)
    req.onsuccess = () => resolve(req.result)
    req.onerror = () => reject(req.error)
  })
}

async function run<T>(mode: IDBTransactionMode, fn: (store: IDBObjectStore) => IDBRequest<T>): Promise<T> {
  const db = await openDb()
  try {
    return await new Promise<T>((resolve, reject) => {
      const req = fn(db.transaction(STORE, mode).objectStore(STORE))
      req.onsuccess = () => resolve(req.result)
      req.onerror = () => reject(req.error)
    })
  } finally {
    db.close()
  }
}

/** The file this browser kept for an old group, or null. */
export async function readLegacyFile(group: LegacyGroup): Promise<ArrayBuffer | null> {
  try {
    const data = await run<unknown>('readonly', (s) => s.get(group))
    return data && typeof (data as ArrayBuffer).byteLength === 'number' ? (data as ArrayBuffer) : null
  } catch {
    return null
  }
}

/** Forgets every old file (after they moved to the account). */
export async function clearLegacyFiles(): Promise<void> {
  try {
    await run('readwrite', (s) => s.clear())
  } catch {
    // Nothing kept, or no storage here.
  }
}
