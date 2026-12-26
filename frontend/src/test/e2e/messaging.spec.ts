import { expect, test } from '@playwright/test'
import { befriend, createInvite, createServer, expectMessage, joinServer, user, openDm, pageAs, send } from './support'

test('two members of a server talk in real time', async ({ browser }) => {
  const ana = await user('ana')
  const bia = await user('bia')
  const server = await createServer(ana)
  await joinServer(bia, await createInvite(ana, server))

  const anaPage = await pageAs(browser, ana)
  const biaPage = await pageAs(browser, bia)
  const url = `/app/servers/${server.id}/channels/${server.channelId}`
  await anaPage.goto(url)
  await biaPage.goto(url)

  const hello = `oi ${Date.now()}`
  await send(anaPage, hello)
  await expectMessage(anaPage, hello)
  await expectMessage(biaPage, hello)

  const reply = `tudo bem? ${Date.now()}`
  await send(biaPage, reply)
  await expectMessage(anaPage, reply)
})

test('friends talk in a DM in real time', async ({ browser }) => {
  const carla = await user('carla')
  const dani = await user('dani')
  await befriend(carla, dani)
  const dm = await openDm(carla, dani)

  const carlaPage = await pageAs(browser, carla)
  const daniPage = await pageAs(browser, dani)
  await carlaPage.goto(`/app/dm/${dm}`)
  await daniPage.goto(`/app/dm/${dm}`)

  const text = `dm ${Date.now()}`
  await send(carlaPage, text)
  await expectMessage(daniPage, text)
})

test('after unfriending, the DM box is locked with the reason', async ({ browser }) => {
  const eva = await user('eva')
  const fabio = await user('fabio')
  await befriend(eva, fabio)
  const dm = await openDm(eva, fabio)
  await eva.api.delete(`/api/friends/${fabio.id}`)

  const page = await pageAs(browser, eva)
  await page.goto(`/app/dm/${dm}`)
  const box = page.getByRole('textbox', { name: 'Message box' })
  await expect(box).toBeDisabled()
  await expect(box).toHaveAttribute('placeholder', /Only friends can message each other/)
})
