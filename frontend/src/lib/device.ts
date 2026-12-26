/**
 * Whether this browser is a phone or tablet (a touch device), as opposed to a computer.
 * Used to tell the others "on mobile" (icon on the avatar) and to offer the front/back
 * camera switch. A narrow desktop window is not mobile, and neither is a touch laptop.
 */
export function isMobileDevice(nav: Pick<Navigator, 'userAgent' | 'maxTouchPoints'> = navigator): boolean {
  if (typeof nav === 'undefined') return false
  const ua = nav.userAgent || ''
  if (/Android|iPhone|iPad|iPod|Mobile|Windows Phone|Opera Mini/i.test(ua)) return true
  // iPadOS reports itself as a Mac: the touch screen is what gives it away.
  return /Macintosh/i.test(ua) && (nav.maxTouchPoints ?? 0) > 1
}
