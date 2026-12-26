// @vitest-environment node
import { describe, expect, it } from 'vitest'
import { KeyProviderEvent, type KeyInfo } from 'livekit-client'
import { CallKeyProvider } from './callKeyProvider'

describe("an encrypted conversation's call key provider", () => {
  it('puts each epoch’s key at its own slot, as a shared key', async () => {
    const provider = new CallKeyProvider()
    const set: Array<[number | undefined, string | undefined]> = []
    provider.on(KeyProviderEvent.SetKey, (info: KeyInfo) => set.push([info.keyIndex, info.participantIdentity]))

    await provider.use('a2V5IG9mIGVwb2NoIDM=', 3)
    await provider.use('a2V5IG9mIGVwb2NoIDQ=', 4)

    expect(set).toEqual([
      [3, undefined],
      [4, undefined],
    ])
    expect(provider.getOptions().sharedKey).toBe(true)
    // Both stay in the ring: frames still made with epoch 3's key keep decrypting.
    expect(provider.getKeys().map((k) => k.keyIndex)).toEqual([3, 4])
  })
})
