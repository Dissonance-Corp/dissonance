import { create } from 'zustand'

/**
 * The tour of the app's main parts (`components/tour/Tour`): a few steps on the home screen,
 * each lighting up the real part it's about (`data-tour="<target>"`). It opens by itself once
 * per account on each device (`maybeStartTour`), and again from the profile menu ("Fazer o
 * tour"). The desktop app has the same steps and words (`desktop-native/.../views/tour.rs`).
 */

/** What a step lights up: an element with `data-tour="<target>"`, or nothing (a card in the middle). */
export type TourTarget =
  | 'home'
  | 'add-friend'
  | 'search'
  | 'servers'
  | 'channels'
  | 'voice-channel'
  | 'invite'
  | 'members'
  | 'calendar'
  | 'voice'
  | 'settings'
  | 'me'

/** A feature shown on a card in the middle: `tour.feature.<id>.title` / `.body`. */
export type TourFeature =
  | 'screen'
  | 'draw'
  | 'camera'
  | 'soundboard'
  | 'callChat'
  | 'tv'
  | 'polls'
  | 'threads'
  | 'reminders'
  | 'messageSearch'
  | 'e2ee'
  | 'games'

export interface TourStep {
  /** `tour.<id>.title` / `tour.<id>.body`. */
  id: string
  target: TourTarget | null
  /** Where the step happens: the home screen, or inside a server (the first one in the rail). */
  place?: 'home' | 'server'
  /** A card in the middle with a grid of features. */
  features?: TourFeature[]
}

export const TOUR_STEPS: TourStep[] = [
  { id: 'welcome', target: null, place: 'home' },
  { id: 'home', target: 'home', place: 'home' },
  { id: 'addFriend', target: 'add-friend', place: 'home' },
  { id: 'search', target: 'search', place: 'home' },
  { id: 'servers', target: 'servers', place: 'home' },
  { id: 'channels', target: 'channels', place: 'server' },
  { id: 'voiceChannel', target: 'voice-channel', place: 'server' },
  { id: 'invite', target: 'invite', place: 'server' },
  { id: 'members', target: 'members', place: 'server' },
  { id: 'call', target: null, features: ['screen', 'draw', 'camera', 'soundboard', 'callChat', 'tv'] },
  { id: 'calendar', target: 'calendar' },
  { id: 'more', target: null, features: ['polls', 'threads', 'reminders', 'messageSearch', 'e2ee', 'games'] },
  { id: 'voice', target: 'voice' },
  { id: 'settings', target: 'settings' },
  { id: 'me', target: 'me' },
  { id: 'done', target: null, place: 'home' },
]

/**
 * The steps shown this time, decided as it opens on the home screen: the cards in the middle,
 * the home screen's parts that are on screen (a phone has no mute keys until a call, say), and
 * the server's steps when there is a server to show (`hasServer`). A server step whose part
 * doesn't show up there (no voice channel, a narrow screen without the members) is passed by
 * as it comes (`Tour`).
 */
export function stepsShown(onScreen: (target: TourTarget) => boolean, hasServer: boolean): TourStep[] {
  return TOUR_STEPS.filter((s) => {
    if (s.place === 'server') return hasServer
    // The rest is on the home screen too (the rail and the user bar are on every screen).
    return s.target === null || onScreen(s.target)
  })
}

/** How long a step waits for its part before it's passed by. */
export const TARGET_WAIT_MS = 1500

const SEEN_KEY = (userId: string) => `dissonance-tour-seen:${userId}`

export function tourSeen(userId: string): boolean {
  try {
    return localStorage.getItem(SEEN_KEY(userId)) === '1'
  } catch {
    // No storage (private mode): don't insist on every page load.
    return true
  }
}

function markSeen(userId: string | null) {
  if (!userId) return
  try {
    localStorage.setItem(SEEN_KEY(userId), '1')
  } catch {
    // No storage: it shows again next time, nothing worse.
  }
}

interface TourState {
  open: boolean
  /** Index in the steps shown this time (`stepsShown`). */
  step: number
  /** Whose tour it is (marked seen when it ends, however it ends). */
  userId: string | null
  /** The way it was going (1 forward, -1 back): a step without its part is passed that way. */
  dir: 1 | -1
  start: (userId: string | null) => void
  /** Moves on; past the last of `total` steps, it closes. */
  next: (total: number) => void
  back: () => void
  /** Closes it (skipped or finished): seen for this account on this device. */
  close: () => void
}

export const useTourStore = create<TourState>((set, get) => ({
  open: false,
  step: 0,
  userId: null,
  dir: 1,
  start: (userId) => set({ open: true, step: 0, userId, dir: 1 }),
  next: (total) => {
    const { step } = get()
    if (step >= total - 1) get().close()
    else set({ step: step + 1, dir: 1 })
  },
  back: () => set((s) => ({ step: Math.max(0, s.step - 1), dir: -1 })),
  close: () => {
    markSeen(get().userId)
    set({ open: false, step: 0 })
  },
}))

/** On the home screen after signing in: the first time on this device for this account, it opens. */
export function maybeStartTour(userId: string | undefined) {
  if (!userId || useTourStore.getState().open || tourSeen(userId)) return
  useTourStore.getState().start(userId)
}

/** Where the card goes, beside the lit part (`rect`), inside a `w`×`h` screen. */
export interface CardPlace {
  left: number
  top: number
  /** A bottom (or top) sheet on a narrow screen. */
  sheet: 'bottom' | 'top' | null
}

export const CARD_W = 340
const GAP = 16
const MARGIN = 12

export function placeCard(rect: { x: number; y: number; w: number; h: number } | null, w: number, h: number, cardH: number): CardPlace {
  // Narrow screens: a sheet at the bottom, or at the top when the part is low on the screen.
  if (w < 640) {
    const low = rect !== null && rect.y + rect.h / 2 > h * 0.55
    return { left: MARGIN, top: low ? MARGIN : h - cardH - MARGIN, sheet: low ? 'top' : 'bottom' }
  }
  const clampTop = (top: number) => Math.min(Math.max(top, MARGIN), h - cardH - MARGIN)
  const clampLeft = (left: number) => Math.min(Math.max(left, MARGIN), w - CARD_W - MARGIN)
  if (!rect) return { left: (w - CARD_W) / 2, top: (h - cardH) / 2, sheet: null }
  // Beside it on the right (the rail and the sidebar are on the left), else on the left…
  if (rect.x + rect.w + GAP + CARD_W + MARGIN <= w) {
    return { left: rect.x + rect.w + GAP, top: clampTop(rect.y + rect.h / 2 - cardH / 2), sheet: null }
  }
  if (rect.x - GAP - CARD_W >= MARGIN) {
    return { left: rect.x - GAP - CARD_W, top: clampTop(rect.y + rect.h / 2 - cardH / 2), sheet: null }
  }
  // …else above or below it.
  const below = rect.y + rect.h + GAP
  const top = below + cardH + MARGIN <= h ? below : rect.y - GAP - cardH
  return { left: clampLeft(rect.x + rect.w / 2 - CARD_W / 2), top: clampTop(top), sheet: null }
}
