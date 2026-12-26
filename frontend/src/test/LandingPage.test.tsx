import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { AuthProvider } from '@/hooks/useAuth'
import LandingPage from '@/pages/LandingPage'
import ProtectedRoute from '@/components/layout/ProtectedRoute'
import { startResendCooldown } from '@/lib/resendCooldown'

function renderAt(path: string) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  return render(
    <QueryClientProvider client={qc}>
      <MemoryRouter initialEntries={[path]}>
        <AuthProvider>
          <Routes>
            <Route path="/" element={<LandingPage />} />
            <Route path="/app" element={<div>App area</div>} />
          </Routes>
        </AuthProvider>
      </MemoryRouter>
    </QueryClientProvider>,
  )
}

const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } })

/** Signed out; `/api/health` answers with the given sign-in options (or fails when null). */
function mockServer(
  auth: Record<string, unknown> | null,
  extra?: (url: string, init?: RequestInit) => Response | undefined,
) {
  return vi.spyOn(global, 'fetch').mockImplementation(async (input, init) => {
    const url = String(input)
    const custom = extra?.(url, init)
    if (custom) return custom
    if (url === '/api/health') return auth ? json({ status: 'ok', auth }) : new Response(null, { status: 500 })
    return new Response(null, { status: 401 })
  })
}

const INVITE_ONLY = { google: false, password: true, registration: 'invite', bootstrap: false }

describe('LandingPage (signed out)', () => {
  beforeEach(() => {
    mockServer(INVITE_ONLY)
  })

  afterEach(() => {
    vi.restoreAllMocks()
  })

  it('renders the Dissonance brand', async () => {
    renderAt('/')
    expect(await screen.findByRole('heading', { level: 1, name: 'Dissonance' })).toBeInTheDocument()
  })

  it('hides the Google button while the server does not offer it', async () => {
    renderAt('/')
    await screen.findByLabelText(/usuário/i)
    expect(screen.queryByRole('link', { name: /entrar com google/i })).not.toBeInTheDocument()
  })

  it('shows the Google link again when the server switches it on', async () => {
    vi.restoreAllMocks()
    mockServer({ ...INVITE_ONLY, google: true })
    renderAt('/')
    const link = await screen.findByRole('link', { name: /entrar com google/i })
    expect(link.getAttribute('href')).toBe('/auth/google')
  })

  it('has no separate "Entrar" link in the header', async () => {
    renderAt('/')
    await screen.findByLabelText(/usuário/i)
    expect(screen.queryByRole('link', { name: /^entrar$/i })).not.toBeInTheDocument()
  })

  it('shows the invitation-only notice', async () => {
    renderAt('/')
    expect(await screen.findByText(/peça um convite ao administrador/i)).toBeInTheDocument()
  })

  it('shows an error for ?error=unauthorized', async () => {
    renderAt('/?error=unauthorized')
    expect(await screen.findByRole('alert')).toHaveTextContent(/não tem acesso/i)
  })

  it('shows a generic error for other ?error values', async () => {
    renderAt('/?error=server_error')
    expect(await screen.findByRole('alert')).toHaveTextContent(/algo deu errado/i)
  })
})

describe('LandingPage sign-in and sign-up form', () => {
  afterEach(() => {
    vi.restoreAllMocks()
    sessionStorage.clear()
  })

  it('signs in with username and password', async () => {
    const calls: { url: string; body: unknown }[] = []
    mockServer(INVITE_ONLY, (url, init) => {
      if (url === '/auth/password/login') {
        calls.push({ url, body: JSON.parse(String(init?.body)) })
        return json({ token: 't', userId: '1' })
      }
    })
    const user = userEvent.setup()
    renderAt('/')
    await user.type(await screen.findByLabelText(/usuário/i), ' Ana ')
    await user.type(screen.getByLabelText(/senha/i), 'correct horse battery')
    await user.click(screen.getByRole('button', { name: /^entrar$/i }))
    await waitFor(() => expect(calls).toHaveLength(1))
    expect(calls[0].body).toEqual({ username: 'Ana', password: 'correct horse battery' })
  })

  it('accepts an e-mail address in the sign-in field', async () => {
    const calls: { body: unknown }[] = []
    mockServer(INVITE_ONLY, (url, init) => {
      if (url === '/auth/password/login') {
        calls.push({ body: JSON.parse(String(init?.body)) })
        return json({ token: 't', userId: '1' })
      }
    })
    const user = userEvent.setup()
    renderAt('/')
    await user.type(await screen.findByLabelText(/usuário ou e-mail/i), 'ana@example.com')
    await user.type(screen.getByLabelText(/senha/i), 'correct horse battery')
    await user.click(screen.getByRole('button', { name: /^entrar$/i }))
    await waitFor(() => expect(calls).toHaveLength(1))
    expect(calls[0].body).toEqual({ username: 'ana@example.com', password: 'correct horse battery' })
  })

  it('tells an old Google user that a link was sent when sign-in with an e-mail fails', async () => {
    mockServer(INVITE_ONLY, (url) => {
      if (url === '/auth/password/login') return json({ error: 'wrong username or password' }, 401)
    })
    const user = userEvent.setup()
    renderAt('/')
    await user.type(await screen.findByLabelText(/usuário ou e-mail/i), 'maria@gmail.com')
    await user.type(screen.getByLabelText(/senha/i), 'x')
    await user.click(screen.getByRole('button', { name: /^entrar$/i }))
    expect(await screen.findByText(/usuário ou senha incorretos/i)).toBeInTheDocument()
    expect(screen.getByText(/entrava com o google/i)).toBeInTheDocument()
    expect(screen.getByRole('button', { name: /esqueci minha senha/i })).toBeInTheDocument()
  })

  it('does not suggest the Google link when a username (not an e-mail) was wrong', async () => {
    mockServer(INVITE_ONLY, (url) => {
      if (url === '/auth/password/login') return json({ error: 'wrong username or password' }, 401)
    })
    const user = userEvent.setup()
    renderAt('/')
    await user.type(await screen.findByLabelText(/usuário ou e-mail/i), 'ana')
    await user.type(screen.getByLabelText(/senha/i), 'x')
    await user.click(screen.getByRole('button', { name: /^entrar$/i }))
    await screen.findByText(/usuário ou senha incorretos/i)
    expect(screen.queryByText(/entrava com o google/i)).not.toBeInTheDocument()
  })

  it('asks for a recovery link and shows the same message for any address', async () => {
    const calls: unknown[] = []
    mockServer(INVITE_ONLY, (url, init) => {
      if (url === '/auth/password/forgot') {
        calls.push(JSON.parse(String(init?.body)))
        return json({ status: 'ok' })
      }
    })
    const user = userEvent.setup()
    renderAt('/')
    await user.click(await screen.findByRole('button', { name: /esqueci minha senha/i }))
    await user.type(screen.getByLabelText(/^e-mail$/i), ' maria@gmail.com ')
    await user.click(screen.getByRole('button', { name: /enviar link/i }))
    expect(await screen.findByRole('status')).toHaveTextContent(/se existir uma conta com esse e-mail/i)
    expect(calls).toEqual([{ email: 'maria@gmail.com' }])
  })

  it('locks "Enviar link" with a countdown after a send, and does not send twice', async () => {
    const calls: unknown[] = []
    mockServer(INVITE_ONLY, (url, init) => {
      if (url === '/auth/password/forgot') {
        calls.push(JSON.parse(String(init?.body)))
        return json({ status: 'ok', retryAfter: 60 })
      }
    })
    const user = userEvent.setup()
    renderAt('/')
    await user.click(await screen.findByRole('button', { name: /esqueci minha senha/i }))
    await user.type(screen.getByLabelText(/^e-mail$/i), 'maria@gmail.com')
    await user.click(screen.getByRole('button', { name: /enviar link/i }))
    const locked = await screen.findByRole('button', { name: /enviar novamente em \d+ s/i })
    expect(locked).toBeDisabled()
    fireEvent.submit(locked.closest('form')!)
    await new Promise((r) => setTimeout(r, 50))
    expect(calls).toHaveLength(1)
  })

  it('keeps the wait after a refresh, and a different address is not locked', async () => {
    startResendCooldown('maria@gmail.com')
    mockServer(INVITE_ONLY)
    const user = userEvent.setup()
    renderAt('/?forgot=1')
    const email = await screen.findByLabelText(/^e-mail$/i)
    await user.type(email, 'maria@gmail.com')
    expect(screen.getByRole('button', { name: /enviar novamente em \d+ s/i })).toBeDisabled()
    await user.clear(email)
    await user.type(email, 'outro@gmail.com')
    expect(screen.getByRole('button', { name: /^enviar link$/i })).toBeEnabled()
  })

  it('shows the wait the server asks for when it answers 429', async () => {
    mockServer(INVITE_ONLY, (url) => {
      if (url === '/auth/password/forgot') return json({ error: 'wait a moment', retryAfter: 42 }, 429)
    })
    const user = userEvent.setup()
    renderAt('/?forgot=1')
    await user.type(await screen.findByLabelText(/^e-mail$/i), 'maria@gmail.com')
    await user.click(screen.getByRole('button', { name: /enviar link/i }))
    expect(await screen.findByRole('button', { name: /enviar novamente em (4[12]|3\d) s/i })).toBeDisabled()
    expect(screen.queryByRole('status')).not.toBeInTheDocument()
  })

  it('masks the invite code as XXXX-XXXX-XXXX while typing and pasting', async () => {
    mockServer(INVITE_ONLY)
    const user = userEvent.setup()
    renderAt('/')
    await user.click(await screen.findByRole('tab', { name: /criar conta/i }))
    const code = screen.getByLabelText(/código de convite/i)
    await user.type(code, 'k7qhm3')
    expect(code).toHaveValue('K7QH-M3')
    await user.clear(code)
    await user.click(code)
    await user.paste('k7qh m3xp-9twd zzz')
    expect(code).toHaveValue('K7QH-M3XP-9TWD')
  })
  describe('new-device code', () => {
    async function signInOnNewDevice(
      verify: (init?: RequestInit) => Response,
    ): Promise<{ user: ReturnType<typeof userEvent.setup>; verifyCalls: unknown[] }> {
      const verifyCalls: unknown[] = []
      mockServer(INVITE_ONLY, (url, init) => {
        if (url === '/auth/password/login') return json({ verification: 'code' }, 202)
        if (url === '/auth/password/login/verify') {
          verifyCalls.push(JSON.parse(String(init?.body)))
          return verify(init)
        }
      })
      const user = userEvent.setup()
      renderAt('/')
      await user.type(await screen.findByLabelText(/usuário/i), 'ana')
      await user.type(screen.getByLabelText(/senha/i), 'correct horse battery')
      await user.click(screen.getByRole('button', { name: /^entrar$/i }))
      return { user, verifyCalls }
    }

    it('asks for the e-mailed code after a 202, and does not treat it as signed in', async () => {
      await signInOnNewDevice(() => json({ userId: '1' }))
      expect(await screen.findByText(/confirme que é você/i)).toBeInTheDocument()
      const input = screen.getByLabelText(/código de acesso/i)
      expect(input).toHaveAttribute('autocomplete', 'one-time-code')
      expect(input).toHaveAttribute('inputmode', 'numeric')
      expect(screen.getByRole('button', { name: /confirmar e entrar/i })).toBeDisabled()
      expect(screen.queryByLabelText(/senha/i)).not.toBeInTheDocument()
      expect(screen.queryByRole('tab')).not.toBeInTheDocument()
    })

    it('keeps only digits, at most 6, and sends the code with the cookies', async () => {
      const { user, verifyCalls } = await signInOnNewDevice(() => json({ userId: '1' }))
      const input = await screen.findByLabelText(/código de acesso/i)
      await user.type(input, '49a3 81-79')
      expect(input).toHaveValue('493817')
      await user.click(screen.getByRole('button', { name: /confirmar e entrar/i }))
      await waitFor(() => expect(verifyCalls).toEqual([{ code: '493817' }]))
      const call = vi.mocked(fetch).mock.calls.find(([u]) => String(u) === '/auth/password/login/verify')
      expect(call?.[1]?.credentials).toBe('include')
    })

    it('shows a wrong code, keeps the step, and clears the field', async () => {
      const { user } = await signInOnNewDevice(() => json({ error: 'that code is not right' }, 401))
      const input = await screen.findByLabelText(/código de acesso/i)
      await user.type(input, '111111')
      await user.click(screen.getByRole('button', { name: /confirmar e entrar/i }))
      expect(await screen.findByRole('alert')).toHaveTextContent(/esse código não está certo/i)
      expect(screen.getByLabelText(/código de acesso/i)).toHaveValue('')
    })

    it('goes back to the password when the step expired (410)', async () => {
      const { user } = await signInOnNewDevice(() =>
        json({ error: 'that code has expired — sign in again to get a new one' }, 410),
      )
      await user.type(await screen.findByLabelText(/código de acesso/i), '111111')
      await user.click(screen.getByRole('button', { name: /confirmar e entrar/i }))
      expect(await screen.findByRole('alert')).toHaveTextContent(/esse código expirou/i)
      expect(screen.getByLabelText(/senha/i)).toHaveValue('')
      expect(screen.queryByLabelText(/código de acesso/i)).not.toBeInTheDocument()
    })

    it('lets the person go back from the code step', async () => {
      const { user } = await signInOnNewDevice(() => json({ userId: '1' }))
      await user.click(await screen.findByRole('button', { name: /voltar e entrar de novo/i }))
      expect(screen.getByLabelText(/senha/i)).toBeInTheDocument()
      expect(screen.getByRole('button', { name: /^entrar$/i })).toBeInTheDocument()
    })

    it('says the code could not be sent when the server cannot mail it', async () => {
      mockServer(INVITE_ONLY, (url) => {
        if (url === '/auth/password/login')
          return json({ error: 'could not send the sign-in code — try again in a moment' }, 503)
      })
      const user = userEvent.setup()
      renderAt('/')
      await user.type(await screen.findByLabelText(/usuário/i), 'ana')
      await user.type(screen.getByLabelText(/senha/i), 'x')
      await user.click(screen.getByRole('button', { name: /^entrar$/i }))
      expect(await screen.findByRole('alert')).toHaveTextContent(/não foi possível enviar o código/i)
      expect(screen.queryByLabelText(/código de acesso/i)).not.toBeInTheDocument()
    })
  })

  describe('two-factor code', () => {
    async function signInWithTwoFactor() {
      const verifyCalls: unknown[] = []
      mockServer(INVITE_ONLY, (url, init) => {
        if (url === '/auth/password/login') return json({ verification: 'totp' }, 202)
        if (url === '/auth/password/login/verify') {
          verifyCalls.push(JSON.parse(String(init?.body)))
          return json({ userId: '1' })
        }
      })
      const user = userEvent.setup()
      renderAt('/')
      await user.type(await screen.findByLabelText(/usuário/i), 'ana')
      await user.type(screen.getByLabelText(/senha/i), 'correct horse battery')
      await user.click(screen.getByRole('button', { name: /^entrar$/i }))
      return { user, verifyCalls }
    }

    it('says plainly to open the authenticator app, with a picture, and offers the backup code', async () => {
      await signInWithTwoFactor()
      expect(await screen.findByRole('heading', { name: /abra seu app autenticador/i })).toBeInTheDocument()
      expect(screen.getByText(/muda a cada 30 segundos/i)).toBeInTheDocument()
      expect(screen.getByText(/google authenticator/i)).toBeInTheDocument()
      expect(document.querySelector('svg[aria-hidden="true"]')).not.toBeNull()
      expect(screen.getByLabelText(/código de acesso/i)).toHaveAttribute('inputmode', 'numeric')
      expect(screen.getByRole('button', { name: /sem o celular\? use um código de reserva/i })).toBeInTheDocument()
    })

    it('takes only six digits in the code boxes', async () => {
      const { user, verifyCalls } = await signInWithTwoFactor()
      const input = await screen.findByLabelText(/código de acesso/i)
      await user.type(input, '48a2 91-57')
      expect(input).toHaveValue('482915')
      await user.click(screen.getByRole('button', { name: /confirmar e entrar/i }))
      await waitFor(() => expect(verifyCalls).toEqual([{ code: '482915' }]))
    })

    it('takes a backup code once the person says they have no phone', async () => {
      const { user, verifyCalls } = await signInWithTwoFactor()
      await user.click(await screen.findByRole('button', { name: /sem o celular/i }))
      expect(screen.getByRole('heading', { name: /use um código de reserva/i })).toBeInTheDocument()
      const input = screen.getByLabelText(/^código de reserva$/i)
      expect(input).toHaveAttribute('inputmode', 'text')
      await user.type(input, 'AB2C-D3EF')
      expect(input).toHaveValue('ab2c-d3ef')
      await user.click(screen.getByRole('button', { name: /confirmar e entrar/i }))
      await waitFor(() => expect(verifyCalls).toEqual([{ code: 'ab2c-d3ef' }]))
    })

    it('goes back to the app code from the backup code, with a clean field', async () => {
      const { user } = await signInWithTwoFactor()
      await user.click(await screen.findByRole('button', { name: /sem o celular/i }))
      await user.type(screen.getByLabelText(/^código de reserva$/i), 'ab2c')
      await user.click(screen.getByRole('button', { name: /usar o app autenticador/i }))
      expect(screen.getByLabelText(/código de acesso/i)).toHaveValue('')
      expect(screen.getByRole('heading', { name: /abra seu app autenticador/i })).toBeInTheDocument()
    })

    it('does not offer a backup code for the e-mailed code', async () => {
      mockServer(INVITE_ONLY, (url) => {
        if (url === '/auth/password/login') return json({ verification: 'code' }, 202)
      })
      const user = userEvent.setup()
      renderAt('/')
      await user.type(await screen.findByLabelText(/usuário/i), 'ana')
      await user.type(screen.getByLabelText(/senha/i), 'x')
      await user.click(screen.getByRole('button', { name: /^entrar$/i }))
      expect(await screen.findByText(/confirme que é você/i)).toBeInTheDocument()
      expect(screen.queryByRole('button', { name: /código de reserva/i })).not.toBeInTheDocument()
    })
  })

  it('opens on the recovery view from ?forgot=1', async () => {
    mockServer(INVITE_ONLY)
    renderAt('/?forgot=1')
    expect(await screen.findByRole('button', { name: /enviar link/i })).toBeInTheDocument()
  })

  it('does not submit a sign-up whose passwords differ', async () => {
    mockServer(INVITE_ONLY)
    const user = userEvent.setup()
    renderAt('/?invite=K7QH-M3XP-9TWD')
    await user.type(await screen.findByLabelText(/^usuário$/i), 'ana')
    await user.type(screen.getByLabelText(/^e-mail$/i), 'ana@example.com')
    await user.type(screen.getByLabelText(/^senha$/i), 'correct horse battery')
    await user.type(screen.getByLabelText(/^confirmar senha$/i), 'correct horse batterX')
    expect(screen.getByText(/as senhas não coincidem/i)).toBeInTheDocument()
    expect(screen.getByRole('button', { name: /^criar conta$/i })).toBeDisabled()
  })

  it('shows the translated server error for a wrong password', async () => {
    mockServer(INVITE_ONLY, (url) => {
      if (url === '/auth/password/login') return json({ error: 'wrong username or password' }, 401)
    })
    const user = userEvent.setup()
    renderAt('/')
    await user.type(await screen.findByLabelText(/usuário/i), 'ana')
    await user.type(screen.getByLabelText(/senha/i), 'x')
    await user.click(screen.getByRole('button', { name: /^entrar$/i }))
    expect(await screen.findByRole('alert')).toHaveTextContent(/usuário ou senha incorretos/i)
  })

  it('asks for the invite code on sign-up and sends it with the account', async () => {
    const calls: unknown[] = []
    mockServer(INVITE_ONLY, (url, init) => {
      if (url === '/auth/password/register') {
        calls.push(JSON.parse(String(init?.body)))
        return json({ token: 't', userId: '1' }, 201)
      }
    })
    const user = userEvent.setup()
    renderAt('/')
    await user.click(await screen.findByRole('tab', { name: /criar conta/i }))
    const submit = screen.getByRole('button', { name: /^criar conta$/i })
    await user.type(screen.getByLabelText(/^usuário$/i), 'ana')
    await user.type(screen.getByLabelText(/^e-mail$/i), 'ana@example.com')
    await user.type(screen.getByLabelText(/^senha$/i), 'correct horse battery')
    await user.type(screen.getByLabelText(/^confirmar senha$/i), 'correct horse battery')
    expect(submit).toBeDisabled() // no invite code yet
    await user.type(screen.getByLabelText(/código de convite/i), 'K7QH-M3XP-9TWD')
    await user.click(submit)
    await waitFor(() => expect(calls).toHaveLength(1))
    expect(calls[0]).toEqual({
      username: 'ana',
      email: 'ana@example.com',
      password: 'correct horse battery',
      password_confirmation: 'correct horse battery',
      invite_code: 'K7QH-M3XP-9TWD',
    })
  })

  it('shows the translated error for an invite that was already used', async () => {
    mockServer(INVITE_ONLY, (url) => {
      if (url === '/auth/password/register')
        return json({ error: 'that invite code has expired or was already used' }, 403)
    })
    const user = userEvent.setup()
    renderAt('/')
    await user.click(await screen.findByRole('tab', { name: /criar conta/i }))
    await user.type(screen.getByLabelText(/^usuário$/i), 'ana')
    await user.type(screen.getByLabelText(/^e-mail$/i), 'ana@example.com')
    await user.type(screen.getByLabelText(/^senha$/i), 'correct horse battery')
    await user.type(screen.getByLabelText(/^confirmar senha$/i), 'correct horse battery')
    await user.type(screen.getByLabelText(/código de convite/i), 'AAAA-BBBB-CCCC')
    await user.click(screen.getByRole('button', { name: /^criar conta$/i }))
    expect(await screen.findByRole('alert')).toHaveTextContent(/expirou ou já foi usado/i)
  })

  it('shows per-field hints from a 422', async () => {
    mockServer(INVITE_ONLY, (url) => {
      if (url === '/auth/password/register')
        return json({ error: 'check the highlighted fields', fields: { username: ['has already been taken'] } }, 422)
    })
    const user = userEvent.setup()
    renderAt('/')
    await user.click(await screen.findByRole('tab', { name: /criar conta/i }))
    await user.type(screen.getByLabelText(/^usuário$/i), 'ana')
    await user.type(screen.getByLabelText(/^e-mail$/i), 'ana@example.com')
    await user.type(screen.getByLabelText(/^senha$/i), 'correct horse battery')
    await user.type(screen.getByLabelText(/^confirmar senha$/i), 'correct horse battery')
    await user.type(screen.getByLabelText(/código de convite/i), 'AAAA-BBBB-CCCC')
    await user.click(screen.getByRole('button', { name: /^criar conta$/i }))
    expect(await screen.findByText(/já está em uso/i)).toBeInTheDocument()
  })

  it('opens the sign-up with the code from an ?invite= link', async () => {
    mockServer(INVITE_ONLY)
    renderAt('/?invite=K7QH-M3XP-9TWD')
    expect(await screen.findByLabelText(/código de convite/i)).toHaveValue('K7QH-M3XP-9TWD')
  })

  it('does not ask for a code when the server is open', async () => {
    mockServer({ ...INVITE_ONLY, registration: 'open' })
    const user = userEvent.setup()
    renderAt('/')
    await user.click(await screen.findByRole('tab', { name: /criar conta/i }))
    expect(screen.queryByLabelText(/código de convite/i)).not.toBeInTheDocument()
  })

  it('offers no sign-up when the server is closed', async () => {
    mockServer({ ...INVITE_ONLY, registration: 'closed' })
    renderAt('/')
    await screen.findByLabelText(/usuário/i)
    expect(screen.queryByRole('tab', { name: /criar conta/i })).not.toBeInTheDocument()
  })

  it('does not ask for a code on an empty server (first account becomes admin)', async () => {
    mockServer({ ...INVITE_ONLY, bootstrap: true })
    const user = userEvent.setup()
    renderAt('/')
    await user.click(await screen.findByRole('tab', { name: /criar conta/i }))
    expect(screen.queryByLabelText(/código de convite/i)).not.toBeInTheDocument()
    expect(screen.getByText(/primeira pessoa/i)).toBeInTheDocument()
  })

  it('still shows the sign-in form when /api/health is unreachable', async () => {
    mockServer(null)
    renderAt('/')
    expect(await screen.findByLabelText(/usuário/i)).toBeInTheDocument()
  })

  it('clears typed form fields when switching between sign-up and sign-in tabs', async () => {
    mockServer({ google: false, password: true, registration: 'open', bootstrap: false })
    const user = userEvent.setup()
    renderAt('/')
    await user.click(await screen.findByRole('tab', { name: /criar conta/i }))
    const userField = screen.getByLabelText(/^usuário$/i)
    await user.type(userField, 'ana')
    await user.type(screen.getByLabelText(/^e-mail$/i), 'ana@example.com')
    await user.type(screen.getByLabelText(/^senha$/i), 'secret1234')
    await user.click(screen.getByRole('tab', { name: /entrar/i }))
    const loginUser = screen.getByLabelText(/usuário/i)
    expect(loginUser).toHaveValue('')
    expect(screen.getByLabelText(/senha/i)).toHaveValue('')
  })
})

describe('LandingPage (signed in)', () => {
  afterEach(() => {
    vi.restoreAllMocks()
  })

  it('redirects to /app', async () => {
    vi.spyOn(global, 'fetch').mockImplementation(
      async () =>
        new Response(
          JSON.stringify({
            data: {
              id: '1',
              email: 'user@example.com',
              displayName: 'User',
              avatarUrl: null,
              status: 'online',
              role: 'member',
            },
          }),
          { status: 200, headers: { 'Content-Type': 'application/json' } },
        ),
    )
    renderAt('/')
    await waitFor(() => expect(screen.getByText('App area')).toBeInTheDocument())
  })
})

describe('LandingPage from a chat server invite link', () => {
  afterEach(() => vi.restoreAllMocks())

  const HERE = '/app?redirect=/app/invite/aBc_1234'
  const PREVIEW = { data: { code: 'aBc_1234', serverName: 'Gaming Night', serverIcon: null } }

  /** The routes the page lives in: the landing at /app until there is a session. */
  function renderApp(path = HERE) {
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    render(
      <QueryClientProvider client={qc}>
        <MemoryRouter initialEntries={[path]}>
          <AuthProvider>
            <Routes>
              <Route path="/app" element={<ProtectedRoute guest={<LandingPage />}>App area</ProtectedRoute>} />
              <Route path="/app/servers/:id" element={<ProtectedRoute>In the server</ProtectedRoute>} />
              <Route path="/app/invite/:code" element={<p>Invite page</p>} />
            </Routes>
          </AuthProvider>
        </MemoryRouter>
      </QueryClientProvider>,
    )
  }

  /** Signed in once `path` answers; collects what was sent to it. */
  function mockEntry(auth: Record<string, unknown>, path: string, answer: Record<string, unknown>, status = 200) {
    const sent: Record<string, string>[] = []
    mockServer(auth, (url, init) => {
      if (url === '/api/invites/aBc_1234') return json(PREVIEW)
      if (url === '/api/me' && sent.length > 0 && status < 400) return json({ data: { id: 'u1', role: 'member' } })
      if (url === path) {
        sent.push(JSON.parse(String(init?.body)))
        return json(answer, status)
      }
    })
    return sent
  }

  async function fillSignUp(user: ReturnType<typeof userEvent.setup>) {
    await user.type(screen.getByLabelText(/^usuário/i), 'nova')
    await user.type(screen.getByLabelText(/^e-mail/i), 'nova@example.com')
    await user.type(screen.getByLabelText(/^senha/i), 'correct horse battery')
    await user.type(screen.getByLabelText(/confirme|confirmar|repita/i), 'correct horse battery')
  }

  it('signs up with the link, without asking for a code, and opens the server', async () => {
    const sent = mockEntry({ ...INVITE_ONLY, serverInvites: true }, '/auth/password/register', { userId: 'u1', serverId: 's1' }, 201)
    const user = userEvent.setup()
    renderApp()

    expect(await screen.findByText(/convite para Gaming Night\. Crie uma conta/)).toBeInTheDocument()
    expect(screen.queryByLabelText(/código de convite/i)).not.toBeInTheDocument()
    await fillSignUp(user)
    await user.click(screen.getByRole('button', { name: /^criar conta$/i }))

    expect(await screen.findByText('In the server')).toBeInTheDocument()
    expect(sent[0].invite_code).toBe('aBc_1234')
  })

  it('someone with an account signs in and goes on to the invite', async () => {
    mockEntry({ ...INVITE_ONLY, serverInvites: true }, '/auth/password/login', { userId: 'u1' })
    const user = userEvent.setup()
    renderApp()

    await screen.findByText(/convite para Gaming Night/)
    await user.click(screen.getByRole('tab', { name: /^entrar$/i }))
    await user.type(screen.getByLabelText(/usuário/i), 'ana')
    await user.type(screen.getByLabelText(/senha/i), 'correct horse battery')
    await user.click(screen.getByRole('button', { name: /^entrar$/i }))
    expect(await screen.findByText('Invite page')).toBeInTheDocument()
  })

  it('where the server does not allow it, asks to sign in and still wants an account invite', async () => {
    mockEntry(INVITE_ONLY, '/auth/password/login', { userId: 'u1' })
    const user = userEvent.setup()
    renderApp()

    expect(await screen.findByText(/convite para Gaming Night\. Entre na sua conta/)).toBeInTheDocument()
    expect(screen.getByRole('tab', { name: /^entrar$/i })).toHaveAttribute('aria-selected', 'true')
    await user.click(screen.getByRole('tab', { name: /criar conta/i }))
    expect(screen.getByLabelText(/código de convite/i)).toBeInTheDocument()
  })

  it('a full server says so', async () => {
    mockEntry({ ...INVITE_ONLY, serverInvites: true }, '/auth/password/register', { error: 'plan_limit', limit: 'members', max: 20 }, 403)
    const user = userEvent.setup()
    renderApp()
    await screen.findByText(/convite para Gaming Night/)
    await fillSignUp(user)
    await user.click(screen.getByRole('button', { name: /^criar conta$/i }))
    expect(await screen.findByRole('alert')).toHaveTextContent('20')
  })

  it('takes a pasted invite link in the code field', async () => {
    const sent = mockEntry({ ...INVITE_ONLY, serverInvites: true }, '/auth/password/register', { userId: 'u1', serverId: 's1' }, 201)
    const user = userEvent.setup()
    renderApp('/app')
    await user.click(await screen.findByRole('tab', { name: /criar conta/i }))
    await fillSignUp(user)
    await user.click(screen.getByLabelText(/código de convite/i))
    await user.paste('https://chat.example.com/app/invite/aBc_1234')
    await user.click(screen.getByRole('button', { name: /^criar conta$/i }))
    await waitFor(() => expect(sent).toHaveLength(1))
    expect(sent[0].invite_code).toBe('aBc_1234')
  })
})
