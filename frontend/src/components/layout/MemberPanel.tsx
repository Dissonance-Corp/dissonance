/**
 * MemberPanel — right sidebar showing server members: who is in a voice room of this
 * server first ("Na call", with the room), then hoisted roles, online and offline.
 * Each group has a coloured LED and its count; avatars are square.
 */

import { useMemo, useState } from 'react'
import { useParams } from 'react-router-dom'
import { Crown, ChevronDown, ChevronRight, Clock, HeartHandshake } from 'lucide-react'
import { activeTimeout, timeoutEndLabel } from '@/lib/timeouts'
import i18n from '@/i18n'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import { useChannels, useServerDetail } from '@/hooks/useServers'
import { usePresence, getStatusColor } from '@/hooks/usePresence'
import { useProfileModalStore } from '@/stores/profileModalStore'
import { StatusBadge } from '@/components/ui/StatusBadge'
import { PersonContextMenu } from '@/components/people/PersonContextMenu'
import { useTranslation } from 'react-i18next'

interface Props {
  serverId?: string
}

export default function MemberPanel({ serverId: propServerId }: Props) {
  const { t } = useTranslation()
  const { serverId: routeServerId } = useParams<{ serverId: string }>()
  const serverId = propServerId || routeServerId
  const { data: server, isLoading } = useServerDetail(serverId ?? null)
  const { isUserOnline, getUserStatus, onlineUsers } = usePresence()
  const { data: categories = [] } = useChannels(serverId ?? null)
  // This server's voice rooms, by lowercase id, to name the room someone is in.
  const voiceRooms = useMemo(() => {
    const map: Record<string, string> = {}
    categories.flatMap((c) => c.channels).forEach((ch) => {
      if (ch.type === 'voice') map[String(ch.id).toLowerCase()] = ch.name
    })
    return map
  }, [categories])

  // Track collapsed state for each section
  const [collapsed, setCollapsed] = useState<Record<string, boolean>>({})

  const toggleSection = (section: string) => {
    setCollapsed((prev) => ({ ...prev, [section]: !prev[section] }))
  }

  if (!serverId || !server) {
    if (isLoading) {
      return (
        <div className="p-4 space-y-3">
          <div className="h-4 w-20 bg-bg-surface rounded animate-pulse" />
          <div className="h-8 w-full bg-bg-surface rounded animate-pulse" />
          <div className="h-8 w-full bg-bg-surface rounded animate-pulse" />
        </div>
      )
    }
    return null
  }

  const members = server.members || []
  const ownerId = server.ownerId?.toLowerCase()

  /** What someone is doing in voice here: "Ao vivo em hh", "Em hh", or nothing. */
  function voiceActivity(userId: string) {
    const presence = onlineUsers[userId.toLowerCase()] ?? onlineUsers[userId]
    const room = presence?.voiceChannelId ? voiceRooms[String(presence.voiceChannelId).toLowerCase()] : undefined
    if (!room) return null
    return t(presence?.isSharing ? 'members.liveIn' : 'members.inRoom', { room })
  }

  // Who is in a call here comes first; then, like Discord, online members under their
  // highest role marked "exibir separado" (hoist), everyone else online, and offline.
  const hoisted = (server.roles ?? []).filter((r) => r.hoist && !r.isDefault).sort((a, b) => a.position - b.position)
  const groups = hoisted.map((role) => ({ key: role.id, title: role.name, color: role.color, led: role.color ?? '#7667F5', members: [] as typeof members }))
  const inCall: typeof members = []
  const available: typeof members = []
  const offline: typeof members = []

  members.forEach((m) => {
    if (!isUserOnline(m.userId)) {
      offline.push(m)
      return
    }
    if (voiceActivity(m.userId)) {
      inCall.push(m)
      return
    }
    const held = m.roleIds ?? (m.role ? [m.role.id] : [])
    const group = groups.find((g) => held.includes(g.key))
    if (group) group.members.push(m)
    else available.push(m)
  })

  const sections = [
    { key: 'call', title: t('members.inCall'), color: null, led: '#35C98A', members: inCall },
    ...groups.filter((g) => g.members.length > 0),
    { key: 'online', title: t('status.online'), color: null, led: '#7667F5', members: available },
    { key: 'offline', title: t('status.offline'), color: null, led: '#4E5058', members: offline },
  ].filter((s) => s.members.length > 0)

  return (
    <div className="flex flex-col h-full py-3 px-2 space-y-3 select-none overflow-y-auto">
      {sections.map((section) => (
        <div key={section.key}>
          <button
            type="button"
            onClick={() => toggleSection(section.key)}
            className="flex items-center gap-1.5 w-full px-2 mb-1 h-6 text-[11px] font-bold text-text-muted hover:text-text-primary transition-colors cursor-pointer group"
          >
            <span
              aria-hidden
              className="size-1.5 shrink-0 rounded-full"
              style={{ background: section.led, boxShadow: section.key === 'call' ? `0 0 6px ${section.led}` : undefined }}
            />
            <span className="truncate" style={section.color ? { color: section.color } : undefined}>
              {section.title}
            </span>
            <span className="ml-auto tabular-nums">{section.members.length}</span>
            {collapsed[section.key] ? <ChevronRight size={13} /> : <ChevronDown size={13} />}
          </button>
          {!collapsed[section.key] && (
            <div
              className={`space-y-0.5 ${
                section.key === 'offline' ? 'opacity-60 hover:opacity-100 transition-opacity' : 'transition-all'
              }`}
            >
              {section.members.map((m) => (
                <PersonContextMenu key={m.userId} userId={m.userId} displayName={m.displayName} serverId={serverId}>
                  <div>
                    <MemberItem
                      member={m}
                      isOwner={m.userId.toLowerCase() === ownerId}
                      status={section.key === 'offline' ? 'offline' : getUserStatus(m.userId)}
                      // A guest of another instance (`name@domain`): where they come from, as the native app shows it.
                      activity={(section.key === 'offline' ? null : voiceActivity(m.userId)) ?? homeOf(m.username)}
                    />
                  </div>
                </PersonContextMenu>
              ))}
            </div>
          )}
        </div>
      ))}
    </div>
  )
}

/** `@domain` of a guest's username (`name@domain`), else null. */
function homeOf(username: string | null | undefined): string | null {
  const at = username?.lastIndexOf('@') ?? -1
  return username && at > 0 ? username.slice(at) : null
}

function MemberItem({
  member,
  isOwner,
  status,
  activity,
}: {
  member: {
    userId: string
    displayName: string
    avatarUrl: string | null
    role: { id: string; name: string } | null
    color?: string | null
    timedOutUntil?: string | null
    supporter?: boolean
  }
  isOwner: boolean
  status: string
  /** Second line under the name, e.g. "Em hh". */
  activity: string | null
}) {
  const openProfile = useProfileModalStore((s) => s.openProfile)
  const statusColor = getStatusColor(status)
  const timedOut = activeTimeout(member.timedOutUntil)

  return (
    <button
      onClick={() => openProfile(member.userId)}
      className="group flex items-center gap-2.5 w-full px-2 py-1.5 rounded-md hover:bg-bg-hover/50 transition-colors cursor-pointer text-left"
    >
      {/* Avatar with Status Dot */}
      <div className="relative shrink-0">
        <Avatar.Root className="theme-avatar w-8 h-8 rounded-lg overflow-hidden block bg-bg-surface">
          <PersonImage
            src={member.avatarUrl ?? undefined}
            alt={member.displayName}
            className="w-full h-full object-cover"
          />
          <Avatar.Fallback className="w-full h-full flex items-center justify-center text-xs font-semibold text-white bg-brand">
            {member.displayName[0]?.toUpperCase() ?? '?'}
          </Avatar.Fallback>
        </Avatar.Root>
        <StatusBadge color={statusColor} surface="var(--color-bg-column)" size="sm" userId={member.userId} />
      </div>

      {/* Name & Owner Crown, and what they are doing in voice */}
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-1.5 min-w-0">
          <span
            className={`text-[13px] font-bold truncate ${
              isOwner ? 'text-text-warning' : 'text-text-primary'
            }`}
            style={member.color ? { color: member.color } : undefined}
          >
            {member.displayName}
          </span>
          {isOwner && (
            <span title="Dono do servidor" className="flex items-center">
              <Crown
                size={13}
                className="text-text-warning shrink-0 fill-text-warning"
              />
            </span>
          )}
          {/* Helps pay for the server (docs/hosting-plans.md): shown to everyone in it. */}
          {member.supporter && (
            <span title={i18n.t('billing.supporterTip')} className="flex items-center text-text-brand" data-testid="member-supporter">
              <HeartHandshake size={13} className="shrink-0" aria-hidden />
            </span>
          )}
          {timedOut && (
            <span
              title={i18n.t('moderation.timeout.until', { time: timeoutEndLabel(timedOut) })}
              className="flex items-center text-moderation"
              data-testid="member-timed-out"
            >
              <Clock size={12} className="shrink-0" aria-hidden />
            </span>
          )}
        </div>
        {activity && <p className="mt-px truncate text-[11px] text-text-muted">{activity}</p>}
      </div>
    </button>
  )
}
