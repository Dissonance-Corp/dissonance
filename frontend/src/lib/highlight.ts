/**
 * Code block highlighting: keywords, strings, comments and numbers for the
 * common languages. A small tokenizer instead of a library, so the native client can do
 * exactly the same: `design/markdown/highlight.json` holds the cases both must pass
 * (native: desktop-native/crates/dissonance/src/views/highlight.rs).
 */

/** k keyword, s string, c comment, n number, t text. */
export type TokenKind = 'k' | 's' | 'c' | 'n' | 't'
export type Token = [TokenKind, string]

interface Lang {
  keywords: Set<string>
  /** Keywords match in any case (SQL). */
  anyCase?: boolean
  line?: string[]
  block?: [string, string]
  /** Quote characters that open a string; a backtick string may span lines. */
  quotes: string[]
  /** Python's """ and ''' strings. */
  triple?: boolean
}

const words = (s: string) => new Set(s.split(/\s+/).filter(Boolean))

const C_LIKE = words(`auto break case catch char class const continue default do double else enum extern false
  float for goto if int long namespace new null nullptr private protected public return short signed sizeof
  static struct switch template this throw true try typedef union unsigned using virtual void volatile while
  bool string var final abstract boolean extends implements import package interface super instanceof`)

const LANGS: Record<string, Lang> = {
  rust: {
    keywords: words(`as async await break const continue crate dyn else enum extern false fn for if impl in let
      loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while`),
    line: ['//'],
    block: ['/*', '*/'],
    quotes: ['"'],
  },
  javascript: {
    keywords: words(`async await break case catch class const continue debugger default delete do else export
      extends false finally for from function if import in instanceof let new null of return static super switch
      this throw true try typeof undefined var void while yield interface type enum implements private public
      protected readonly as keyof`),
    line: ['//'],
    block: ['/*', '*/'],
    quotes: ['"', "'", '`'],
  },
  python: {
    keywords: words(`and as assert async await break class continue def del elif else except False finally for
      from global if import in is lambda None nonlocal not or pass raise return True try while with yield`),
    line: ['#'],
    quotes: ['"', "'"],
    triple: true,
  },
  elixir: {
    keywords: words(`def defp defmodule defstruct defimpl defprotocol defmacro do end fn case cond with if else
      unless when and or not in true false nil alias import require use quote unquote receive after rescue catch raise`),
    line: ['#'],
    quotes: ['"', "'"],
  },
  go: {
    keywords: words(`break case chan const continue default defer else fallthrough for func go goto if import
      interface map package range return select struct switch type var true false nil`),
    line: ['//'],
    block: ['/*', '*/'],
    quotes: ['"', "'", '`'],
  },
  c: { keywords: C_LIKE, line: ['//'], block: ['/*', '*/'], quotes: ['"', "'"] },
  json: { keywords: words('true false null'), quotes: ['"'] },
  bash: {
    keywords: words('if then else elif fi for while do done case esac function in return local export echo'),
    line: ['#'],
    quotes: ['"', "'"],
  },
  sql: {
    keywords: words(`select from where insert into update delete set values create table alter drop join left right
      inner outer on and or not null as order by group having limit distinct primary key references index`),
    anyCase: true,
    line: ['--'],
    block: ['/*', '*/'],
    quotes: ['"', "'"],
  },
  lua: {
    keywords: words('and break do else elseif end false for function if in local nil not or repeat return then true until while'),
    line: ['--'],
    quotes: ['"', "'"],
  },
  css: { keywords: new Set(), block: ['/*', '*/'], quotes: ['"', "'"] },
}

const ALIASES: Record<string, string> = {
  rs: 'rust',
  js: 'javascript',
  jsx: 'javascript',
  ts: 'javascript',
  tsx: 'javascript',
  typescript: 'javascript',
  py: 'python',
  ex: 'elixir',
  exs: 'elixir',
  golang: 'go',
  cpp: 'c',
  cc: 'c',
  h: 'c',
  hpp: 'c',
  cs: 'c',
  csharp: 'c',
  java: 'c',
  kotlin: 'c',
  kt: 'c',
  sh: 'bash',
  shell: 'bash',
  zsh: 'bash',
  scss: 'css',
}

function langOf(name: string): Lang | null {
  const key = name.toLowerCase()
  return LANGS[ALIASES[key] ?? key] ?? null
}

const isIdentStart = (c: string) => /[A-Za-z_]/.test(c)
const isIdent = (c: string) => /[A-Za-z0-9_]/.test(c)

export function highlight(code: string, language: string): Token[] {
  const lang = langOf(language)
  if (!lang) return code ? [['t', code]] : []
  const out: Token[] = []
  const emit = (kind: TokenKind, text: string) => {
    if (!text) return
    const last = out[out.length - 1]
    if (last && last[0] === kind) last[1] += text
    else out.push([kind, text])
  }

  let i = 0
  while (i < code.length) {
    const rest = code.slice(i)
    if (lang.block && rest.startsWith(lang.block[0])) {
      const end = code.indexOf(lang.block[1], i + lang.block[0].length)
      const stop = end === -1 ? code.length : end + lang.block[1].length
      emit('c', code.slice(i, stop))
      i = stop
      continue
    }
    const line = lang.line?.find((m) => rest.startsWith(m))
    if (line) {
      const end = code.indexOf('\n', i)
      const stop = end === -1 ? code.length : end
      emit('c', code.slice(i, stop))
      i = stop
      continue
    }
    const c = code[i]
    if (lang.triple && (rest.startsWith('"""') || rest.startsWith("'''"))) {
      const q = rest.slice(0, 3)
      const end = code.indexOf(q, i + 3)
      const stop = end === -1 ? code.length : end + 3
      emit('s', code.slice(i, stop))
      i = stop
      continue
    }
    if (lang.quotes.includes(c)) {
      // To the closing quote (escapes skipped); a normal quote stops at the line's end.
      let j = i + 1
      while (j < code.length && code[j] !== c && (c === '`' || code[j] !== '\n')) j += code[j] === '\\' ? 2 : 1
      const stop = j < code.length && code[j] === c ? j + 1 : Math.min(j, code.length)
      emit('s', code.slice(i, stop))
      i = stop
      continue
    }
    const prev = i > 0 ? code[i - 1] : ''
    if (/[0-9]/.test(c) && !isIdent(prev)) {
      let j = i + 1
      while (j < code.length && /[0-9A-Za-z_.]/.test(code[j])) j++
      emit('n', code.slice(i, j))
      i = j
      continue
    }
    if (isIdentStart(c) && !isIdent(prev)) {
      let j = i + 1
      while (j < code.length && isIdent(code[j])) j++
      const word = code.slice(i, j)
      const known = lang.keywords.has(word) || (lang.anyCase && lang.keywords.has(word.toLowerCase()))
      emit(known ? 'k' : 't', word)
      i = j
      continue
    }
    emit('t', c)
    i += 1
  }
  return out
}
