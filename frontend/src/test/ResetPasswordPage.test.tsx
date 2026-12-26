import { describe, it, expect, vi, afterEach, beforeEach } from 'vitest'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MemoryRouter } from 'react-router-dom'
import ResetPasswordPage from '@/pages/ResetPasswordPage'

const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } })

type Call = { url: string; body: Record<string, unknown> }
let calls: Call[]

/** `check` answers /reset/check, `reset` answers /reset. */
function mockServer(check: () => Response, reset: () => Response = () => json({ status: 'ok' })) {
  calls = []
  return vi.spyOn(global, 'fetch').mockImplementation(async (input, init) => {
    const url = String(input)
    calls.push({ url, body: init?.body ? JSON.parse(String(init.body)) : {} })
    if (url === '/auth/password/reset/check') return check()
    if (url === '/auth/password/reset') return reset()
    return new Response(null, { status: 404 })
  })
}

function renderPage(hash: string) {
  window.history.replaceState(null, '', `/app/reset-password${hash}`)
  return render(
    <MemoryRouter>
      <ResetPasswordPage />
    </MemoryRouter>,
  )
}

describe('ResetPasswordPage', () => {
  beforeEach(() => {
    window.history.replaceState(null, '', '/')
  })
  afterEach(() => {
    vi.restoreAllMocks()
  })

  it('without a token in the link it is invalid and asks nothing of the server', async () => {
    mockServer(() => json({}, 410))
    renderPage('')
    expect(await screen.findByRole('alert')).toHaveTextContent(/inválido|já foi usado|expirou/i)
    expect(calls).toHaveLength(0)
  })

  it('checks the token without consuming it, then shows the form', async () => {
    mockServer(() => json({ valid: true, purpose: 'setup' }))
    renderPage('#token=abc123')
    // The title already shows while the link is being checked ("Verificando o link…"): wait
    // for the form's own text, which only comes once the check answered.
    expect(await screen.findByText(/seus amigos, mensagens e servidores continuam os mesmos/i)).toBeInTheDocument()
    expect(screen.getByText(/defina sua senha/i, { selector: 'h1' })).toBeInTheDocument()
    expect(calls).toEqual([{ url: '/auth/password/reset/check', body: { token: 'abc123' } }])
  })

  it('wipes the token from the address bar once it has been read', async () => {
    mockServer(() => json({ valid: true, purpose: 'setup' }))
    renderPage('#token=secret-value')
    await screen.findByLabelText(/^nova senha$/i)
    expect(window.location.hash).toBe('')
    expect(window.location.href).not.toContain('secret-value')
  })

  it('shows the reset wording for a password account', async () => {
    mockServer(() => json({ valid: true, purpose: 'reset' }))
    renderPage('#token=abc')
    expect(await screen.findByRole('heading', { name: /redefinir senha/i })).toBeInTheDocument()
  })

  it('shows invalid/expired and offers a new link', async () => {
    mockServer(() => json({ error: 'this link is invalid or has expired' }, 410))
    renderPage('#token=old')
    expect(await screen.findByRole('heading', { name: /link inválido ou expirado/i })).toBeInTheDocument()
    expect(screen.getByRole('link', { name: /pedir um novo link/i })).toHaveAttribute('href', '/app?forgot=1')
    expect(screen.queryByLabelText(/^nova senha$/i)).not.toBeInTheDocument()
  })

  it('does not send a password whose confirmation differs', async () => {
    mockServer(() => json({ valid: true, purpose: 'setup' }))
    const user = userEvent.setup()
    renderPage('#token=abc')
    await user.type(await screen.findByLabelText(/^nova senha$/i), 'a long enough passphrase')
    await user.type(screen.getByLabelText(/^confirmar nova senha$/i), 'a long enough passphrasX')
    expect(screen.getByText(/as senhas não coincidem/i)).toBeInTheDocument()
    expect(screen.getByRole('button', { name: /salvar senha/i })).toBeDisabled()
    expect(calls.filter((c) => c.url === '/auth/password/reset')).toHaveLength(0)
  })

  it('sets the password, then points to sign-in and to the desktop app (no token in either)', async () => {
    mockServer(() => json({ valid: true, purpose: 'setup' }))
    const user = userEvent.setup()
    renderPage('#token=abc123')
    await user.type(await screen.findByLabelText(/^nova senha$/i), 'a long enough passphrase')
    await user.type(screen.getByLabelText(/^confirmar nova senha$/i), 'a long enough passphrase')
    await user.click(screen.getByRole('button', { name: /salvar senha/i }))

    expect(await screen.findByRole('heading', { name: /senha definida/i })).toBeInTheDocument()
    expect(calls.at(-1)).toEqual({
      url: '/auth/password/reset',
      body: {
        token: 'abc123',
        password: 'a long enough passphrase',
        password_confirmation: 'a long enough passphrase',
      },
    })
    expect(screen.getByRole('link', { name: /ir para entrar/i })).toHaveAttribute('href', '/app')
    const open = screen.getByRole('link', { name: /abrir o app do dissonance/i })
    expect(open).toHaveAttribute('href', 'dissonance://open')
    expect(open.getAttribute('href')).not.toContain('abc123')
  })

  it('keeps the form and shows the server hint when the password is rejected', async () => {
    mockServer(
      () => json({ valid: true, purpose: 'setup' }),
      () =>
        json(
          { error: 'check the highlighted fields', fields: { password: ['should be at least 10 character(s)'] } },
          422,
        ),
    )
    const user = userEvent.setup()
    renderPage('#token=abc')
    await user.type(await screen.findByLabelText(/^nova senha$/i), 'short')
    await user.type(screen.getByLabelText(/^confirmar nova senha$/i), 'short')
    await user.click(screen.getByRole('button', { name: /salvar senha/i }))
    expect(await screen.findByRole('alert')).toHaveTextContent(/confira os campos/i)
    expect(screen.getByLabelText(/^nova senha$/i)).toBeInTheDocument()
  })

  it('turns into "invalid" if the link was used between the check and the submit', async () => {
    mockServer(
      () => json({ valid: true, purpose: 'setup' }),
      () => json({ error: 'this link is invalid or has expired' }, 410),
    )
    const user = userEvent.setup()
    renderPage('#token=abc')
    await user.type(await screen.findByLabelText(/^nova senha$/i), 'a long enough passphrase')
    await user.type(screen.getByLabelText(/^confirmar nova senha$/i), 'a long enough passphrase')
    await user.click(screen.getByRole('button', { name: /salvar senha/i }))
    await waitFor(() => expect(screen.getByRole('heading', { name: /link inválido ou expirado/i })).toBeInTheDocument())
  })
})
