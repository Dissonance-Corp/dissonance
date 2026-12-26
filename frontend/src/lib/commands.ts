/**
 * Slash commands: built in, run by the client before anything is sent. The
 * rules are shared with the native client through design/commands/cases.json.
 */

export type CommandName = 'shrug' | 'tableflip' | 'unflip' | 'spoiler' | 'me' | 'giphy' | 'poll'

export interface SlashCommand {
  name: CommandName
  /** What the argument is (its label key in `chat.cmd.arg.*`). */
  arg: 'text' | 'search' | 'question'
  /** Without its text the command does nothing. */
  required: boolean
}

/** In the order the list shows them. */
export const COMMANDS: SlashCommand[] = [
  { name: 'giphy', arg: 'search', required: false },
  { name: 'poll', arg: 'question', required: false },
  { name: 'spoiler', arg: 'text', required: true },
  { name: 'me', arg: 'text', required: true },
  { name: 'shrug', arg: 'text', required: false },
  { name: 'tableflip', arg: 'text', required: false },
  { name: 'unflip', arg: 'text', required: false },
]

const FACES: Partial<Record<CommandName, string>> = {
  shrug: '¯\\_(ツ)_/¯',
  tableflip: '(╯°□°)╯︵ ┻━┻',
  unflip: '┬─┬ノ( º _ ºノ)',
}

export type CommandResult =
  | { kind: 'send'; content: string }
  | { kind: 'gif'; search: string }
  | { kind: 'poll'; question: string }
  | { kind: 'incomplete' }

/** What the composer's text does when sent: null when it isn't a command (send it as typed). */
export function runCommand(text: string): CommandResult | null {
  const m = text.trim().match(/^\/([a-zA-Z]+)(?:\s+([\s\S]*))?$/)
  if (!m) return null
  const cmd = COMMANDS.find((c) => c.name === m[1].toLowerCase())
  if (!cmd) return null
  const arg = (m[2] ?? '').trim()
  if (cmd.required && !arg) return { kind: 'incomplete' }
  switch (cmd.name) {
    case 'giphy':
      return { kind: 'gif', search: arg }
    case 'poll':
      return { kind: 'poll', question: arg }
    case 'spoiler':
      return { kind: 'send', content: `||${arg}||` }
    case 'me':
      return { kind: 'send', content: `_${arg}_` }
    default: {
      const face = FACES[cmd.name] ?? ''
      return { kind: 'send', content: arg ? `${arg} ${face}` : face }
    }
  }
}

/** The commands the list offers while the box holds only `/` and part of a name (else null). */
export function commandSuggestions(textBeforeCursor: string): SlashCommand[] | null {
  const m = textBeforeCursor.match(/^\/([a-zA-Z]*)$/)
  if (!m) return null
  const q = m[1].toLowerCase()
  return COMMANDS.filter((c) => c.name.startsWith(q))
}
