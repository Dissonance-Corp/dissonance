import { CapacitorCastSender, nativeCastPlugin } from './capacitorCastSender'
import { canTryWebSender, WebCastSender } from './webCastSender'
import type { CastAdapter } from './types'

export * from './types'
export { canTryWebSender } from './webCastSender'

type Win = Parameters<typeof canTryWebSender>[0] & Parameters<typeof nativeCastPlugin>[0]

/** Where casting is worth offering: the Android app with its `Cast` plugin, or a Chrome-like browser. */
export function canTryCast(win: Win = window, userAgent: string = navigator.userAgent): boolean {
  return nativeCastPlugin(win) !== null || canTryWebSender(win, userAgent)
}

let sender: CastAdapter | null = null

/** The one Cast sender of this page (each platform's SDK is a singleton too). */
export function castSender(): CastAdapter {
  if (!sender) {
    const plugin = nativeCastPlugin()
    sender = plugin ? new CapacitorCastSender(plugin) : new WebCastSender()
  }
  return sender
}

/** Tests put a fake in its place (and `null` takes it out). */
export function setCastSenderForTests(adapter: CastAdapter | null): void {
  sender = adapter
}
