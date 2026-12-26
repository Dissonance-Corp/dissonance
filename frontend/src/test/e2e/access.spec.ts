import { expect, test } from '@playwright/test'
import { createServer, expectMessage, user, pageAs, send } from './support'

test('someone outside a server cannot read it, through the app or the API', async ({ browser }) => {
  const gil = await user('gil')
  const intruso = await user('intruso')
  const server = await createServer(gil, 'Secreto')

  const gilPage = await pageAs(browser, gil)
  await gilPage.goto(`/app/servers/${server.id}/channels/${server.channelId}`)
  const secret = `segredo ${Date.now()}`
  await send(gilPage, secret)
  await expectMessage(gilPage, secret)

  const page = await pageAs(browser, intruso)
  await page.goto(`/app/servers/${server.id}/channels/${server.channelId}`)
  await page.waitForLoadState('networkidle')
  await expect(page.getByText(secret)).toHaveCount(0)

  expect((await intruso.api.get(`/api/servers/${server.id}`)).status()).toBe(403)
  expect((await intruso.api.get(`/api/channels/${server.channelId}/messages`)).status()).toBe(403)
})

test('a request from another site is refused (CSRF)', async () => {
  const gil = await user('gil')
  const res = await gil.api.post('/api/servers', { data: { name: 'x' }, headers: { origin: 'https://evil.example' } })
  expect(res.status()).toBe(403)
})
