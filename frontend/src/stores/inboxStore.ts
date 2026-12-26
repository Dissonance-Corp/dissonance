import { create } from 'zustand'
import {
  fetchInbox,
  markInboxRead,
  removeInboxItem,
  PAGE_SIZE,
  TAB_KINDS,
  type InboxItem,
  type InboxTab,
} from '@/lib/inbox'

/**
 * My inbox (`lib/inbox`): the list the panel shows (one tab at a time), and how many items
 * are unread (the badge on the rail's key). Socket events (`useUserNotifications`) keep both
 * current on every device.
 */
interface InboxState {
  tab: InboxTab
  items: InboxItem[]
  unread: number
  loaded: boolean
  loading: boolean
  failed: boolean
  /** More past the last item. */
  hasMore: boolean
  /** The first page of `tab` (and the unread count). Also on every (re)join of my topic. */
  load: (tab?: InboxTab) => Promise<void>
  loadMore: () => Promise<void>
  /** `inbox_item`: a new one, on top. */
  add: (item: InboxItem) => void
  /** `inbox_read`. */
  applyRead: (payload: { ids?: string[]; all?: boolean }) => void
  /** `inbox_removed`. */
  applyRemoved: (ids: string[]) => void
  markRead: (ids: string[]) => Promise<void>
  markAllRead: () => Promise<void>
  remove: (id: string) => Promise<void>
}

const fits = (tab: InboxTab, item: InboxItem) => {
  const kinds = TAB_KINDS[tab]
  return !kinds || kinds.includes(item.kind)
}

export const useInboxStore = create<InboxState>((set, get) => ({
  tab: 'all',
  items: [],
  unread: 0,
  loaded: false,
  loading: false,
  failed: false,
  hasMore: false,

  load: async (tab = get().tab) => {
    set({ tab, loading: true, failed: false })
    try {
      const page = await fetchInbox({ kinds: TAB_KINDS[tab] })
      // A tab switched meanwhile: that load wins.
      if (get().tab !== tab) return
      set({ items: page.items, unread: page.unread, loaded: true, loading: false, hasMore: page.items.length >= PAGE_SIZE })
    } catch {
      if (get().tab === tab) set({ loading: false, failed: true })
    }
  },

  loadMore: async () => {
    const { tab, items, loading, hasMore } = get()
    const last = items[items.length - 1]
    if (loading || !hasMore || !last) return
    set({ loading: true })
    try {
      const page = await fetchInbox({ before: last.id, kinds: TAB_KINDS[tab] })
      if (get().tab !== tab) return
      const known = new Set(get().items.map((i) => i.id))
      set({
        items: [...get().items, ...page.items.filter((i) => !known.has(i.id))],
        unread: page.unread,
        loading: false,
        hasMore: page.items.length >= PAGE_SIZE,
      })
    } catch {
      set({ loading: false })
    }
  },

  add: (item) => {
    const { items, tab, unread } = get()
    if (items.some((i) => i.id === item.id)) return
    set({
      items: fits(tab, item) ? [item, ...items] : items,
      unread: item.read ? unread : unread + 1,
    })
  },

  applyRead: ({ ids, all }) => {
    const { items, unread } = get()
    if (all) {
      set({ items: items.map((i) => (i.read ? i : { ...i, read: true })), unread: 0 })
      return
    }
    if (!ids?.length) return
    const wanted = new Set(ids)
    const loaded = new Map(items.map((i) => [i.id, i]))
    // The server only sends ids that were unread there: those not loaded here (another tab,
    // an older page) count too; those already read here (by me, a moment ago) don't.
    const newlyRead = ids.filter((id) => !loaded.get(id)?.read).length
    set({
      items: items.map((i) => (wanted.has(i.id) && !i.read ? { ...i, read: true } : i)),
      unread: Math.max(0, unread - newlyRead),
    })
  },

  applyRemoved: (ids) => {
    const gone = new Set(ids)
    const { items, unread } = get()
    const unreadGone = items.filter((i) => gone.has(i.id) && !i.read).length
    set({ items: items.filter((i) => !gone.has(i.id)), unread: Math.max(0, unread - unreadGone) })
  },

  markRead: async (ids) => {
    const fresh = ids.filter((id) => get().items.some((i) => i.id === id && !i.read))
    if (fresh.length === 0) return
    // At once here; the socket's `inbox_read` then finds them read and changes nothing.
    get().applyRead({ ids: fresh })
    await markInboxRead({ ids: fresh }).catch(() => undefined)
  },

  markAllRead: async () => {
    if (get().unread === 0) return
    get().applyRead({ all: true })
    await markInboxRead({ all: true }).catch(() => undefined)
  },

  remove: async (id) => {
    get().applyRemoved([id])
    await removeInboxItem(id).catch(() => undefined)
  },
}))
