import { describe, expect, it } from 'vitest'
import { readdirSync } from 'node:fs'
import { join } from 'node:path'
import catalog from './catalog.json'
import { BUILTIN_SOUNDS, builtinUrl, packSound, PACKS, SOURCES } from './catalog'
import { SOUND_EVENTS } from './events'
import strings from '@/i18n/catalog/settings.json'

// Tests run from `frontend/`.
const libraryDir = join(process.cwd(), 'src/assets/sounds/library')
const files = readdirSync(libraryDir)
  .filter((f) => f.endsWith('.mp3'))
  .map((f) => f.slice(0, -4))

describe('the sound library', () => {
  it('every pack gives every event a sound that exists, at a sane gain', () => {
    expect(Object.keys(catalog.packs).sort()).toEqual([...PACKS].sort())
    for (const pack of PACKS) {
      expect(Object.keys(catalog.packs[pack]).sort()).toEqual([...SOUND_EVENTS].sort())
      for (const event of SOUND_EVENTS) {
        const { id, gainDb } = packSound(pack, event)
        expect(builtinUrl(id), `${pack}/${event}: ${id}`).toBeTruthy()
        expect(gainDb).toBeGreaterThanOrEqual(-12)
        expect(gainDb).toBeLessThanOrEqual(6)
      }
    }
  })

  it('the catalog and the files on disk are the same set', () => {
    expect(BUILTIN_SOUNDS.map((s) => s.id).sort()).toEqual([...files].sort())
  })

  it('every sound has a known source and a length', () => {
    for (const s of BUILTIN_SOUNDS) {
      expect(SOURCES).toContain(s.source)
      expect(s.seconds).toBeGreaterThan(0)
      expect(s.seconds).toBeLessThanOrEqual(6)
    }
  })

  it('on/off pairs never share a sound within a pack', () => {
    const pairs = [
      ['voiceJoin', 'voiceLeave'],
      ['personJoin', 'personLeave'],
      ['liveStart', 'liveStop'],
      ['watchStart', 'watchStop'],
      ['cameraOn', 'cameraOff'],
      ['mute', 'unmute'],
      ['deafen', 'undeafen'],
      ['pttOn', 'pttOff'],
      ['disconnected', 'reconnected'],
    ] as const
    for (const pack of PACKS) {
      for (const [a, b] of pairs) expect(packSound(pack, a).id, `${pack}: ${a}/${b}`).not.toBe(packSound(pack, b).id)
    }
  })

  it("every sound has a name: the source's own, or ours in the translations", () => {
    for (const s of BUILTIN_SOUNDS) {
      if (s.name) continue
      expect(Object.keys(strings), s.id).toContain(`settings.sounds.names.${s.id}`)
    }
  })
})
