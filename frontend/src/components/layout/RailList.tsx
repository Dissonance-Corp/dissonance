/**
 * The servers part of the rail: my order and folders, arranged by dragging.
 *
 * - Drag a server above or below another item to move it; onto a server to make a folder of
 *   the two; onto a folder to put it in. A whole folder moves between items.
 * - A closed folder shows up to four of its servers in a 2×2 grid; open, its servers sit under
 *   a folder icon on a tinted band. Open or closed is kept on this device (railStore).
 * - Right-click a server to silence it, choose its notifications or "Move up / down"; a folder to rename it, color it or ungroup it.
 */
import { useState, type ReactNode } from 'react'
import * as ContextMenu from '@radix-ui/react-context-menu'
import * as Dialog from '@radix-ui/react-dialog'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import { ArrowDown, ArrowUp, Check, Folder, FolderOpen, Palette, Pencil, Ungroup } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import type { Server } from '@/hooks/useServers'
import {
  FOLDER_COLORS,
  FOLDER_NAME_MAX,
  canStep,
  folderColor,
  isFolder,
  move,
  step,
  ungroup,
  updateFolder,
  type Dragged,
  type DropTarget,
  type RailFolderItem,
  type RailItem,
} from '@/lib/rail'
import { useRailStore } from '@/stores/railStore'
import { ServerNotificationsItems } from './ServerNotificationsItems'

const CONTENT =
  'z-[90] min-w-[188px] rounded-[14px] border border-bg-surface bg-bg-column p-1.5 text-text-normal shadow-[0_18px_44px_rgba(0,0,0,0.6)] outline-none'
const ITEM =
  'flex h-8 cursor-pointer select-none items-center gap-2.5 rounded-lg px-2.5 text-[12.5px] font-semibold outline-none data-[highlighted]:bg-bg-surface data-[disabled]:cursor-not-allowed data-[disabled]:opacity-40'
const SEPARATOR = 'my-1.5 mx-1 h-px bg-line'
const ICON = 'shrink-0 text-text-muted'

const initials = (name: string) =>
  name
    .split(' ')
    .map((w) => w[0])
    .slice(0, 3)
    .join('')
    .toUpperCase()

interface Props {
  items: RailItem[]
  servers: Server[]
  selectedServerId: string | null
  unreadOf: (serverId: string) => number
  /** Draws one server's icon (the rail's own, with its call and unread marks). */
  renderServer: (server: Server) => ReactNode
  onChange: (items: RailItem[]) => void
}

export function RailList({ items, servers, selectedServerId, unreadOf, renderServer, onChange }: Props) {
  const { t } = useTranslation()
  const byId = new Map(servers.map((s) => [s.id, s]))
  const open = useRailStore((s) => s.open)
  const toggle = useRailStore((s) => s.toggle)
  const [dragged, setDragged] = useState<Dragged | null>(null)
  const [target, setTarget] = useState<DropTarget | null>(null)
  const [renaming, setRenaming] = useState<RailFolderItem | null>(null)

  const sameTarget = (a: DropTarget | null, b: DropTarget | null) => JSON.stringify(a) === JSON.stringify(b)

  // Over an item: where would it land? (`zones` from the pointer's height in the item.)
  function over(e: React.DragEvent, pick: (fraction: number) => DropTarget | null) {
    if (!dragged) return
    const r = e.currentTarget.getBoundingClientRect()
    const next = pick((e.clientY - r.top) / Math.max(r.height, 1))
    if (!next) return
    e.preventDefault()
    e.stopPropagation()
    e.dataTransfer.dropEffect = 'move'
    if (!sameTarget(next, target)) setTarget(next)
  }

  function drop(e: React.DragEvent) {
    e.preventDefault()
    e.stopPropagation()
    if (dragged && target) {
      const next = move(items, dragged, target)
      if (next !== items) onChange(next)
    }
    setDragged(null)
    setTarget(null)
  }

  const dragProps = (what: Dragged) => ({
    draggable: true,
    onDragStart: (e: React.DragEvent) => {
      e.stopPropagation()
      e.dataTransfer.effectAllowed = 'move'
      // Firefox only starts a drag that carries data.
      e.dataTransfer.setData('text/plain', 'server' in what ? what.server : what.folder)
      setDragged(what)
    },
    onDragEnd: () => {
      setDragged(null)
      setTarget(null)
    },
  })

  const isGap = (index: number, inFolder?: string) =>
    target?.kind === 'gap' && target.index === index && target.inFolder === inFolder
  const marker = (show: boolean) =>
    show ? (
      <span
        data-testid="rail-drop-line"
        className="pointer-events-none absolute -top-[5px] left-1/2 z-10 h-0.5 w-10 -translate-x-1/2 rounded bg-success"
      />
    ) : null

  // A top-level server, a server in an open folder, or a folder: drag source and drop target.
  function serverRow(server: Server, index: number, inFolder?: RailFolderItem) {
    const draggingServer = dragged !== null && 'server' in dragged
    const pick = (y: number): DropTarget | null => {
      if (inFolder) {
        if (!draggingServer) return null
        return { kind: 'gap', index: y < 0.5 ? index : index + 1, inFolder: inFolder.folder }
      }
      if (y < 0.25) return { kind: 'gap', index }
      if (y > 0.75) return { kind: 'gap', index: index + 1 }
      if (draggingServer && (dragged as { server: string }).server !== server.id) return { kind: 'merge', server: server.id }
      return { kind: 'gap', index: y < 0.5 ? index : index + 1 }
    }
    const ring = target?.kind === 'merge' && target.server === server.id
    return (
      <ServerMenu key={server.id} items={items} serverId={server.id} onChange={onChange}>
        <div
          className={`relative w-full ${dragged && 'server' in dragged && dragged.server === server.id ? 'opacity-40' : ''}`}
          data-testid="rail-server"
          data-server-id={server.id}
          {...dragProps({ server: server.id })}
          onDragOver={(e) => over(e, pick)}
          onDrop={drop}
        >
          {marker(isGap(index, inFolder?.folder))}
          <div className={ring ? 'rounded-[12px] ring-2 ring-success ring-offset-2 ring-offset-bg-rail mx-auto w-12' : 'contents'}>
            {renderServer(server)}
          </div>
        </div>
      </ServerMenu>
    )
  }

  function folderRow(folder: RailFolderItem, index: number) {
    const color = folderColor(folder)
    const members = folder.servers.map((id) => byId.get(id)).filter((s): s is Server => !!s)
    const label = folder.name ?? members.map((s) => s.name).join(', ')
    const isOpen = !!open[folder.folder]
    const unread = folder.servers.reduce((n, id) => n + unreadOf(id), 0)
    const holdsSelected = !!selectedServerId && folder.servers.includes(selectedServerId)
    const draggingServer = dragged !== null && 'server' in dragged
    const ring = target?.kind === 'into' && target.folder === folder.folder

    // The folder's own tile (closed) or header (open).
    const pickHead = (y: number): DropTarget | null => {
      if (y < 0.25 || (!draggingServer && y < 0.5)) return { kind: 'gap', index }
      if (!isOpen && y > 0.75) return { kind: 'gap', index: index + 1 }
      if (draggingServer) return { kind: 'into', folder: folder.folder }
      return { kind: 'gap', index: index + 1 }
    }

    const head = (
      <FolderMenu
        folder={folder}
        onRename={() => setRenaming(folder)}
        onColor={(c) => onChange(updateFolder(items, folder.folder, { color: c }))}
        onUngroup={() => onChange(ungroup(items, folder.folder))}
      >
        <div
          className="relative group flex w-full items-center justify-center"
          data-testid="rail-folder"
          data-folder-id={folder.folder}
          data-open={isOpen ? 'true' : 'false'}
          {...dragProps({ folder: folder.folder })}
          onDragOver={(e) => over(e, pickHead)}
          onDrop={drop}
        >
          {marker(isGap(index))}
          {/* The pill: the open server is inside (closed), or something unread. */}
          {!isOpen && (
            <span
              className={`absolute left-0 w-1 rounded-r bg-white transition-all duration-200 ${
                holdsSelected
                  ? 'h-10 opacity-100'
                  : unread > 0
                    ? 'h-2 opacity-100 group-hover:h-5'
                    : 'h-2 opacity-0 group-hover:h-5 group-hover:opacity-100'
              }`}
            />
          )}
          <button
            type="button"
            onClick={() => toggle(folder.folder)}
            title={label}
            aria-label={label}
            aria-expanded={isOpen}
            className={`relative flex h-12 w-12 cursor-pointer items-center justify-center rounded-[10px] transition-colors ${
              ring ? 'ring-2 ring-success ring-offset-2 ring-offset-bg-rail' : ''
            }`}
            style={isOpen ? undefined : { backgroundColor: `${color}40` }}
          >
            {isOpen ? (
              <FolderOpen size={22} style={{ color }} fill={color} fillOpacity={0.35} aria-hidden />
            ) : (
              <span className="grid grid-cols-2 gap-[3px] p-[7px]" data-testid="rail-folder-grid">
                {members.slice(0, 4).map((s) => (
                  <Avatar.Root key={s.id} className="flex h-[15px] w-[15px] items-center justify-center overflow-hidden rounded-[4px] bg-bg-surface">
                    <PersonImage src={s.iconUrl ?? undefined} alt="" className="h-full w-full object-cover" />
                    <Avatar.Fallback className="text-[6px] font-bold leading-none text-text-secondary">{initials(s.name)}</Avatar.Fallback>
                  </Avatar.Root>
                ))}
              </span>
            )}
            {!isOpen && unread > 0 && (
              <span
                data-testid="rail-folder-unread"
                className="absolute -bottom-1 -right-1 flex h-4 min-w-4 items-center justify-center rounded-[5px] border-2 border-bg-rail bg-danger px-[3px] pb-0.5 text-[9px] font-extrabold leading-none text-white tabular-nums shadow"
              >
                {unread > 99 ? '99+' : unread}
              </span>
            )}
          </button>
        </div>
      </FolderMenu>
    )

    if (!isOpen) return <div key={folder.folder} className="w-full">{head}</div>
    return (
      <div key={folder.folder} className="relative flex w-full flex-col items-center gap-2 pb-1">
        {/* The tinted band behind the open folder. */}
        <span className="pointer-events-none absolute inset-y-0 left-1/2 w-12 -translate-x-1/2 rounded-[12px]" style={{ backgroundColor: `${color}26` }} />
        {head}
        {members.map((s, j) => serverRow(s, j, folder))}
        {/* After the last server in the folder. */}
        <div
          className="relative h-1 w-full"
          onDragOver={(e) => over(e, () => (draggingServer ? { kind: 'gap', index: members.length, inFolder: folder.folder } : null))}
          onDrop={drop}
        >
          {marker(isGap(members.length, folder.folder))}
        </div>
      </div>
    )
  }

  return (
    <div className="flex w-full flex-col items-center gap-2" data-testid="rail-list">
      {items.map((item, index) => {
        if (isFolder(item)) return folderRow(item, index)
        const server = byId.get(item.server)
        return server ? serverRow(server, index) : null
      })}
      {/* After the last item. */}
      <div
        className="relative -mt-1 h-3 w-full"
        onDragOver={(e) => over(e, () => ({ kind: 'gap', index: items.length }))}
        onDrop={drop}
      >
        {marker(isGap(items.length))}
      </div>
      {renaming && (
        <RenameDialog
          folder={renaming}
          onClose={() => setRenaming(null)}
          onSave={(name) => {
            onChange(updateFolder(items, renaming.folder, { name }))
            setRenaming(null)
          }}
        />
      )}
      <span className="sr-only" aria-live="polite">
        {dragged ? t('rail.dragHint') : ''}
      </span>
    </div>
  )
}

function ServerMenu({ items, serverId, onChange, children }: { items: RailItem[]; serverId: string; onChange: (items: RailItem[]) => void; children: ReactNode }) {
  const { t } = useTranslation()
  return (
    <ContextMenu.Root modal={false}>
      <ContextMenu.Trigger asChild>{children}</ContextMenu.Trigger>
      <ContextMenu.Portal>
        <ContextMenu.Content className={CONTENT}>
          <ServerNotificationsItems serverId={serverId} />
          <ContextMenu.Separator className={SEPARATOR} />
          <ContextMenu.Item className={ITEM} disabled={!canStep(items, serverId, -1)} onSelect={() => onChange(step(items, serverId, -1))}>
            <ArrowUp size={15} className={ICON} aria-hidden />
            {t('rail.moveUp')}
          </ContextMenu.Item>
          <ContextMenu.Item className={ITEM} disabled={!canStep(items, serverId, 1)} onSelect={() => onChange(step(items, serverId, 1))}>
            <ArrowDown size={15} className={ICON} aria-hidden />
            {t('rail.moveDown')}
          </ContextMenu.Item>
        </ContextMenu.Content>
      </ContextMenu.Portal>
    </ContextMenu.Root>
  )
}

function FolderMenu({
  folder,
  onRename,
  onColor,
  onUngroup,
  children,
}: {
  folder: RailFolderItem
  onRename: () => void
  onColor: (color: number | null) => void
  onUngroup: () => void
  children: ReactNode
}) {
  const { t } = useTranslation()
  return (
    <ContextMenu.Root modal={false}>
      <ContextMenu.Trigger asChild>{children}</ContextMenu.Trigger>
      <ContextMenu.Portal>
        <ContextMenu.Content className={CONTENT}>
          <ContextMenu.Item className={ITEM} onSelect={onRename}>
            <Pencil size={15} className={ICON} aria-hidden />
            {t('rail.folderRename')}
          </ContextMenu.Item>
          <ContextMenu.Sub>
            <ContextMenu.SubTrigger className={`${ITEM} data-[state=open]:bg-bg-surface`}>
              <Palette size={15} className={ICON} aria-hidden />
              {t('rail.folderColor')}
            </ContextMenu.SubTrigger>
            <ContextMenu.Portal>
              <ContextMenu.SubContent className={`${CONTENT} min-w-0`} sideOffset={6} alignOffset={-6}>
                <div className="grid grid-cols-4 gap-1.5 p-1">
                  {FOLDER_COLORS.map((c, i) => {
                    const chosen = (folder.color ?? 0) === i
                    return (
                      <ContextMenu.Item
                        key={c}
                        onSelect={() => onColor(i === 0 ? null : i)}
                        aria-label={t('rail.folderColorN', { n: i + 1 })}
                        className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-full outline-none data-[highlighted]:ring-2 data-[highlighted]:ring-white/60"
                        style={{ backgroundColor: c }}
                      >
                        {chosen && <Check size={14} strokeWidth={3} className="text-white" aria-hidden />}
                      </ContextMenu.Item>
                    )
                  })}
                </div>
              </ContextMenu.SubContent>
            </ContextMenu.Portal>
          </ContextMenu.Sub>
          <ContextMenu.Separator className={SEPARATOR} />
          <ContextMenu.Item className={ITEM} onSelect={onUngroup}>
            <Ungroup size={15} className={ICON} aria-hidden />
            {t('rail.folderUngroup')}
          </ContextMenu.Item>
        </ContextMenu.Content>
      </ContextMenu.Portal>
    </ContextMenu.Root>
  )
}

function RenameDialog({ folder, onClose, onSave }: { folder: RailFolderItem; onClose: () => void; onSave: (name: string | null) => void }) {
  const { t } = useTranslation()
  const [name, setName] = useState(folder.name ?? '')
  return (
    <Dialog.Root open onOpenChange={(o) => !o && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[100] bg-black/60" />
        <Dialog.Content className="fixed left-1/2 top-1/2 z-[101] w-[min(92vw,380px)] -translate-x-1/2 -translate-y-1/2 rounded-2xl border border-bg-surface bg-bg-column p-5 shadow-2xl outline-none">
          <Dialog.Title className="mb-3 flex items-center gap-2 text-base font-bold text-text-primary">
            <Folder size={18} className="text-text-muted" aria-hidden />
            {t('rail.folderRename')}
          </Dialog.Title>
          <form
            onSubmit={(e) => {
              e.preventDefault()
              onSave(name.trim() ? name.trim() : null)
            }}
          >
            <label className="mb-1.5 block text-[11px] font-bold uppercase tracking-wide text-text-muted" htmlFor="rail-folder-name">
              {t('rail.folderName')}
            </label>
            <input
              id="rail-folder-name"
              autoFocus
              value={name}
              maxLength={FOLDER_NAME_MAX}
              onChange={(e) => setName(e.target.value)}
              className="h-10 w-full rounded-lg border border-bg-surface bg-bg-field px-3 text-sm text-text-primary outline-none focus:border-brand"
            />
            <div className="mt-4 flex justify-end gap-2">
              <button type="button" onClick={onClose} className="h-9 cursor-pointer rounded-lg px-4 text-sm font-semibold text-text-secondary hover:underline">
                {t('common.cancel')}
              </button>
              <button type="submit" className="h-9 cursor-pointer rounded-lg bg-brand px-4 text-sm font-semibold text-white hover:bg-brand-hover">
                {t('common.save')}
              </button>
            </div>
          </form>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
