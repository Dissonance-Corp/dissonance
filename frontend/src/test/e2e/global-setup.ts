/**
 * Signs the test users in once per run (creating each account the first time) and saves
 * their sessions in `.playwright/auth/`. Tests reuse them through `user(role)`.
 *
 * A fixed pool, not new accounts per test: sign-up allows 10 new accounts per IP every
 * 10 minutes (the brute-force limits), and the suite must not need them loosened.
 */
import { existsSync, mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { request } from '@playwright/test'
import { AUTH_DIR, BASE_URL, PASSWORD, ROLES, displayNameOf, usernameOf } from './support'

export default async function globalSetup() {
  mkdirSync(AUTH_DIR, { recursive: true })
  const ids: Record<string, string> = {}

  for (const role of ROLES) {
    const file = join(AUTH_DIR, `${role}.json`)

    // A session from an earlier run is reused while it lasts (30 days): sign-in allows 20
    // attempts per minute per IP, and running the suite twice in a row must not hit it.
    if (existsSync(file)) {
      const saved = await request.newContext({ baseURL: BASE_URL, storageState: file })
      const me = await saved.get('/api/me')
      const id = me.ok() ? (await me.json()).data.id : null
      await saved.dispose()
      if (id) {
        ids[role] = id
        continue
      }
    }

    const api = await request.newContext({ baseURL: BASE_URL })
    const username = usernameOf(role)

    let res = await api.post('/auth/password/login', { data: { username, password: PASSWORD } })
    if (res.status() === 401) {
      res = await api.post('/auth/password/register', {
        data: {
          username,
          password: PASSWORD,
          password_confirmation: PASSWORD,
          display_name: displayNameOf(role),
          // On an empty database the first account needs the setup code from the backend's log.
          invite_code: role === ROLES[0] ? process.env.E2E_SETUP_CODE : undefined,
        },
      })
    }
    if (!res.ok()) {
      throw new Error(
        `Could not sign "${username}" in (${res.status()} ${await res.text()}). ` +
          'Is the stack running, with REGISTRATION=open the first time (and E2E_SETUP_CODE on an empty database)?'
      )
    }

    ids[role] = (await res.json()).userId
    await api.storageState({ path: file })
    await api.dispose()
  }

  writeFileSync(join(AUTH_DIR, 'users.json'), JSON.stringify(ids, null, 2))
}
