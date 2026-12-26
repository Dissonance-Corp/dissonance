// Enter with nothing else taking the keyboard puts the cursor in the chat's message
// box (the native app does the same). "Nothing else": no field or control has the
// focus, and no dialog, menu or list is open over the chat.

const TAKES_KEYS =
  'input, textarea, select, button, a[href], [contenteditable=""], [contenteditable="true"], [role="button"], [role="menuitem"], [role="option"], [role="tab"], [tabindex]:not([tabindex="-1"])'

const OPEN_OVER = '[role="dialog"], [role="alertdialog"], [role="menu"], [role="listbox"]'

export function enterTakesComposer(e: KeyboardEvent, doc: Document = document): boolean {
  if (e.key !== 'Enter' || e.repeat || e.defaultPrevented || e.isComposing) return false
  if (e.shiftKey || e.ctrlKey || e.altKey || e.metaKey) return false
  const active = doc.activeElement
  if (active && active !== doc.body && active.matches(TAKES_KEYS)) return false
  return !doc.querySelector(OPEN_OVER)
}
