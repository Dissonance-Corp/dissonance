import { expect, test } from '@playwright/test'
import { createInvite, createServer, user, pageAs } from './support'

test('opening an invite link asks first, then joins the server and opens it', async ({ browser }) => {
  const helena = await user('helena')
  const ivo = await user('ivo')
  const server = await createServer(helena, `Convite ${Date.now()}`)
  const code = await createInvite(helena, server)

  const page = await pageAs(browser, ivo)
  await page.goto(`/app/invite/${code}`)
  await page.getByRole('button', { name: 'Join server' }).click()
  await expect(page).toHaveURL(new RegExp(`/app/servers/${server.id}`), { timeout: 15_000 })
  await expect(page.getByText(server.name).first()).toBeVisible()

  const mine = await (await ivo.api.get('/api/servers')).json()
  expect(mine.data.map((s: { id: string }) => s.id)).toContain(server.id)
})

test('a guest opening an invite is sent to sign in first', async ({ page }) => {
  const helena = await user('helena')
  const code = await createInvite(helena, await createServer(helena))
  await page.goto(`/app/invite/${code}`)
  await expect(page).toHaveURL(new RegExp(`redirect=/app/invite/${code}`))
})
