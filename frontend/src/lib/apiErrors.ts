import i18n from '@/i18n'
import { parsePlanLimit, planLimitMessage } from '@/lib/plans'

/**
 * Translates the backend's error strings (English, also read by the native client
 * and by code such as `err.message === 'nudges_disabled'`) into the UI's language
 * for display only. Unknown messages are shown as they are.
 */

/** Server message (lowercase) -> catalog key (`catalog/errors.json`). */
const MESSAGES: Record<string, string> = {
  'insufficient permissions': 'apiError.noPermission',
  'not allowed': 'apiError.notAllowed',
  'not found': 'apiError.notFound',
  'not a member': 'apiError.notMember',
  'you are not a member of this server': 'apiError.notMember',
  'not a member of this conversation': 'apiError.notInConversation',
  'user not found': 'apiError.userNotFound',
  'server not found': 'apiError.serverNotFound',
  'channel not found': 'apiError.channelNotFound',
  default_channel: 'apiError.defaultChannel',
  role_hierarchy: 'apiError.roleHierarchy',
  default_role: 'apiError.defaultRole',
  everyone_moderation: 'apiError.everyoneModeration',
  'role not found': 'apiError.roleNotFound',
  invalid_order: 'apiError.invalidOrder',
  invalid_welcome_channel: 'apiError.invalidWelcomeChannel',
  'conversation not found': 'apiError.conversationNotFound',
  'channel is not a voice channel': 'apiError.notVoiceChannel',
  'channel does not accept messages': 'apiError.noMessages',
  'you do not have permission to join voice in this channel': 'apiError.noVoicePermission',
  'invite not found': 'apiError.inviteNotFound',
  'invite expired or exhausted': 'apiError.inviteExpired',
  'code is required': 'apiError.inviteCodeRequired',
  'already a member': 'apiError.alreadyMember',
  banned: 'apiError.banned',
  // Per-user limits and slow mode (429). The socket replies carry the wait: lib/sendLimits.ts.
  rate_limited: 'apiError.rateLimited',
  slowmode: 'apiError.slowmode',
  // A moderator timed me out in that server (messages, polls, voice).
  timed_out: 'apiError.timedOut',
  invalid_duration: 'apiError.invalidDuration',
  'ban not found': 'apiError.banNotFound',
  sound_limit: 'apiError.soundLimit',
  // Buying seats (docs/hosting-plans.md).
  payment_provider_unavailable: 'apiError.paymentProviderUnavailable',
  invalid_seats: 'apiError.invalidSeats',
  billing_unavailable: 'apiError.billingUnavailable',
  legacy_server: 'apiError.legacyServer',
  owner_starts: 'apiError.ownerStarts',
  subscription_not_active: 'apiError.subscriptionNotActive',
  invalid_sound: 'apiError.invalidSound',
  'sound not found': 'apiError.soundNotFound',
  member_hierarchy: 'apiError.memberHierarchy',
  cannot_moderate_self: 'apiError.cannotModerateSelf',
  'member not found': 'apiError.memberNotFound',
  member_not_in_voice: 'apiError.memberNotInVoice',
  member_cannot_connect: 'apiError.memberCannotConnect',
  voice_unavailable: 'apiError.voiceUnavailable',
  // A conversation or a call with someone who isn't a friend (any more).
  not_friends: 'apiError.notFriends',
  // Calls between two friends (Dissonance.DmCalls).
  no_call: 'dmCall.error.noCall',
  not_direct: 'dmCall.error.notDirect',
  'could not remove member': 'apiError.removeMemberFailed',
  'could not join server': 'apiError.joinServerFailed',
  'could not delete server': 'apiError.deleteServerFailed',
  'only the owner can delete the server': 'apiError.ownerOnlyDelete',
  'owner cannot leave; transfer ownership first': 'apiError.ownerCannotLeave',
  'only the owner can transfer the server': 'apiError.ownerOnlyTransfer',
  'new owner is not a member': 'apiError.newOwnerNotMember',
  'new owner is suspended': 'apiError.newOwnerSuspended',
  'new owner is a guest': 'apiError.newOwnerGuest',
  // Guests from other instances (docs/federation.md section 7).
  guests_not_allowed: 'apiError.guestsNotAllowed',
  guest: 'apiError.guestHere',
  // Conversations across instances (docs/federation.md section 9).
  remote: 'apiError.federationRemote',
  unreachable: 'apiError.federationUnreachable',
  dm_conflict: 'apiError.dmConflict',
  group_not_encrypted: 'apiError.groupNotEncrypted',
  'already the owner': 'apiError.alreadyOwner',
  'could not transfer the server': 'apiError.transferFailed',
  'validation failed': 'apiError.validationFailed',
  'target user or email is required': 'apiError.targetRequired',
  'you cannot friend yourself': 'apiError.friendSelf',
  'you are already friends with this user': 'apiError.alreadyFriends',
  'already friends': 'apiError.alreadyFriends',
  'friend request already sent': 'apiError.requestAlreadySent',
  'unable to send friend request': 'apiError.requestFailed',
  'friend request not found': 'apiError.friendRequestNotFound',
  'request not found': 'apiError.requestNotFound',
  'friendship not found': 'apiError.friendshipNotFound',
  'cannot accept this request': 'apiError.cannotAccept',
  'cannot decline this request': 'apiError.cannotDecline',
  'cannot create conversation with yourself': 'apiError.dmSelf',
  'only friends can be nudged': 'apiError.nudgeFriendsOnly',
  'unsupported file type': 'apiError.unsupportedFile',
  'missing file parameter': 'apiError.noFile',
  'file exceeds maximum upload size': 'apiError.fileTooBig',
  'failed to upload file': 'apiError.uploadFailed',
  'upload failed': 'apiError.uploadFailed',
  'email is required': 'apiError.emailRequired',
  'invalid email address': 'apiError.invalidEmail',
  'failed to promote user': 'apiError.promoteFailed',
  platform_hierarchy: 'apiError.platformHierarchy',
  platform_self: 'apiError.platformSelf',
  platform_two_factor: 'apiError.platformTwoFactor',
  'invalid role': 'apiError.invalidRole',
  'account suspended': 'apiError.accountSuspended',
  'could not suspend the account': 'apiError.suspendFailed',
  'oauth provider not configured': 'apiError.oauthNotConfigured',
  'invalid activity': 'apiError.invalidActivity',
  'network error': 'apiError.network',
  'too many attempts for this account — try again in a few minutes': 'apiError.tooManyAttempts',
  'too many attempts — wait a minute and try again': 'apiError.tooManyAttempts',
  'wrong username or password': 'apiError.wrongCredentials',
  'username and password are required': 'apiError.credentialsRequired',
  "this server isn't accepting new accounts": 'apiError.registrationClosed',
  'an invite code is required to join this server': 'apiError.inviteRequired',
  "that invite code doesn't exist": 'apiError.accountInviteInvalid',
  'that invite code has expired or was already used': 'apiError.accountInviteUsed',
  'the first account needs the setup code from the server log': 'apiError.setupCodeRequired',
  "that setup code isn't right": 'apiError.setupCodeInvalid',
  'check the highlighted fields': 'apiError.checkFields',
  'has already been taken': 'apiError.fieldTaken',
  'this link is invalid or has expired': 'apiError.linkInvalid',
  'that code is not right': 'apiError.codeInvalid',
  'wrong password': 'apiError.wrongPassword',
  'use log out for this device': 'apiError.sessionIsCurrent',
  'start the setup again': 'apiError.twoFactorRestart',
  'two-factor is already on': 'apiError.twoFactorOn',
  'two-factor is off': 'apiError.twoFactorOff',
  'that code has expired — sign in again to get a new one': 'apiError.codeExpired',
  'could not send the sign-in code — try again in a moment': 'apiError.codeMailFailed',
  'has invalid format': 'apiError.invalidEmail',
  'does not match confirmation': 'landing.form.passwordMismatch',
  'use 3–32 letters, digits, _ or .': 'start.usernameRule',
  'should be at least 10 character(s)': 'start.passwordRule',
}

export function translateApiError(message: string | null | undefined, fallback: string): string {
  if (!message) return fallback
  // The server's hosting plan refused it: which limit, and how many it allows.
  const refusal = parsePlanLimit(message)
  if (refusal) return planLimitMessage(refusal)
  const known = MESSAGES[message.trim().toLowerCase()]
  if (known) return i18n.t(known)
  const http = /^HTTP (\d{3})$/.exec(message)
  if (http) return i18n.t('apiError.withCode', { message: fallback, code: http[1] })
  return message
}

/** What `apiFetch` throws: the server's message plus the HTTP status. */
export interface ApiFailure extends Error {
  status?: number
  /** Seconds to wait (rate-limited endpoints such as nudges). */
  retryAfter?: number
}

/** The message of anything thrown, or `null` when it carries none. */
export function errorMessage(err: unknown): string | null {
  return err instanceof Error ? err.message : null
}
