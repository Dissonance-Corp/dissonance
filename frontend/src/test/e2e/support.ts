/**
 * Helpers for the end-to-end suite. Setup goes through the API (fast, no clicking): users,
 * servers, invites, friendships. Only what a test is about goes through the UI.
 *
 * Needs the whole stack running (the first run also needs `REGISTRATION=open`, to create the
 * test users), with the web app at `PLAYWRIGHT_BASE_URL` (default http://localhost:5173, the
 * Vite dev server, which proxies /api, /auth and /socket to the backend). See docs/testing.md,
 * "End-to-end".
 */
import { readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { expect, request, type APIRequestContext, type Browser, type Page } from '@playwright/test'

export const BASE_URL = process.env.PLAYWRIGHT_BASE_URL ?? 'http://localhost:5173'
export const PASSWORD = 'correct horse battery staple'

/**
 * The test users. Each test uses its own (`ana`/`bia` in one test, `carla`/`dani` in another...)
 * so tests running side by side don't change each other's friendships.
 */
export const ROLES = [
  'ana', 'bia', 'carla', 'dani', 'eva', 'fabio', 'gil', 'helena', 'ivo', 'intruso',
] as const
export type Role = (typeof ROLES)[number]

export const AUTH_DIR = join(dirname(fileURLToPath(import.meta.url)), '../../../.playwright/auth')
export const usernameOf = (role: Role) => `e2e_${role}`
export const displayNameOf = (role: Role) => `${role[0].toUpperCase()}${role.slice(1)} E2E`

export interface TestUser {
  id: string
  username: string
  displayName: string
  /** API calls as this user (the session cookie is kept). */
  api: APIRequestContext
}

const unique = () => `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`

async function ok<T = Record<string, unknown>>(res: Awaited<ReturnType<APIRequestContext['get']>>): Promise<T> {
  if (!res.ok()) throw new Error(`${res.url()} → ${res.status()} ${await res.text()}`)
  return (res.status() === 204 ? {} : await res.json()) as T
}

/** A test user, signed in by `global-setup.ts`. */
export async function user(role: Role): Promise<TestUser> {
  const ids = JSON.parse(readFileSync(join(AUTH_DIR, 'users.json'), 'utf-8')) as Record<string, string>
  const api = await request.newContext({ baseURL: BASE_URL, storageState: join(AUTH_DIR, `${role}.json`) })
  return { id: ids[role], username: usernameOf(role), displayName: displayNameOf(role), api }
}

/** A browser page signed in as `user`, in English (stable labels). */
export async function pageAs(browser: Browser, user: TestUser): Promise<Page> {
  const context = await browser.newContext({ storageState: await user.api.storageState(), locale: 'en-US' })
  return context.newPage()
}

export interface TestServer {
  id: string
  name: string
  /** The default text channel ("geral"). */
  channelId: string
}

export async function createServer(owner: TestUser, name = `Servidor ${unique()}`): Promise<TestServer> {
  const { data } = await ok<{ data: { id: string } }>(await owner.api.post('/api/servers', { data: { name } }))
  const { data: categories } = await ok<{ data: { channels: { id: string; type: string }[] }[] }>(
    await owner.api.get(`/api/servers/${data.id}/channels`)
  )
  const text = categories.flatMap((c) => c.channels).find((c) => c.type === 'text')!
  return { id: data.id, name, channelId: text.id }
}

export async function createVoiceChannel(owner: TestUser, server: TestServer, name: string): Promise<string> {
  const { data } = await ok<{ data: { id: string } }>(
    await owner.api.post(`/api/servers/${server.id}/channels`, { data: { name, type: 'voice' } })
  )
  return data.id
}

export async function createInvite(owner: TestUser, server: TestServer): Promise<string> {
  const { data } = await ok<{ data: { code: string } }>(await owner.api.post(`/api/servers/${server.id}/invites`, { data: {} }))
  return data.code
}

export async function joinServer(user: TestUser, code: string) {
  await ok(await user.api.post('/api/servers/join', { data: { code } }))
}

/** Makes `a` and `b` friends, from scratch (a friendship left by an earlier run is undone first). */
export async function befriend(a: TestUser, b: TestUser) {
  await a.api.delete(`/api/friends/${b.id}`)
  const { data } = await ok<{ data: { id: string } }>(await a.api.post('/api/friends/requests', { data: { target: b.id } }))
  await ok(await b.api.post(`/api/friends/requests/${data.id}/accept`))
}

export async function openDm(a: TestUser, b: TestUser): Promise<string> {
  const { data } = await ok<{ data: { id: string } }>(await a.api.post('/api/dm', { data: { userId: b.id } }))
  return data.id
}

/** Types `text` in the message box and sends it with Enter. */
export async function send(page: Page, text: string) {
  const box = page.getByRole('textbox', { name: 'Message box' })
  await box.fill(text)
  await box.press('Enter')
}

/** The message shows up in the conversation (real time: no reload). */
export async function expectMessage(page: Page, text: string, timeout = 10_000) {
  await expect(page.getByText(text, { exact: true }).first()).toBeVisible({ timeout })
}
