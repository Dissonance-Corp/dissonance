// Runs worker.js in a real Chromium, twice, with the browser closed in between:
//   node web/worker-check/run.mjs
//
// Uses the Playwright already installed for the web client's E2E tests
// (frontend/node_modules); set PLAYWRIGHT_DIR to use another one.

import { createServer } from 'node:http'
import { readFile, mkdtemp, rm } from 'node:fs/promises'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import { extname, join, normalize } from 'node:path'
import { fileURLToPath } from 'node:url'
import assert from 'node:assert/strict'

const here = fileURLToPath(new URL('.', import.meta.url))
const webRoot = join(here, '..')
const playwrightDir =
  process.env.PLAYWRIGHT_DIR ?? join(here, '../../../../../frontend/node_modules/playwright')
const { chromium } = createRequire(import.meta.url)(playwrightDir)

const types = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm' }
const server = createServer(async (req, res) => {
  const path = normalize(decodeURIComponent(new URL(req.url, 'http://x').pathname)).replace(/^[\\/]+/, '')
  try {
    const body = await readFile(join(webRoot, path))
    res.writeHead(200, { 'content-type': types[extname(path)] ?? 'application/octet-stream' })
    res.end(body)
  } catch {
    res.writeHead(404).end()
  }
})
await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve))
const origin = `http://127.0.0.1:${server.address().port}`

const profile = await mkdtemp(join(tmpdir(), 'e2ee-prototype-'))

async function visit(phase) {
  const browser = await chromium.launchPersistentContext(profile, { headless: true })
  try {
    const page = await browser.newPage()
    await page.goto(`${origin}/worker-check/index.html?phase=${phase}`)
    await page.waitForFunction(() => document.title === 'done', null, { timeout: 30_000 })
    return await page.evaluate(() => window.__result)
  } finally {
    await browser.close()
  }
}

try {
  const first = await visit('first')
  console.log('first visit:', JSON.stringify(first, null, 2))
  assert.equal(first.error, undefined)
  assert.equal(first.exportRefused, true, 'the storage key must not be exportable')

  // The browser was closed. A new process, the same profile on disk.
  const second = await visit('second')
  console.log('after closing and reopening the browser:', JSON.stringify(second, null, 2))
  assert.equal(second.error, undefined)
  assert.equal(second.keyIsCryptoKey, true)
  assert.equal(second.keyExtractable, false)
  assert.deepEqual(second.members, ['ana/web', 'bruno/pc'])
  assert.deepEqual(second.read, { kind: 'message', from: 'bruno/pc', text: 'sent while you were away' })
  console.log('\nWeb Worker + IndexedDB + non-extractable key: ok.')
} catch (e) {
  console.error(`\nFAILED: ${e.message}`)
  process.exitCode = 1
} finally {
  server.close()
  await rm(profile, { recursive: true, force: true }).catch(() => {})
}
