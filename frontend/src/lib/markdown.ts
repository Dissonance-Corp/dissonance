/**
 * Message formatting at the block level, and spoilers. The rules are shared with
 * the native client: `design/markdown/cases.json` lists inputs and the structure both must
 * produce, and each client's tests run them.
 *
 * - ``` fences (with an optional language) are code, untouched inside.
 * - `# `, `## `, `### ` at the start of a line: a heading (the space is required, so
 *   `#canal` stays a channel mention).
 * - `> ` (or a lone `>`): a quote; consecutive lines form one.
 * - `- ` or `* `: a bullet list; `1. ` (any number): an ordered list from that number.
 * - Everything else is text, its lines kept. Blank lines next to a block are dropped.
 *
 * Bold, links, mentions and the rest stay inline (FormattedMessage).
 */

export type Block =
  | { kind: 'text'; text: string }
  | { kind: 'heading'; level: 1 | 2 | 3; text: string }
  | { kind: 'quote'; text: string }
  | { kind: 'list'; ordered: boolean; start: number; items: string[] }
  | { kind: 'code'; language: string; text: string }

const FENCE = /```(\w+)?\n?([\s\S]*?)```/g
const HEADING = /^(#{1,3}) (.+)$/
const QUOTE = /^>(?: (.*))?$/
const BULLET = /^[-*] (.+)$/
const ORDERED = /^(\d{1,9})\. (.+)$/

export function parseBlocks(content: string): Block[] {
  const blocks: Block[] = []
  let last = 0
  for (const m of content.matchAll(FENCE)) {
    blocks.push(...parseLines(content.slice(last, m.index)))
    blocks.push({ kind: 'code', language: m[1] ?? '', text: m[2] ?? '' })
    last = m.index + m[0].length
  }
  blocks.push(...parseLines(content.slice(last)))
  return blocks
}

function parseLines(segment: string): Block[] {
  const blocks: Block[] = []
  let text: string[] = []

  const flushText = () => {
    // Blank lines at the edges belong to no one; inside, they stay.
    while (text.length && !text[0].trim()) text.shift()
    while (text.length && !text[text.length - 1].trim()) text.pop()
    if (text.length) blocks.push({ kind: 'text', text: text.join('\n') })
    text = []
  }

  for (const line of segment.split('\n')) {
    const heading = HEADING.exec(line)
    const quote = QUOTE.exec(line)
    const bullet = BULLET.exec(line)
    const ordered = ORDERED.exec(line)
    const prev = blocks[blocks.length - 1]

    if (heading) {
      flushText()
      blocks.push({ kind: 'heading', level: heading[1].length as 1 | 2 | 3, text: heading[2] })
    } else if (quote) {
      flushText()
      const body = quote[1] ?? ''
      if (prev?.kind === 'quote' && !text.length) prev.text += `\n${body}`
      else blocks.push({ kind: 'quote', text: body })
    } else if (bullet || ordered) {
      flushText()
      const isOrdered = !!ordered
      const item = (ordered ? ordered[2] : bullet![1])
      if (prev?.kind === 'list' && prev.ordered === isOrdered) prev.items.push(item)
      else blocks.push({ kind: 'list', ordered: isOrdered, start: ordered ? Number(ordered[1]) : 1, items: [item] })
    } else {
      // A blank line right after a block isn't text of its own.
      if (!text.length && !line.trim() && blocks.length) continue
      text.push(line)
    }
  }
  flushText()
  return blocks
}

/** One line's text split into plain parts and `||spoilers||` (not inside `code`). */
export type SpoilerPart = string | { spoiler: string }

/** A message's text for a list preview (the DM list): each spoiler as one bullet per character. */
export function hideSpoilers(text: string): string {
  return spoilerParts(text)
    .map((p) => (typeof p === 'string' ? p : '•'.repeat([...p.spoiler].length)))
    .join('')
}

export function spoilerParts(text: string): SpoilerPart[] {
  const parts: SpoilerPart[] = []
  let plain = ''
  let i = 0
  while (i < text.length) {
    if (text[i] === '`') {
      // Inline code: copied as is, bars and all.
      const end = text.indexOf('`', i + 1)
      const stop = end === -1 ? text.length : end + 1
      plain += text.slice(i, stop)
      i = stop
    } else if (text.startsWith('||', i)) {
      const end = text.indexOf('||', i + 2)
      if (end > i + 2) {
        if (plain) parts.push(plain)
        plain = ''
        parts.push({ spoiler: text.slice(i + 2, end) })
        i = end + 2
      } else {
        plain += '||'
        i += 2
      }
    } else {
      plain += text[i]
      i += 1
    }
  }
  if (plain) parts.push(plain)
  return parts
}
