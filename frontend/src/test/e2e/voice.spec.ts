import { expect, test } from '@playwright/test'
import { createInvite, createServer, createVoiceChannel, joinServer, user, pageAs } from './support'

// Needs LiveKit (the stack's `livekit` service). The browser gets a fake microphone.
test.use({ launchOptions: { args: ['--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream'] } })

test('joining and leaving a call shows up for the other members', async ({ browser }) => {
  const gil = await user('gil')
  const helena = await user('helena')
  const server = await createServer(gil)
  await createVoiceChannel(gil, server, 'Sala E2E')
  await joinServer(helena, await createInvite(gil, server))
  const url = `/app/servers/${server.id}/channels/${server.channelId}`

  const gilPage = await pageAs(browser, gil)
  const helenaPage = await pageAs(browser, helena)
  await gilPage.context().grantPermissions(['microphone'])
  await gilPage.goto(url)
  await helenaPage.goto(url)

  await gilPage.getByRole('button', { name: /Sala E2E/ }).first().click()
  await expect(gilPage.getByTestId('voice-hang-up')).toBeVisible({ timeout: 20_000 })

  // Bia sees Ana listed in the room.
  const room = helenaPage.getByTestId('voice-drop-zone').filter({ hasText: 'Sala E2E' })
  await expect(room.getByText(gil.displayName)).toBeVisible({ timeout: 20_000 })

  await gilPage.getByTestId('voice-hang-up').click()
  await expect(room.getByText(gil.displayName)).toHaveCount(0, { timeout: 20_000 })
})
