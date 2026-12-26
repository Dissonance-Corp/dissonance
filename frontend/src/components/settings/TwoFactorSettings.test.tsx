import { describe, it, expect, vi, beforeEach } from 'vitest'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { TwoFactorSettings } from './TwoFactorSettings'
import { cleanCode, codeComplete, groupSecret } from '@/lib/twoFactor'

const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } })

type Handler = (url: string, init?: RequestInit) => Response | undefined
let calls: { url: string; body: unknown }[] = []

function server(handler: Handler) {
  calls = []
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input)
      calls.push({ url, body: init?.body ? JSON.parse(String(init.body)) : undefined })
      return handler(url, init) ?? json({ error: 'not found' }, 404)
    })
  )
}

function renderCard() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  return render(
    <QueryClientProvider client={client}>
      <TwoFactorSettings account="ana" />
    </QueryClientProvider>
  )
}

const CODES = ['ab2c-d3ef', 'gh4j-k5mn', 'pq6r-s7tu', 'vw8x-y9za', 'bc2d-e3fg', 'hj4k-m5np', 'qr6s-t7uv', 'wx8y-z9ab', 'cd2e-f3gh', 'jk4m-n5pq']
const SETUP = { secret: 'JBSWY3DPEHPK3PXP', uri: 'otpauth://x', qr: 'data:image/png;base64,AAAA' }

describe('two-factor code rules', () => {
  it('digits only when turning it on; backup codes elsewhere', () => {
    expect(cleanCode('12 34-56x7', false)).toBe('123456')
    expect(cleanCode('AB2C-D3EF!', true)).toBe('ab2c-d3ef')
    expect(codeComplete('123456', false)).toBe(true)
    expect(codeComplete('ab2c-d3ef', false)).toBe(false)
    expect(codeComplete('ab2cd3ef', true)).toBe(true)
    expect(codeComplete('ab2c-d3', true)).toBe(false)
    expect(groupSecret('JBSWY3DPEHPK3PXP')).toBe('JBSW Y3DP EHPK 3PXP')
  })
})

describe('TwoFactorSettings', () => {
  beforeEach(() => vi.unstubAllGlobals())

  it('turns it on: password, QR and first code, then the backup codes, which must be acknowledged', async () => {
    let enabled = false
    server((url, init) => {
      if (url === '/api/me/2fa') return json({ enabled, backupCodesLeft: enabled ? 10 : 0 })
      if (url === '/api/me/2fa/setup') {
        const body = JSON.parse(String(init?.body))
        return body.password ? json(SETUP) : json({ error: 'wrong password' }, 401)
      }
      if (url === '/api/me/2fa/enable') {
        enabled = true
        return json({ backupCodes: CODES })
      }
    })
    const user = userEvent.setup()
    renderCard()
    await user.click(await screen.findByRole('button', { name: 'Ativar' }))

    // Tried without a password first; this account has one, so it's asked.
    const password = await screen.findByLabelText('Senha')
    await user.type(password, 'correct horse battery')
    await user.click(screen.getByRole('button', { name: 'Próximo' }))

    expect(await screen.findByRole('img', { name: /qr code/i })).toHaveAttribute('src', SETUP.qr)
    expect(screen.getByTestId('two-factor-secret')).toHaveTextContent('JBSW Y3DP EHPK 3PXP')
    const code = screen.getByLabelText('Código do app')
    await user.type(code, '12a345 6')
    expect(code).toHaveValue('123456')
    await user.click(screen.getByRole('button', { name: 'Ativar' }))

    expect(await screen.findByTestId('backup-codes')).toHaveTextContent('ab2c-d3ef')
    expect(screen.getAllByRole('listitem')).toHaveLength(10)
    // No cancel and no Escape while the codes are shown.
    expect(screen.queryByRole('button', { name: 'Cancelar' })).not.toBeInTheDocument()
    await user.keyboard('{Escape}')
    expect(screen.getByTestId('backup-codes')).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Já guardei' }))
    await waitFor(() => expect(screen.queryByTestId('two-factor-dialog')).not.toBeInTheDocument())

    expect(calls.filter((c) => c.url === '/api/me/2fa/setup').map((c) => c.body)).toEqual([{}, { password: 'correct horse battery' }])
    expect(calls.find((c) => c.url === '/api/me/2fa/enable')?.body).toEqual({ code: '123456' })
    expect(await screen.findByText(/restam 10 códigos de reserva/i)).toBeInTheDocument()
  })

  it('accounts without a password go straight to the QR code', async () => {
    server((url) => {
      if (url === '/api/me/2fa') return json({ enabled: false, backupCodesLeft: 0 })
      if (url === '/api/me/2fa/setup') return json(SETUP)
    })
    const user = userEvent.setup()
    renderCard()
    await user.click(await screen.findByRole('button', { name: 'Ativar' }))
    expect(await screen.findByRole('img', { name: /qr code/i })).toBeInTheDocument()
    expect(screen.queryByLabelText('Senha')).not.toBeInTheDocument()
    expect(calls.filter((c) => c.url === '/api/me/2fa/setup')).toHaveLength(1)
  })

  it('turns it off with a backup code, and shows a wrong code', async () => {
    let tries = 0
    server((url) => {
      if (url === '/api/me/2fa') return json({ enabled: tries < 2, backupCodesLeft: 3 })
      if (url === '/api/me/2fa/disable') {
        tries += 1
        return tries === 1 ? json({ error: 'that code is not right' }, 422) : json({ status: 'ok' })
      }
    })
    const user = userEvent.setup()
    renderCard()
    expect(await screen.findByText(/restam 3 códigos de reserva/i)).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Desativar' }))
    const input = await screen.findByLabelText('Código do app ou de reserva')
    await user.type(input, '000000')
    await user.click(screen.getAllByRole('button', { name: 'Desativar' }).at(-1)!)
    expect(await screen.findByRole('alert')).toHaveTextContent(/não está certo/i)
    await user.type(input, 'ab2c-d3ef')
    await user.click(screen.getAllByRole('button', { name: 'Desativar' }).at(-1)!)
    await waitFor(() => expect(screen.queryByTestId('two-factor-dialog')).not.toBeInTheDocument())
    expect(calls.filter((c) => c.url === '/api/me/2fa/disable').map((c) => c.body)).toEqual([{ code: '000000' }, { code: 'ab2c-d3ef' }])
    expect(await screen.findByRole('button', { name: 'Ativar' })).toBeInTheDocument()
  })
})
