/** Who a mention is, among a server's members. */

interface MentionableMember {
  userId: string
  displayName?: string | null
  username?: string | null
}

/**
 * The member `name` (a mention without its `@`) is: whose display name it is, else whose
 * username, ignoring case. Null for `everyone`, `here` and a name nobody has.
 */
export function mentionedUserId(members: MentionableMember[], name: string): string | null {
  const n = name.trim().toLowerCase()
  if (!n || n === 'everyone' || n === 'here') return null
  const member =
    members.find((m) => m.displayName?.toLowerCase() === n) ?? members.find((m) => m.username?.toLowerCase() === n)
  return member?.userId ?? null
}
