/**
 * AI noise suppression as an AudioWorklet node. Imported lazily by `noiseGate`
 * only in AI mode, so the WebAssembly is never downloaded otherwise.
 *
 * GTCRN first: in our tests it removed keyboard and mouse clicks entirely, even
 * mid-sentence, where RNNoise only softened them (~3 dB). RNNoise stays as the
 * fallback when GTCRN can't load. Both run at 48 kHz: the audio context must too.
 */

import { GtcrnWorkletNode, RnnoiseWorkletNode, loadGtcrn, loadRnnoise } from '@sapphi-red/web-noise-suppressor'
import gtcrnWorkletUrl from '@sapphi-red/web-noise-suppressor/gtcrnWorklet.js?url'
import gtcrnWasmUrl from '@sapphi-red/web-noise-suppressor/gtcrn.wasm?url'
import rnnoiseWorkletUrl from '@sapphi-red/web-noise-suppressor/rnnoiseWorklet.js?url'
import rnnoiseWasmUrl from '@sapphi-red/web-noise-suppressor/rnnoise.wasm?url'
import rnnoiseSimdWasmUrl from '@sapphi-red/web-noise-suppressor/rnnoise_simd.wasm?url'

export const AI_SAMPLE_RATE = 48000

type Model = 'gtcrn' | 'rnnoise'

const wasm: Partial<Record<Model, Promise<ArrayBuffer>>> = {}
const modules = new WeakMap<BaseAudioContext, Partial<Record<Model, Promise<void>>>>()

function loadWasm(model: Model) {
  wasm[model] ??= (
    model === 'gtcrn' ? loadGtcrn({ url: gtcrnWasmUrl }) : loadRnnoise({ url: rnnoiseWasmUrl, simdUrl: rnnoiseSimdWasmUrl })
  ).catch((e) => {
    delete wasm[model] // try again next time
    throw e
  })
  return wasm[model]!
}

function loadModule(ctx: AudioContext, model: Model) {
  const loaded = modules.get(ctx) ?? {}
  loaded[model] ??= ctx.audioWorklet.addModule(model === 'gtcrn' ? gtcrnWorkletUrl : rnnoiseWorkletUrl)
  modules.set(ctx, loaded)
  return loaded[model]!
}

async function createNode(ctx: AudioContext, model: Model) {
  const [wasmBinary] = await Promise.all([loadWasm(model), loadModule(ctx, model)])
  return model === 'gtcrn'
    ? new GtcrnWorkletNode(ctx, { maxChannels: 1, wasmBinary })
    : new RnnoiseWorkletNode(ctx, { maxChannels: 1, wasmBinary })
}

/** The best AI suppressor this browser can run: GTCRN, else RNNoise. */
export async function createDenoiseNode(ctx: AudioContext): Promise<AudioWorkletNode & { destroy: () => void }> {
  if (ctx.sampleRate !== AI_SAMPLE_RATE) throw new Error(`AI noise suppression needs 48 kHz, got ${ctx.sampleRate}`)
  try {
    return await createNode(ctx, 'gtcrn')
  } catch (e) {
    console.warn('[Dissonance:Voice] GTCRN unavailable, falling back to RNNoise:', e)
    return createNode(ctx, 'rnnoise')
  }
}
