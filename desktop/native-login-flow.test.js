'use strict'

const test = require('node:test')
const assert = require('node:assert/strict')
const http = require('node:http')
const { createLoginFlow } = require('./native-login')

function get(port, path, method = 'GET') {
  return new Promise((resolve, reject) => {
    const req = http.request({ host: '127.0.0.1', port, path, method, agent: false }, (res) => {
      let body = ''
      res.on('data', (chunk) => (body += chunk))
      res.on('end', () => resolve({ status: res.statusCode, body, headers: res.headers }))
    })
    req.on('error', reject)
    req.end()
  })
}

// Builds a flow whose "browser" is captured instead of opened.
function setup(overrides = {}) {
  const opened = []
  const redeemed = []
  let onOpen
  const openedPromise = new Promise((resolve) => (onOpen = resolve))
  const flow = createLoginFlow({
    appOrigin: 'https://dissonance.example',
    openExternal: (url) => {
      opened.push(url)
      onOpen(new URL(url))
    },
    redeem: async (args) => {
      redeemed.push(args)
    },
    ...overrides,
  })
  return { flow, opened, redeemed, openedPromise }
}

test('happy path: browser URL, callback, redeem with the verifier, success page', async () => {
  const { flow, redeemed, openedPromise } = setup()
  const result = flow.start()
  const url = await openedPromise

  assert.equal(url.origin, 'https://dissonance.example')
  assert.equal(url.pathname, '/auth/desktop/google')
  const port = Number(url.searchParams.get('port'))
  const state = url.searchParams.get('state')
  assert.ok(port >= 1024 && port <= 65535)

  const res = await get(port, `/callback?code=ONE_time-code&state=${state}`)
  assert.equal(res.status, 200)
  assert.match(res.body, /Tudo certo/)
  assert.match(res.headers['content-security-policy'], /default-src 'none'/)

  assert.deepEqual(await result, { ok: true })
  assert.equal(redeemed.length, 1)
  assert.equal(redeemed[0].code, 'ONE_time-code')
  // The verifier is the secret behind the challenge sent to the server.
  const challenge = require('node:crypto').createHash('sha256').update(redeemed[0].verifier).digest('base64url')
  assert.equal(url.searchParams.get('code_challenge'), challenge)
})

test('the listener is closed once the sign-in ends', async () => {
  const { flow, openedPromise } = setup()
  const result = flow.start()
  const url = await openedPromise
  const port = Number(url.searchParams.get('port'))
  await get(port, `/callback?code=abc&state=${url.searchParams.get('state')}`)
  await result
  await assert.rejects(get(port, '/callback'))
})

test('a forged state is refused and the flow keeps waiting for the real callback', async () => {
  const { flow, redeemed, openedPromise } = setup()
  const result = flow.start()
  const url = await openedPromise
  const port = Number(url.searchParams.get('port'))

  assert.equal((await get(port, '/callback?code=evil&state=forged')).status, 400)
  assert.equal((await get(port, '/favicon.ico')).status, 404)
  assert.equal((await get(port, `/callback?code=x&state=${url.searchParams.get('state')}`, 'POST')).status, 405)
  assert.equal(redeemed.length, 0)

  await get(port, `/callback?code=good&state=${url.searchParams.get('state')}`)
  assert.deepEqual(await result, { ok: true })
  assert.deepEqual(redeemed.map((r) => r.code), ['good'])
})

test('an error reported by the server ends the flow as denied', async () => {
  const { flow, redeemed, openedPromise } = setup()
  const result = flow.start()
  const url = await openedPromise
  const port = Number(url.searchParams.get('port'))

  const res = await get(port, `/callback?error=access_denied&state=${url.searchParams.get('state')}`)
  assert.match(res.body, /Não foi possível entrar/)
  assert.deepEqual(await result, { ok: false, reason: 'denied' })
  assert.equal(redeemed.length, 0)
})

test('a failed redemption ends the flow as redeem and shows the failure page', async () => {
  const { flow, openedPromise } = setup({
    redeem: async () => {
      throw new Error('401')
    },
  })
  const result = flow.start()
  const url = await openedPromise
  const port = Number(url.searchParams.get('port'))

  const res = await get(port, `/callback?code=used&state=${url.searchParams.get('state')}`)
  assert.match(res.body, /Não foi possível entrar/)
  assert.deepEqual(await result, { ok: false, reason: 'redeem' })
})

test('nothing from the request is reflected into the page', async () => {
  const { flow, openedPromise } = setup()
  const result = flow.start()
  const url = await openedPromise
  const port = Number(url.searchParams.get('port'))
  const res = await get(port, `/callback?error=%3Cscript%3Ealert(1)%3C%2Fscript%3E&state=${url.searchParams.get('state')}`)
  assert.equal(res.body.includes('<script>'), false)
  await result
})

test('it gives up after the timeout and frees the port', async () => {
  const { flow, openedPromise } = setup({ timeoutMs: 50 })
  const result = flow.start()
  const url = await openedPromise
  assert.deepEqual(await result, { ok: false, reason: 'timeout' })
  await assert.rejects(get(Number(url.searchParams.get('port')), '/callback'))
})

test('starting again cancels the previous attempt', async () => {
  const first = setup()
  const firstResult = first.flow.start()
  await first.openedPromise
  const second = first.flow.start()
  assert.deepEqual(await firstResult, { ok: false, reason: 'cancelled' })

  const url = await new Promise((resolve) => {
    const poll = setInterval(() => {
      if (first.opened.length === 2) {
        clearInterval(poll)
        resolve(new URL(first.opened[1]))
      }
    }, 10)
  })
  await get(Number(url.searchParams.get('port')), `/callback?code=c&state=${url.searchParams.get('state')}`)
  assert.deepEqual(await second, { ok: true })
})

test('a browser that cannot be opened ends the flow as open', async () => {
  const { flow } = setup({
    openExternal: () => {
      throw new Error('no browser')
    },
  })
  assert.deepEqual(await flow.start(), { ok: false, reason: 'open' })
})
