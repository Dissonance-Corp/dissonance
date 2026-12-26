# Transactional e-mails (Resend)

**English** · [Português (Brasil)](pt-BR/email.md)

Everything Dissonance sends by e-mail goes through **a single service**,
[`Dissonance.Mail`](../backend/lib/dissonance/mail.ex). No controller talks to the
provider. The API key exists only in the backend: it doesn't go to the frontend, doesn't appear in
API responses and isn't written to logs.

| Message | When | Subject | Button |
|---|---|---|---|
| `password_setup` | an old Google account, with no local password, tries to sign in with the e-mail | Set up your Dissonance password | Set my password |
| `password_reset` | "Forgot my password" from someone who already has a password | Password reset — Dissonance | Reset my password |
| `invite` | an admin generates an invite and provides an e-mail | You're invited to Dissonance! | Create my account |
| `login_code` | right password, but in a browser the account doesn't know yet | Your Dissonance sign-in code | (none: it carries a 6-digit code) |

Portuguese by default; any language that isn't `pt*` gets the English version.

## Configuration

| Variable | What for |
|---|---|
| `RESEND_API_KEY` | Resend key (`re_...`). **Without it no e-mail goes out** and the rest of the app keeps working. |
| `RESEND_FROM` | sender. Default: `Dissonance <noreply@dissonance.com.br>`. The domain must be verified in Resend. |
| `PUBLIC_URL` | address used in the links (`https://www.dissonance.com.br`). In production it **must be https** (the backend doesn't start otherwise). Falls back to `FRONTEND_URL` if empty. |
| `RESEND_WEBHOOK_SECRET` | webhook secret (`whsec_...`); see below. Optional. |
| `SMTP_HOST`, `SMTP_PORT`, `SMTP_TLS`, `SMTP_USERNAME`, `SMTP_PASSWORD` | alternative **for development only** (Mailpit). Ignored if `RESEND_API_KEY` exists. |

Empty variables count as "not set" (`compose.yaml` passes the missing ones as `""`).

The transport is chosen in [`config/runtime.exs`](../backend/config/runtime.exs): Resend →
SMTP → none (`Dissonance.Mailer.NoDelivery`, which logs "not sent" with no content).

### Production

1. In Resend, the `dissonance.com.br` domain is already verified (SPF/DKIM/DMARC).
2. Resend → **API Keys** → create a key with the **Sending access** permission, restricted to the domain.
3. On the server, set `RESEND_API_KEY`, `RESEND_FROM`, `PUBLIC_URL`. Restart the backend.
4. (Optional) set up the webhook below.

The key lives **only** in the server's environment (the `.env` that is in `.gitignore`, or the secrets manager).

### Local development

Without a key nothing is sent. To see the e-mails, start a [Mailpit](https://mailpit.axllent.org/)
and point SMTP at it:

```env
SMTP_HOST=localhost
SMTP_PORT=1025
SMTP_TLS=none
PUBLIC_URL=http://localhost:5173
```

The Mailpit interface (port 8025) shows each message. To test Resend for real
in development, use a real key and a recipient of your own (or `delivered@resend.dev`,
Resend's own test address).

## Accepted is not delivered

`Dissonance.Mail.deliver/3` returns:

* `{:ok, %{id: id}}` — Resend **accepted** the message (`id` is its identifier). It doesn't mean it arrived.
* `{:error, reason}` — Resend refused it or couldn't be reached; nothing was sent.

| `reason` | Means | Attempts |
|---|---|---|
| `:not_configured` | no `RESEND_API_KEY`/SMTP | 1 |
| `:invalid_api_key` | invalid/revoked key | 1 |
| `:domain_not_verified` | sender domain not verified | 1 |
| `:invalid_sender` / `:invalid_recipient` | invalid address | 1 |
| `:quota_exceeded` | daily/monthly quota used up | 1 |
| `:rate_limited` | Resend request limit (429) | up to 3 |
| `:unavailable` | network failure, timeout or 5xx | up to 3 |
| `:rejected` | any other refusal | 1 |

The attempts reuse the **same `Idempotency-Key`**: a retry never produces a second e-mail.

The actual delivery (or the *bounce*) arrives later, by webhook, and is stored in `mail_deliveries`
(`accepted` → `sent` → `delivered`, or `delayed` / `bounced` / `failed` / `complained`).
The table keeps the provider's id, the kind and the user — **never the recipient's address**.

### A failed send doesn't leave half-done state

* **Password:** if the provider refuses the e-mail, the newly created token is deleted. Nobody received the
  link, the password doesn't change and the person can ask again (the resend window only counts e-mail that went out).
* **Invite:** the invite is created either way and **nothing consumes it**: sending the e-mail doesn't
  use up the code. The response carries `data.mail` (`accepted` or `failed` + reason) and the admin
  can copy the code and send it some other way.
* **Sign-up:** no account is created by e-mail; only `/auth/password/register` itself creates one.

## Webhook

`POST /api/webhooks/resend` — events `email.sent`, `email.delivered`,
`email.delivery_delayed`, `email.bounced`, `email.failed` and `email.complained`
(opens and clicks are ignored).

Set it up in Resend → **Webhooks** → *Add Webhook*, URL
`https://www.dissonance.com.br/api/webhooks/resend`, and copy the *Signing Secret* into
`RESEND_WEBHOOK_SECRET`.

Authenticity is verified **before anything else** (Resend uses Svix):

* signature = HMAC-SHA256 of `"{svix-id}.{svix-timestamp}.{raw body}"`, with the key
  decoded from `whsec_...`, compared in constant time;
* any one of the signatures in the header is accepted (secret rotation);
* a timestamp more than 5 minutes old is rejected (replay);
* with no secret configured it answers **503** and accepts nothing.

The status only moves forward: a late or repeated event doesn't undo a later one. From the *bounce* only
the category is kept (`Permanent`, ...), never the provider's text (which may quote the address).

Useful queries:

```sql
select status, count(*) from mail_deliveries group by status;
select kind, status, detail, updated_at from mail_deliveries where status in ('bounced','failed','complained') order by updated_at desc;
```

## Web and Electron

The e-mail always goes out from the backend. The links point to `PUBLIC_URL`, so they open in any
browser, with or without the app installed:

* password: `PUBLIC_URL/app/reset-password#token=...` (the token goes in the fragment: it doesn't reach the logs);
  the page offers "Open the Dissonance app" (`dissonance://open`, with no token);
* invite: `PUBLIC_URL/app/?invite=CODE` opens sign-up with the code filled in.

## Code on a new device

When the password is right but the browser is not a trusted device of the account,
`POST /auth/password/login` answers `202 {verification: "code"}` and sends the `login_code` to the
account's e-mail; **no session is opened**. `POST /auth/password/login/verify {code}` completes
the login and marks the browser as trusted for 30 days (renewed on each use).

* the code has 6 digits, is valid for 10 minutes, works once and is stored only as a hash;
* each step accepts 5 attempts; after that the password has to be entered again;
* the browser keeps two HttpOnly cookies (`path=/auth`): `_dissonance_device` (trust,
  30 days) and `_dissonance_login` (pending step, 10 minutes). The code is only valid together with the cookie
  of the browser that asked for it;
* someone who creates the account in the browser starts out trusted; resetting the password forgets all devices;
* it is **not asked** of accounts with no e-mail, nor when the server has no e-mail configured (everyone
  would be locked out), nor of the native apps (Rust and Android: requests with no `Origin`). They
  sign in as before until they are adapted;
* if sending fails, the login answers 503 and nothing is left pending.

Tables: `trusted_devices` and `login_challenges` (migration `…055`).

## Changing a template

The texts and the layout live in [`Dissonance.Mail.Template`](../backend/lib/dissonance/mail/template.ex):
a single layout (dark card, `#7667F5` accent, single-column table with inline styles and
`max-width:520px`, which Gmail/Outlook/Apple Mail understand and which adapts to phones) and one block of
texts per kind and language. Everything that comes from outside is escaped. There is always a plain-text version.
The tests (`test/dissonance/mail_test.exs`) lock down subjects, buttons and the escaping.
