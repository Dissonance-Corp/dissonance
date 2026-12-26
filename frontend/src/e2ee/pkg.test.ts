// @vitest-environment node
import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { HASH_FILE, NATIVE, PKG, sourceHash } from '../../scripts/e2ee-source.mjs'

/**
 * The encryption package in ./pkg is committed, not built on deploy (docs/e2ee.md §10).
 * The same check runs with the crate's own tests (dissonance-e2ee/tests/package.rs).
 */
describe('the end-to-end encryption package', () => {
  // A copy of frontend/ alone (an image built from it) has no crate to compare with.
  it.skipIf(!existsSync(NATIVE))('was built from the crate as it is now', () => {
    const recorded = readFileSync(HASH_FILE, 'utf8').trim()
    expect(recorded, 'the package is out of date: run `node frontend/scripts/build-e2ee.mjs` and commit src/e2ee/pkg').toBe(sourceHash())
  })

  it('is whole', () => {
    for (const file of ['dissonance_e2ee_wasm.js', 'dissonance_e2ee_wasm.d.ts', 'dissonance_e2ee_wasm_bg.wasm']) {
      expect(existsSync(join(PKG, file)), file).toBe(true)
    }
    // A WebAssembly module starts with "\0asm".
    expect(readFileSync(join(PKG, 'dissonance_e2ee_wasm_bg.wasm')).subarray(0, 4).toString('latin1')).toBe('\0asm')
  })
})
