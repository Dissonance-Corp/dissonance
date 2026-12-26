/**
 * Every moment the app plays a sound, in the groups Settings › Sounds shows. The keys are
 * the same in the desktop app and in what the server keeps (`Dissonance.AppSounds`); names
 * are `settings.sounds.events.<key>` in the catalog.
 */

export const SOUND_GROUPS = [
  {
    id: 'voice',
    events: ['voiceJoin', 'voiceLeave', 'personJoin', 'personLeave', 'moved', 'disconnected', 'reconnected', 'callEnded'],
  },
  { id: 'live', events: ['liveStart', 'liveStop', 'watchStart', 'watchStop', 'cameraOn', 'cameraOff'] },
  { id: 'controls', events: ['mute', 'unmute', 'deafen', 'undeafen', 'pttOn', 'pttOff'] },
  { id: 'messages', events: ['message', 'dm', 'mention', 'reply', 'sent', 'friendOnline', 'nudge'] },
  { id: 'calls', events: ['ring', 'calling'] },
] as const

export type SoundGroup = (typeof SOUND_GROUPS)[number]['id']
export type SoundEvent = (typeof SOUND_GROUPS)[number]['events'][number]

export const SOUND_EVENTS: SoundEvent[] = SOUND_GROUPS.flatMap((g) => [...g.events])

/** Events that stay quiet until turned on: a sound for every message sent gets old fast. */
export const OFF_BY_DEFAULT: ReadonlySet<SoundEvent> = new Set<SoundEvent>(['sent'])

export function isSoundEvent(key: string): key is SoundEvent {
  return (SOUND_EVENTS as string[]).includes(key)
}
