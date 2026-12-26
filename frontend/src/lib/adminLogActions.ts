/**
 * How the admin "Registro" tab names each entry. The native app has the same table in
 * `views/admin.rs` (`action_label`, `log_subject`).
 */

// Actions with their own label.
const ACTION_KEYS: Record<string, string> = {
  'server.enter_hidden': 'admin.logs.action.enterHidden',
  'server.leave_hidden': 'admin.logs.action.leaveHidden',
  'server.delete': 'admin.logs.action.deleteServer',
  'server.transfer': 'admin.logs.action.transferServer',
  'user.promote': 'admin.logs.action.promote',
  'user.role': 'admin.logs.action.role',
  'user.suspend': 'admin.logs.action.suspend',
  'user.unsuspend': 'admin.logs.action.unsuspend',
  'user.revoke_access': 'admin.logs.action.revoke',
  'user.2fa_reset': 'admin.logs.action.twoFactorReset',
  'account_invite.create': 'admin.logs.action.inviteCreate',
  'account_invite.delete': 'admin.logs.action.inviteDelete',
  'allowlist.add': 'admin.logs.action.allowlistAdd',
  'allowlist.remove': 'admin.logs.action.allowlistRemove',
  'report.view': 'admin.logs.action.reportView',
  'report.resolve': 'admin.logs.action.reportResolve',
  'report.pass_on': 'admin.logs.action.reportPassOn',
  // Federation (docs/federation.md): the instances this one talks to, and its key.
  'federation.peer_add': 'admin.logs.action.federationAdd',
  'federation.peer_allowed': 'admin.logs.action.federationAllow',
  'federation.peer_blocked': 'admin.logs.action.federationBlock',
  'federation.peer_paused': 'admin.logs.action.federationPause',
  'federation.peer_remove': 'admin.logs.action.federationRemove',
  'federation.peer_trust_key': 'admin.logs.action.federationTrustKey',
  'federation.key_rotate': 'admin.logs.action.federationKeyRotate',
  // Possible attacks: an address blocked or unblocked (Dissonance.Security).
  'security.block': 'admin.logs.action.securityBlock',
  'security.unblock': 'admin.logs.action.securityUnblock',
  // What the team did inside a server ("team.<area>.<action>", backend TeamLog).
  'team.member.kick': 'admin.logs.action.team.kick',
  'team.member.ban': 'admin.logs.action.team.ban',
  'team.member.voice_mute': 'admin.logs.action.team.voiceMute',
  'team.member.voice_disconnect': 'admin.logs.action.team.voiceDisconnect',
  'team.member.voice_move': 'admin.logs.action.team.voiceMove',
  'team.message.delete': 'admin.logs.action.team.deleteMessage',
  'team.message.pin': 'admin.logs.action.team.pin',
  'team.message.unpin': 'admin.logs.action.team.pin',
  'team.server.update': 'admin.logs.action.team.serverSettings',
  'team.server.create_invite': 'admin.logs.action.team.invites',
  'team.server.delete_invite': 'admin.logs.action.team.invites',
}

// The rest of the team's actions, by area.
const TEAM_AREAS: Record<string, string> = {
  role: 'admin.logs.action.team.roles',
  channel: 'admin.logs.action.team.channels',
  emoji: 'admin.logs.action.team.media',
  sticker: 'admin.logs.action.team.media',
  sound: 'admin.logs.action.team.media',
  gif: 'admin.logs.action.team.media',
}

/** The catalog key that names `action`, or null to show the raw name. */
export function logActionKey(action: string): string | null {
  if (ACTION_KEYS[action]) return ACTION_KEYS[action]
  const [scope, area] = action.split('.')
  if (scope !== 'team') return null
  return TEAM_AREAS[area] ?? 'admin.logs.action.team.other'
}

/**
 * What the action was about: a server's name (with the channel and the person, for what the
 * team did inside), a username, an e-mail, an invite code or another instance's domain.
 */
export function logSubject(metadata: Record<string, unknown> | null | undefined): string {
  const m = metadata ?? {}
  const text = (v: unknown) => (typeof v === 'string' && v ? v : null)
  const main = text(m.name) ?? text(m.username) ?? text(m.email) ?? text(m.code) ?? text(m.note) ?? text(m.domain) ?? text(m.address) ?? ''
  const channel = text(m.channel)
  const target = text(m.target)
  return [channel ? `${main} #${channel}` : main, target].filter(Boolean).join(' · ')
}

/** For "user.role": the roles before and after (`admin.role.<role>` keys), or null. */
export function logRoleChange(metadata: Record<string, unknown> | null | undefined): { from: string; to: string } | null {
  const m = metadata ?? {}
  return typeof m.from === 'string' && typeof m.to === 'string' ? { from: m.from, to: m.to } : null
}
