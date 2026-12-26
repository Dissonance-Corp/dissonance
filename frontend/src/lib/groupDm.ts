/**
 * Group DMs: what a conversation is called, who may do what in a group, and
 * the lines a group gets about itself ("Ana added Bruno"). Pure, so it can be tested.
 */

/** The most people a group holds (backend `DirectMessaging.max_group_members/0`). */
export const GROUP_MAX = 10

export interface GroupPerson {
  id: string
  displayName: string
}

/** What these helpers read of a conversation (see `Conversation` in useConversations). */
export interface GroupShape {
  kind?: 'direct' | 'group'
  name?: string | null
  ownerId?: string | null
  members?: GroupPerson[]
  recipient?: GroupPerson | null
}

export function isGroup(c: GroupShape | null | undefined): boolean {
  return c?.kind === 'group'
}

/** The people of a conversation other than me. */
export function otherMembers<T extends GroupPerson>(members: T[] | undefined, myId: string | undefined): T[] {
  return (members ?? []).filter((m) => m.id !== myId)
}

/**
 * What a conversation is called: a group's name, or without one the other people's names;
 * a one-to-one conversation is called after the other person.
 */
export function conversationTitle(c: GroupShape | null | undefined, myId: string | undefined): string {
  if (!c) return ''
  if (!isGroup(c)) return c.recipient?.displayName ?? ''
  const name = c.name?.trim()
  if (name) return name
  return otherMembers(c.members, myId)
    .map((m) => m.displayName)
    .join(', ')
}

/** Only the owner removes someone else (leaving is always allowed, and is another action). */
export function canRemoveMember(c: GroupShape | null | undefined, myId: string | undefined, userId: string): boolean {
  return isGroup(c) && Boolean(myId) && c?.ownerId === myId && userId !== myId
}

/** How many more people fit. */
export function roomLeft(c: GroupShape | null | undefined): number {
  return Math.max(0, GROUP_MAX - (c?.members?.length ?? 0))
}

export type GroupLineKind = 'member_added' | 'member_removed' | 'member_left' | 'renamed'

/** What a line carries: who it is about (with the name they had then), or the new name. */
export interface GroupLineMeta {
  users?: { id: string; name: string | null }[]
  name?: string | null
}

const LINE_KINDS: readonly string[] = ['member_added', 'member_removed', 'member_left', 'renamed']

/** Whether a message is a line about the group instead of something someone wrote. */
export function isGroupLine(kind: string | undefined | null): kind is GroupLineKind {
  return typeof kind === 'string' && LINE_KINDS.includes(kind)
}

type Translate = (key: string, options?: Record<string, unknown>) => string

/** The text of a line about the group, e.g. "Ana added Bruno and Carla". */
export function groupLineText(t: Translate, kind: GroupLineKind, actor: string, meta: GroupLineMeta | undefined): string {
  const names = (meta?.users ?? []).map((u) => u.name ?? t('chat.unknownUser')).join(', ')
  switch (kind) {
    case 'member_added':
      return t('dm.line.added', { actor, names })
    case 'member_removed':
      return t('dm.line.removed', { actor, names })
    case 'member_left':
      return t('dm.line.left', { actor })
    case 'renamed':
      return meta?.name ? t('dm.line.renamed', { actor, name: meta.name }) : t('dm.line.unnamed', { actor })
  }
}
