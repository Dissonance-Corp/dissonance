/**
 * The server rail's layout: the order of my servers and folders of servers, kept
 * on the server per person (`GET/PUT /api/rail`, backend `Dissonance.Rail`). Pure functions:
 * every change makes a new list, tidied the way the server tidies it.
 */

export type RailServerItem = { server: string }
export type RailFolderItem = { folder: string; name: string | null; color: number | null; servers: string[] }
export type RailItem = RailServerItem | RailFolderItem

/** Folder colors (index 0–7, null = the brand color). The native client has the same list. */
export const FOLDER_COLORS = ['#5865F2', '#3BA55D', '#E67E22', '#ED4245', '#EB459E', '#9B59B6', '#1ABC9C', '#95A5A6']

export const isFolder = (item: RailItem): item is RailFolderItem => 'folder' in item

/** A folder's color (brand when none was picked). */
export const folderColor = (folder: RailFolderItem) => FOLDER_COLORS[folder.color ?? 0] ?? FOLDER_COLORS[0]

/** Folder names are at most this long (the server checks it too). */
export const FOLDER_NAME_MAX = 32

/** What is being dragged. */
export type Dragged = { server: string } | { folder: string }

/**
 * Where it is dropped:
 * - `gap`: between items, at `index` of the top-level list, or of a folder's servers (`inFolder`);
 * - `merge`: onto a top-level server: the two become a new folder;
 * - `into`: onto a folder: the server goes in, at the end.
 */
export type DropTarget =
  | { kind: 'gap'; index: number; inFolder?: string }
  | { kind: 'merge'; server: string }
  | { kind: 'into'; folder: string }

/**
 * Drops servers I'm not in and repeats, then empty folders; a folder of one becomes its
 * server. Servers missing from the layout (joined since) go on top, in `serverIds` order.
 */
export function arrange(items: RailItem[], serverIds: string[]): RailItem[] {
  const known = new Set(serverIds)
  const seen = new Set<string>()
  const out: RailItem[] = []
  for (const item of items) {
    if (isFolder(item)) {
      const kept = item.servers.filter((id) => known.has(id) && !seen.has(id))
      kept.forEach((id) => seen.add(id))
      if (kept.length === 1) out.push({ server: kept[0] })
      else if (kept.length > 1) out.push({ ...item, servers: kept })
    } else if (known.has(item.server) && !seen.has(item.server)) {
      seen.add(item.server)
      out.push({ server: item.server })
    }
  }
  const missing = serverIds.filter((id) => !seen.has(id)).map((id) => ({ server: id }))
  return [...missing, ...out]
}

/** A new folder's id (the server keeps what the client makes). */
export function newFolderId(): string {
  return typeof crypto !== 'undefined' && 'randomUUID' in crypto
    ? crypto.randomUUID()
    : `f-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}`
}

/** Tidies after a change: empty folders go, a folder of one becomes its server. */
function tidy(items: RailItem[]): RailItem[] {
  return items.flatMap<RailItem>((item) => {
    if (!isFolder(item)) return [item]
    if (item.servers.length === 0) return []
    if (item.servers.length === 1) return [{ server: item.servers[0] }]
    return [item]
  })
}

/** Moves `dragged` to `target`. Returns the same list when the move makes no sense. */
export function move(items: RailItem[], dragged: Dragged, target: DropTarget, makeId = newFolderId): RailItem[] {
  if ('folder' in dragged) {
    // A folder only moves between top-level items.
    if (target.kind !== 'gap' || target.inFolder) return items
    const from = items.findIndex((i) => isFolder(i) && i.folder === dragged.folder)
    if (from < 0) return items
    const out = [...items]
    const [folder] = out.splice(from, 1)
    out.splice(target.index > from ? target.index - 1 : target.index, 0, folder)
    return out
  }

  const id = dragged.server
  if (target.kind === 'merge' && target.server === id) return items
  // Where the server is now, so indexes after it can be corrected once it is taken out.
  const topFrom = items.findIndex((i) => !isFolder(i) && i.server === id)
  const folderFrom = items.find((i): i is RailFolderItem => isFolder(i) && i.servers.includes(id))
  if (topFrom < 0 && !folderFrom) return items
  const posInFolder = folderFrom ? folderFrom.servers.indexOf(id) : -1

  // Take it out (the folder it was in keeps its place for now, even if empty).
  let out: RailItem[] = items.flatMap((item, i) => {
    if (i === topFrom) return []
    if (isFolder(item) && item === folderFrom) return [{ ...item, servers: item.servers.filter((s) => s !== id) }]
    return [item]
  })

  switch (target.kind) {
    case 'gap': {
      if (target.inFolder) {
        out = out.map((item) => {
          if (!isFolder(item) || item.folder !== target.inFolder) return item
          const sameFolder = folderFrom?.folder === target.inFolder
          const at = sameFolder && target.index > posInFolder ? target.index - 1 : target.index
          const servers = [...item.servers]
          servers.splice(Math.min(at, servers.length), 0, id)
          return { ...item, servers }
        })
      } else {
        const at = topFrom >= 0 && target.index > topFrom ? target.index - 1 : target.index
        out.splice(Math.min(at, out.length), 0, { server: id })
      }
      break
    }
    case 'merge': {
      const at = out.findIndex((i) => !isFolder(i) && i.server === target.server)
      if (at < 0) return items
      out[at] = { folder: makeId(), name: null, color: null, servers: [target.server, id] }
      break
    }
    case 'into': {
      const at = out.findIndex((i) => isFolder(i) && i.folder === target.folder)
      if (at < 0) return items
      const folder = out[at] as RailFolderItem
      out[at] = { ...folder, servers: [...folder.servers, id] }
      break
    }
  }
  return tidy(out)
}

/** "Move up / down" from the menu: one step, among the server's neighbours (in its folder, or at the top level). */
export function step(items: RailItem[], serverId: string, by: -1 | 1): RailItem[] {
  const top = items.findIndex((i) => !isFolder(i) && i.server === serverId)
  if (top >= 0) {
    const to = top + by
    if (to < 0 || to >= items.length) return items
    const out = [...items]
    ;[out[top], out[to]] = [out[to], out[top]]
    return out
  }
  let changed = false
  const out = items.map((item) => {
    if (!isFolder(item)) return item
    const at = item.servers.indexOf(serverId)
    const to = at + by
    if (at < 0 || to < 0 || to >= item.servers.length) return item
    const servers = [...item.servers]
    ;[servers[at], servers[to]] = [servers[to], servers[at]]
    changed = true
    return { ...item, servers }
  })
  return changed ? out : items
}

/** Whether `step` can move the server that way. */
export function canStep(items: RailItem[], serverId: string, by: -1 | 1): boolean {
  return step(items, serverId, by) !== items
}

export function updateFolder(items: RailItem[], folderId: string, change: Partial<Pick<RailFolderItem, 'name' | 'color'>>): RailItem[] {
  return items.map((item) => (isFolder(item) && item.folder === folderId ? { ...item, ...change } : item))
}

/** "Ungroup": the folder's servers take its place. */
export function ungroup(items: RailItem[], folderId: string): RailItem[] {
  return items.flatMap<RailItem>((item) =>
    isFolder(item) && item.folder === folderId ? item.servers.map((server) => ({ server })) : [item]
  )
}
