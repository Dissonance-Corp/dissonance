// @vitest-environment node
import 'fake-indexeddb/auto'
import { IDBFactory } from 'fake-indexeddb'
import { beforeEach, describe, expect, it } from 'vitest'
import { callKey, loadCallKeys, resetCallKeysForTests, setCallKey, useCallKeys } from './callKeys'

function rows(factory: IDBFactory): Promise<unknown[]> {
  return new Promise((resolve, reject) => {
    const opening = factory.open('dissonance-call-keys')
    opening.onsuccess = () => {
      const request = opening.result.transaction('keys').objectStore('keys').getAll()
      request.onsuccess = () => {
        opening.result.close()
        resolve(request.result)
      }
      request.onerror = () => reject(request.error)
    }
  })
}

beforeEach(() => resetCallKeysForTests())

describe('the passphrases of encrypted voice channels', () => {
  it('are kept per channel, and forgotten on request', async () => {
    const factory = new IDBFactory()
    expect(await callKey('ch1', factory)).toBeUndefined()
    await setCallKey('ch1', 'cavalo correto bateria grampo', factory)
    await setCallKey('ch2', 'outra senha comprida', factory)
    expect(await callKey('ch1', factory)).toBe('cavalo correto bateria grampo')
    expect([...useCallKeys.getState().channels].sort()).toEqual(['ch1', 'ch2'])

    await setCallKey('ch1', null, factory)
    expect(await callKey('ch1', factory)).toBeUndefined()
    expect([...useCallKeys.getState().channels]).toEqual(['ch2'])
  })

  it('stay in the browser sealed, and the list comes back on the next page', async () => {
    const factory = new IDBFactory()
    await setCallKey('ch1', 'cavalo correto bateria grampo', factory)
    const [sealed] = (await rows(factory)) as Uint8Array[]
    expect(new TextDecoder('latin1').decode(sealed)).not.toContain('cavalo')

    resetCallKeysForTests()
    await loadCallKeys(factory)
    expect([...useCallKeys.getState().channels]).toEqual(['ch1'])
    expect(await callKey('ch1', factory)).toBe('cavalo correto bateria grampo')
  })
})
