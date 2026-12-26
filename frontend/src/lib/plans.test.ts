import { afterEach, describe, expect, it, vi } from 'vitest'
import i18n from '@/i18n'
import { apiFetch } from '@/hooks/useServers'
import { gifErrorMessage } from '@/hooks/useGifs'
import { translateApiError } from './apiErrors'
import {
  isFull,
  parsePlanLimit,
  planLimitCode,
  planLimitMessage,
  planNotes,
  usageFraction,
  usageRows,
  type ServerPlan,
} from './plans'

const free: ServerPlan = {
  plan: 'free',
  seats: 0,
  limits: {
    members: 20,
    textChannels: 3,
    voiceChannels: 3,
    messagesShown: 10000,
    emojis: 10,
    stickers: 10,
    sounds: 10,
    gifSearchesPerDay: 20,
    ownedServers: 3,
    customCover: false,
    clips: false,
  },
  usage: { members: 7, textChannels: 3, voiceChannels: 0, emojis: 12, stickers: 1, sounds: 0 },
}

const legacy: ServerPlan = {
  plan: 'legacy',
  seats: 0,
  limits: { emojis: 50, stickers: 30, sounds: 100 },
  usage: { members: 143, textChannels: 9, voiceChannels: 4, emojis: 20, stickers: 0, sounds: 3 },
}

describe('a plan refusal', () => {
  it('travels in the error message, with the limit and the number', () => {
    expect(planLimitCode({ limit: 'members', max: 20 })).toBe('plan_limit:members:20')
    expect(parsePlanLimit('plan_limit:members:20')).toEqual({ limit: 'members', max: 20 })
  })

  it('has no number for something the plan does not include', () => {
    expect(planLimitCode({ limit: 'clips', max: null })).toBe('plan_limit:clips')
    expect(parsePlanLimit('plan_limit:clips')).toEqual({ limit: 'clips', max: null })
  })

  it('is still one when the server says nothing more', () => {
    expect(planLimitCode({})).toBe('plan_limit:')
    expect(parsePlanLimit('plan_limit:')).toEqual({ limit: '', max: null })
    expect(parsePlanLimit('plan_limit')).toEqual({ limit: '', max: null })
  })

  it('is not read into other errors', () => {
    for (const message of ['rate_limited', 'emoji_limit', 'HTTP 403', 'plan_limits', '', null, undefined]) {
      expect(parsePlanLimit(message)).toBeNull()
    }
  })

  it('is explained in the person\'s language', () => {
    expect(planLimitMessage({ limit: 'members', max: 20 })).toBe('Este servidor está cheio: o plano dele permite 20 membros.')
    expect(planLimitMessage({ limit: 'textChannels', max: 3 })).toBe('O plano deste servidor permite 3 canais de texto.')
    expect(planLimitMessage({ limit: 'ownedServers', max: 3 })).toBe('Uma pessoa pode ter 3 servidores gratuitos.')
    expect(planLimitMessage({ limit: 'customCover', max: null })).toBe('Uma capa própria não faz parte do plano deste servidor.')
    expect(planLimitMessage({ limit: 'clips', max: null })).toMatch(/^Clipes não podem ser enviados/)
  })

  it('falls back to a plain sentence for a limit this app does not know', () => {
    expect(planLimitMessage({ limit: 'ponies', max: 3 })).toBe('O plano deste servidor não permite isso.')
    // A counted limit that came without its number.
    expect(planLimitMessage({ limit: 'members', max: null })).toBe('O plano deste servidor não permite isso.')
  })

  it('is what every screen that shows a server error says', () => {
    expect(translateApiError('plan_limit:voiceChannels:3', 'Falhou')).toBe('O plano deste servidor permite 3 canais de voz.')
    expect(gifErrorMessage(new Error('plan_limit:gifSearchesPerDay:20'))).toMatch(/^Você usou as 20 buscas de GIF de hoje\./)
  })

  describe('in English', () => {
    afterEach(() => void i18n.changeLanguage('pt-BR'))

    it('follows the UI language', async () => {
      await i18n.changeLanguage('en')
      expect(translateApiError('plan_limit:members:20', 'x')).toBe('This server is full: its plan allows 20 members.')
    })
  })
})

describe('apiFetch', () => {
  afterEach(() => vi.unstubAllGlobals())

  function answer(status: number, body: unknown) {
    vi.stubGlobal('fetch', vi.fn(async () => new Response(JSON.stringify(body), { status })))
  }

  it('throws the plan refusal with its limit and number', async () => {
    answer(403, { error: 'plan_limit', limit: 'textChannels', max: 3 })
    await expect(apiFetch('/api/servers/s1/channels')).rejects.toMatchObject({ message: 'plan_limit:textChannels:3', status: 403 })
  })

  it('throws other errors as before', async () => {
    answer(403, { error: 'insufficient permissions' })
    await expect(apiFetch('/api/servers/s1/channels')).rejects.toMatchObject({ message: 'insufficient permissions', status: 403 })
  })
})

describe('the plan page', () => {
  it('has one row per count, with the plan\'s limit', () => {
    expect(usageRows(free)).toEqual([
      { key: 'members', used: 7, max: 20 },
      { key: 'textChannels', used: 3, max: 3 },
      { key: 'voiceChannels', used: 0, max: 3 },
      { key: 'emojis', used: 12, max: 10 },
      { key: 'stickers', used: 1, max: 10 },
      { key: 'sounds', used: 0, max: 10 },
    ])
  })

  it('has no limit where the plan sets none', () => {
    const rows = usageRows(legacy)
    expect(rows[0]).toEqual({ key: 'members', used: 143, max: null })
    expect(rows[3]).toEqual({ key: 'emojis', used: 20, max: 50 })
  })

  it('knows how full a row is; a server over its limit is simply full', () => {
    const [members, text, voice, emojis] = usageRows(free)
    expect(usageFraction(members)).toBeCloseTo(0.35)
    expect(usageFraction(text)).toBe(1)
    expect(usageFraction(voice)).toBe(0)
    expect(usageFraction(emojis)).toBe(1)
    expect([members, text, voice, emojis].map(isFull)).toEqual([false, true, false, true])
    expect(isFull(usageRows(legacy)[0])).toBe(false)
    expect(usageFraction(usageRows(legacy)[0])).toBe(0)
  })

  it('lists what else the plan limits', () => {
    expect(planNotes(free)).toEqual([
      { key: 'messagesShown', max: 10000 },
      { key: 'customCover' },
      { key: 'clips' },
      { key: 'gifs', max: 20 },
    ])
    expect(planNotes(legacy)).toEqual([])
  })
})
