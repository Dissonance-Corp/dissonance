import { readFileSync } from 'node:fs'
import { expect, test, type Page } from '@playwright/test'
import { befriend, expectMessage, openDm, pageAs, send, user } from './support'

/**
 * End-to-end encryption through the screens (docs/e2ee.md): turning it on, talking,
 * editing, a second tab, a reload, another browser of the same person, what is left on
 * disk, and the backup that brings the history to a third browser. The conversation stays encrypted between runs (it cannot be turned off), so
 * the first steps allow for that.
 */

const lock = (page: Page) => page.getByTestId('e2ee-on')
const note = (page: Page) => page.getByTestId('e2ee-note')
const line = (page: Page) => page.getByTestId('e2ee-line')

/**
 * This browser already answered the backup's prompts for the account (docs/e2ee.md §15):
 * for the flows that are not about the backup, so no dialog covers the conversation.
 */
async function backupPromptsAnswered(page: Page, account: { id: string }) {
  await page.context().addInitScript((id) => {
    localStorage.setItem(`dissonance.e2ee.backup.offered:${id}`, '1')
    localStorage.setItem(`dissonance.e2ee.backup.asked:${id}`, '1')
  }, account.id)
}

test('an encrypted conversation between two people, from the screens', async ({ browser }) => {
  test.setTimeout(180_000)
  const gil = await user('gil')
  const ivo = await user('ivo')
  // A backup from an earlier run would ask for its key in the browsers below.
  await gil.api.delete('/api/e2ee/backup')
  await befriend(gil, ivo)
  const conv = await openDm(gil, ivo)
  const url = `/app/dm/${conv}`
  const stamp = Date.now()

  // Where the conversation's sequence was before these browsers opened it.
  const state = (await (await gil.api.get(`/api/dm/${conv}/e2ee`)).json()) as { data: { seq: number } | null }
  const before = state.data?.seq ?? 0

  const gilPage = await pageAs(browser, gil)
  const ivoPage = await pageAs(browser, ivo)
  await backupPromptsAnswered(gilPage, gil)
  await backupPromptsAnswered(ivoPage, ivo)
  await gilPage.goto(url)
  await ivoPage.goto(url)
  await expect(gilPage.getByTestId('dm-title')).toBeVisible()

  // -- turning it on ----------------------------------------------------------------
  const already = await lock(gilPage)
    .waitFor({ timeout: 3000 })
    .then(
      () => true,
      () => false,
    )
  if (!already) {
    await gilPage.getByTestId('e2ee-turn-on').click()
    await expect(gilPage.getByTestId('e2ee-confirm')).toContainText("can't be undone")
    await gilPage.getByRole('button', { name: 'Encrypt', exact: true }).click()
    await expect(gilPage.getByText('This conversation is now end-to-end encrypted.').first()).toBeVisible()
  }
  await expect(lock(gilPage)).toBeVisible()
  // The other person sees the lock without reloading, and is offered nothing to turn on.
  await expect(lock(ivoPage)).toBeVisible({ timeout: 15_000 })
  if (already) {
    // From an earlier run: both browsers are new devices that join the group by themselves,
    // each with a commit. Until both are in, a message would go to a group without one of them.
    const joined = async () => {
      const page = (await (await gil.api.get(`/api/dm/${conv}/e2ee/events?after=${before}&limit=200`)).json()) as {
        events: Array<{ kind: string; senderId?: string }>
      }
      const committed = new Set(page.events.filter((e) => e.kind === 'commit').map((e) => e.senderId))
      return committed.has(gil.id) && committed.has(ivo.id)
    }
    await expect.poll(joined, { timeout: 15_000 }).toBe(true)
  }
  await expect(ivoPage.getByTestId('e2ee-turn-on')).toHaveCount(0)

  // -- messages, both ways ------------------------------------------------------------
  // No emoji: the chat draws one as a picture, and the text is then not found as it was typed.
  const first = `do Gil ${stamp}`
  await send(gilPage, first)
  await expectMessage(gilPage, first)
  await expectMessage(ivoPage, first)
  const reply = `do Ivo ${stamp}`
  await send(ivoPage, reply)
  await expectMessage(gilPage, reply)
  await expectMessage(ivoPage, reply)

  // -- safety numbers ---------------------------------------------------------------------
  // Each opens the lock (once both have talked, so each has the other's current devices):
  // both read the same 60 digits. Gil says it matched.
  const numberOf = async (page: Page) => {
    await lock(page).click()
    const digits = page.getByTestId('safety-digits')
    await expect(digits).toBeVisible({ timeout: 15_000 })
    return digits.getAttribute('data-digits')
  }
  const fromGil = await numberOf(gilPage)
  expect(fromGil).toMatch(/^\d{60}$/)
  expect(await numberOf(ivoPage)).toBe(fromGil)
  await gilPage.getByRole('button', { name: 'Mark as verified' }).click()
  await expect(gilPage.getByTestId('safety-trust')).toHaveAttribute('data-trust', 'verified')
  for (const page of [gilPage, ivoPage]) await page.keyboard.press('Escape')

  // The server's copy has no text, and its line for old apps never shows here.
  const history = await (await gil.api.get(`/api/dm/${conv}/messages`)).text()
  expect(history).not.toContain(first)
  expect(history).not.toContain(reply)
  await expect(gilPage.getByText('Mensagem criptografada')).toHaveCount(0)
  await expect(ivoPage.getByText('Mensagem criptografada')).toHaveCount(0)

  // -- an edit ------------------------------------------------------------------------
  const edited = `do Ivo ${stamp}, editado`
  const box = ivoPage.getByRole('textbox', { name: 'Message box' })
  await box.press('ArrowUp')
  const editor = ivoPage.locator('textarea').filter({ hasText: reply })
  await editor.fill(edited)
  await editor.press('Enter')
  await expectMessage(ivoPage, edited)
  await expectMessage(gilPage, edited)

  // -- files ------------------------------------------------------------------------------
  // A picture and a text file, through the composer: encrypted in the browser, then uploaded.
  const picture = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAACgAAAAeCAIAAADRv8uKAAAAK0lEQVR4nO3NMQ0AAAgDsAmbfxWIQQYcTfo3056IWCwWi8VisVgsFovnbbwC1TobPVDd6AAAAABJRU5ErkJggg==', 'base64')
  const notes = `notas ${stamp}`
  await gilPage.locator('input[type="file"]').setInputFiles([
    { name: 'praia.png', mimeType: 'image/png', buffer: picture },
    { name: 'notas.txt', mimeType: 'text/plain', buffer: Buffer.from(notes) },
  ])
  await send(gilPage, `arquivos ${stamp}`)
  await expectMessage(ivoPage, `arquivos ${stamp}`)
  // What the server holds says nothing of what the files are.
  const kept = ((await (await gil.api.get(`/api/dm/${conv}/messages`)).json()) as {
    messages: Array<{ content: string; attachments: Array<{ url: string; filename: string; contentType: string }> }>
  }).messages.find((m) => m.attachments.length === 2)
  expect(kept?.attachments.map((a) => [a.filename, a.contentType])).toEqual([
    ['encrypted.bin', 'application/octet-stream'],
    ['encrypted.bin', 'application/octet-stream'],
  ])
  for (const file of kept?.attachments ?? []) {
    const bytes = await (await gil.api.get(file.url)).body()
    expect(bytes.toString('latin1')).not.toContain(notes)
    expect(bytes.includes(picture)).toBe(false)
  }
  // The other side shows the picture, decrypted in the browser, and the file by its name.
  for (const page of [ivoPage, gilPage]) {
    const shown = page.locator('img[alt="praia.png"]').last()
    await expect(shown).toBeVisible({ timeout: 15_000 })
    await expect(shown).toHaveAttribute('src', /^blob:/)
    expect(await shown.evaluate((img: HTMLImageElement) => [img.naturalWidth, img.naturalHeight])).toEqual([40, 30])
  }
  const card = ivoPage.getByTestId('e2ee-file').filter({ hasText: 'notas.txt' }).last()
  await expect(card).toBeVisible()
  const download = ivoPage.waitForEvent('download')
  await card.getByRole('button', { name: 'notas.txt' }).click()
  const saved = await download
  expect(saved.suggestedFilename()).toBe('notas.txt')
  const path = await saved.path()
  expect(readFileSync(path, 'utf8')).toBe(notes)

  // -- the conversation list shows the text this browser has ----------------------------
  await ivoPage.goto('/app/dm')
  await expect(ivoPage.getByText(`arquivos ${stamp}`).first()).toBeVisible()

  // -- a second tab, then the first one closes ------------------------------------------
  const secondTab = await gilPage.context().newPage()
  await secondTab.goto(url)
  await expectMessage(secondTab, first)
  await expectMessage(secondTab, edited)
  const fromSecond = `da segunda aba ${stamp}`
  await send(secondTab, fromSecond)
  await expectMessage(gilPage, fromSecond)
  await ivoPage.goto(url)
  await expectMessage(ivoPage, fromSecond)
  await gilPage.close()
  const afterClosing = `depois de fechar a primeira ${stamp}`
  await send(secondTab, afterClosing)
  await expectMessage(secondTab, afterClosing)
  await expectMessage(ivoPage, afterClosing)

  // -- a reload -------------------------------------------------------------------------
  await secondTab.reload()
  await expect(lock(secondTab)).toBeVisible()
  // Everything said in this run is still readable (what an earlier run left is not: this
  // browser was not there for it).
  for (const text of [first, edited, fromSecond, afterClosing]) await expectMessage(secondTab, text)

  // -- what the browser keeps on disk -----------------------------------------------------
  const disk = await secondTab.evaluate(async (id) => {
    const opening = indexedDB.open(`dissonance-e2ee:${id}`)
    const db = await new Promise<IDBDatabase>((resolve) => (opening.onsuccess = () => resolve(opening.result)))
    const all = (name: string) =>
      new Promise<unknown[]>((resolve) => {
        const request = db.transaction(name).objectStore(name).getAll()
        request.onsuccess = () => resolve(request.result)
      })
    const sealed = (await Promise.all(['state', 'messages', 'outbox', 'notices'].map(all))).flat() as Array<{ sealed: Uint8Array }>
    const [key] = (await all('meta')) as CryptoKey[]
    const exported = await crypto.subtle.exportKey('raw', key).then(
      () => true,
      () => false,
    )
    db.close()
    return {
      rows: sealed.length,
      text: sealed.map((row) => new TextDecoder('latin1').decode(row.sealed)).join('|'),
      extractable: key.extractable,
      exported,
    }
  }, gil.id)
  expect(disk.rows).toBeGreaterThan(10)
  expect(disk.text).not.toContain('do Gil')
  expect(disk.text).not.toContain('do Ivo')
  expect(disk).toMatchObject({ extractable: false, exported: false })

  // -- another browser of Gil's: a new device --------------------------------------------
  await secondTab.close()
  const otherBrowser = await pageAs(browser, gil)
  await backupPromptsAnswered(otherBrowser, gil)
  await otherBrowser.goto(url)
  await expect(lock(otherBrowser)).toBeVisible()
  // It was not there for what came before: it says so, instead of showing nothing.
  await expect(note(otherBrowser).first()).toContainText('before this device joined')
  await expect(otherBrowser.getByText(first)).toHaveCount(0)
  // The other person is told that a device joined.
  await expect(line(ivoPage).first()).toBeVisible({ timeout: 15_000 })
  const fromNew = `do navegador novo ${stamp}`
  await send(otherBrowser, fromNew)
  await expectMessage(otherBrowser, fromNew)
  await expectMessage(ivoPage, fromNew)
  // Gil's own new device changes the number, not Ivo's half: Gil's first browser still
  // trusts Ivo. (Ivo never said it matched, so he gets no warning either.)
  await expect(ivoPage.getByText(/safety number with/)).toHaveCount(0)
  const toNew = `para o navegador novo ${stamp}`
  await send(ivoPage, toNew)
  await expectMessage(otherBrowser, toNew)

  // -- the backup (docs/e2ee.md section 15) ------------------------------------------------
  // Turned on from the settings of Gil's second browser; the key is shown once.
  await otherBrowser.getByRole('button', { name: 'User settings' }).click()
  await otherBrowser.getByRole('button', { name: 'Sessions' }).first().click()
  const backupCard = otherBrowser.getByTestId('backup-settings')
  await expect(backupCard).toHaveAttribute('data-state', 'off')
  await backupCard.getByTestId('backup-on').click()
  const keyText = otherBrowser.getByTestId('backup-key-text')
  await expect(keyText).toHaveText(/^([0-9A-Z]{4} ){12}[0-9A-Z]{4}$/)
  const recoveryKey = (await keyText.textContent()) ?? ''
  await expect(otherBrowser.getByRole('button', { name: 'Done' })).toBeDisabled()
  await otherBrowser.getByTestId('backup-key-saved').check()
  await otherBrowser.getByRole('button', { name: 'Done' }).click()
  await expect(backupCard).toHaveAttribute('data-state', 'on')
  // What that browser has goes up: its two messages, and the record that checks the key.
  await expect
    .poll(async () => ((await (await gil.api.get('/api/e2ee/backup')).json()) as { data: { records: number } | null }).data?.records ?? 0, {
      timeout: 15_000,
    })
    .toBeGreaterThanOrEqual(3)
  await otherBrowser.keyboard.press('Escape')

  // A third browser of Gil's asks for the key by itself, and refuses a wrong one.
  const third = await pageAs(browser, gil)
  await third.goto(url)
  const ask = third.getByTestId('backup-ask')
  await expect(ask).toBeVisible({ timeout: 15_000 })
  await third.getByTestId('backup-key-input').fill(Array(13).fill('0000').join(' '))
  await third.getByTestId('backup-restore').click()
  await expect(ask.getByRole('alert')).toContainText("doesn't open the backup")
  // Typed in lower case: it opens. What came before this browser joined reads as it was
  // written, without a reload.
  await third.getByTestId('backup-key-input').fill(recoveryKey.toLowerCase())
  await third.getByTestId('backup-restore').click()
  await expect(ask).toHaveCount(0)
  await expect(third.getByText(/^Messages restored: \d+\.$/)).toBeVisible()
  await expectMessage(third, fromNew)
  await expectMessage(third, toNew)

  // Turned off from the third browser: the server keeps nothing.
  await third.getByRole('button', { name: 'User settings' }).click()
  await third.getByRole('button', { name: 'Sessions' }).first().click()
  const thirdCard = third.getByTestId('backup-settings')
  await expect(thirdCard).toHaveAttribute('data-state', 'on')
  await thirdCard.getByTestId('backup-off').click()
  await third.getByTestId('backup-off-yes').click()
  await expect(thirdCard).toHaveAttribute('data-state', 'off')
  expect(((await (await gil.api.get('/api/e2ee/backup')).json()) as { data: unknown }).data).toBeNull()
})
