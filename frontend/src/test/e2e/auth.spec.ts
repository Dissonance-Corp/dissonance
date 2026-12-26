import { expect, test } from '@playwright/test'
import { PASSWORD, user } from './support'

test.use({ locale: 'en-US' })

test('a guest at /app sees the sign-in form, not the app', async ({ page }) => {
  await page.goto('/app')
  await expect(page.getByLabel('Username or e-mail')).toBeVisible()
  await expect(page.getByRole('textbox', { name: 'Message box' })).toHaveCount(0)
})

test('signing in with username and password opens the app', async ({ page }) => {
  const dani = await user('dani')
  await page.goto('/app')
  await page.getByLabel('Username or e-mail').fill(dani.username)
  await page.getByLabel('Password', { exact: true }).fill(PASSWORD)
  await page.getByLabel('Password', { exact: true }).press('Enter')
  await expect(page.getByText(dani.displayName).first()).toBeVisible({ timeout: 15_000 })
  await expect(page.getByLabel('Username or e-mail')).toHaveCount(0)
})

test('a wrong password keeps the form and says so', async ({ page }) => {
  // Its own user: failed sign-ins count toward that account's limit (10 per 5 minutes).
  const intruso = await user('intruso')
  await page.goto('/app')
  await page.getByLabel('Username or e-mail').fill(intruso.username)
  await page.getByLabel('Password', { exact: true }).fill('wrong password here')
  await page.getByLabel('Password', { exact: true }).press('Enter')
  await expect(page.getByRole('alert').first()).toBeVisible()
  await expect(page.getByLabel('Username or e-mail')).toBeVisible()
})

test('unknown paths fall back to the app', async ({ page }) => {
  await page.goto('/app/does-not-exist')
  await expect(page).toHaveURL(/\/app\/?$/)
})
