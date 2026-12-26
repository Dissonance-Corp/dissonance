import { create } from 'zustand'
import type { Message } from '@/stores/messagingStore'

/**
 * The message box's state per channel or conversation (keyed by its id):
 *
 * - `drafts`: unsent text. Kept per signed-in user in `localStorage`, so it survives a
 *   restart. `owner` says whose drafts are loaded; without one nothing is saved.
 * - `files`, `replies`: attachments picked and the message being answered. Only in memory:
 *   they follow the chat while you switch, not across a restart.
 * - `returned`: text the server refused for going too fast (`lib/sendLimits.ts`); the box
 *   takes it back.
 * - `editRequest`: Up-arrow in an empty box asks the list to edit my last message.
 */
export interface PendingFile {
  file: File
  previewUrl?: string
  /** A picture to send hidden (lib/spoilerFile). */
  spoiler?: boolean
}

interface ComposerState {
  owner: string | null
  drafts: Record<string, string>
  files: Record<string, PendingFile[]>
  replies: Record<string, Message | null>
  returned: Record<string, string>
  editRequest: { key: string; messageId: string; nonce: number } | null

  setOwner: (userId: string | null) => void
  setDraft: (key: string, text: string) => void
  setFiles: (key: string, files: PendingFile[]) => void
  setReply: (key: string, message: Message | null) => void
  giveBack: (key: string, text: string) => void
  take: (key: string) => string | undefined
  requestEdit: (key: string, messageId: string) => void
  clearEditRequest: () => void
}

const STORAGE_PREFIX = 'dissonance.drafts.v1.'

function getStorage(): Storage | undefined {
  try {
    if (typeof window !== 'undefined' && window.localStorage) return window.localStorage
    if (typeof localStorage !== 'undefined') return localStorage
  } catch {
    return undefined
  }
}

function readDrafts(owner: string): Record<string, string> {
  try {
    const storage = getStorage()
    const raw = storage?.getItem(STORAGE_PREFIX + owner)
    const parsed = raw ? (JSON.parse(raw) as unknown) : null
    if (!parsed || typeof parsed !== 'object') return {}
    return Object.fromEntries(Object.entries(parsed).filter((e): e is [string, string] => typeof e[1] === 'string'))
  } catch {
    return {}
  }
}

function writeDrafts(owner: string | null, drafts: Record<string, string>) {
  if (!owner) return
  try {
    const storage = getStorage()
    storage?.setItem(STORAGE_PREFIX + owner, JSON.stringify(drafts))
  } catch {
    // Private window or full storage: drafts still work for this session.
  }
}

export const useComposerStore = create<ComposerState>((set, get) => ({
  owner: null,
  drafts: {},
  files: {},
  replies: {},
  returned: {},
  editRequest: null,

  setOwner: (userId) => {
    if (get().owner === userId) return
    // Another account: none of the previous one's drafts, files or replies stay.
    set({ owner: userId, drafts: userId ? readDrafts(userId) : {}, files: {}, replies: {}, returned: {}, editRequest: null })
  },

  setDraft: (key, text) =>
    set((s) => {
      if ((s.drafts[key] ?? '') === text) return s
      const drafts = { ...s.drafts }
      if (text.trim()) drafts[key] = text
      else delete drafts[key]
      writeDrafts(s.owner, drafts)
      return { drafts }
    }),

  setFiles: (key, files) => set((s) => ({ files: { ...s.files, [key]: files } })),

  setReply: (key, message) => set((s) => ({ replies: { ...s.replies, [key]: message } })),

  giveBack: (key, text) =>
    set((s) => {
      // Several refused in a row come back in the order they were written.
      const before = s.returned[key]
      return { returned: { ...s.returned, [key]: before ? `${before}\n${text}` : text } }
    }),

  take: (key) => {
    const text = get().returned[key]
    if (text === undefined) return undefined
    set((s) => {
      const rest = { ...s.returned }
      delete rest[key]
      return { returned: rest }
    })
    return text
  },

  requestEdit: (key, messageId) => set({ editRequest: { key, messageId, nonce: Date.now() } }),
  clearEditRequest: () => set({ editRequest: null }),
}))

/** Whether the chat has unsent text (the pencil mark in the channel and DM lists). */
export function useHasDraft(key: string | null | undefined) {
  return useComposerStore((s) => !!key && !!s.drafts[key]?.trim())
}
