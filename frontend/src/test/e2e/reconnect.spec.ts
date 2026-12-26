import { test } from '@playwright/test'
import { createInvite, createServer, expectMessage, joinServer, user, pageAs, send } from './support'

test('messages sent while offline show up once the connection is back', async ({ browser }) => {
  const ana = await user('ana')
  const bia = await user('bia')
  const server = await createServer(ana)
  await joinServer(bia, await createInvite(ana, server))
  const url = `/app/servers/${server.id}/channels/${server.channelId}`

  const anaPage = await pageAs(browser, ana)
  const biaPage = await pageAs(browser, bia)
  await anaPage.goto(url)
  await biaPage.goto(url)
  const before = `antes ${Date.now()}`
  await send(anaPage, before)
  await expectMessage(biaPage, before)

  await biaPage.context().setOffline(true)
  const during = [`durante 1 ${Date.now()}`, `durante 2 ${Date.now()}`]
  for (const text of during) await send(anaPage, text)
  await biaPage.context().setOffline(false)

  for (const text of during) await expectMessage(biaPage, text, 30_000)
})
