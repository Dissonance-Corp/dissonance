/**
 * LiveKit's key provider for a call in an encrypted conversation (docs/e2ee.md §16). The
 * key comes from the conversation's group and changes with its epoch: each one goes at its
 * own slot of the key ring, and this browser sends with the latest, while frames still made
 * with the previous one keep decrypting. The text is stretched with PBKDF2, as a passphrase
 * is, which is what the native app does with the same text.
 */
import { BaseKeyProvider, createKeyMaterialFromString } from 'livekit-client'

export class CallKeyProvider extends BaseKeyProvider {
  constructor() {
    // As LiveKit's own provider for a shared key: a frame that does not decrypt is never
    // taken as a reason to ratchet or drop the key.
    super({ sharedKey: true, ratchetWindowSize: 0, failureTolerance: -1 })
  }

  /** Puts `key` at `index` and sends with it from now on. */
  async use(key: string, index: number) {
    this.onSetEncryptionKey(await createKeyMaterialFromString(key), undefined, index)
  }
}
