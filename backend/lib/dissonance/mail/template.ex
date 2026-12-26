defmodule Dissonance.Mail.Template do
  @moduledoc """
  Every transactional e-mail the app sends: one shared layout (dark card, violet
  accent, the same brand as the app) and one text set per message kind.

  Kinds:

    * `:password_setup` -- an account that came from Google and has no password yet;
    * `:password_reset` -- the usual "forgot my password";
    * `:invite` -- an admin invites someone to create an account;
    * `:login_code` -- the code that lets a new device finish signing in (no link, no button).
    * `:two_factor_reset` -- an admin turned two-factor sign-in off (no link, no button).
    * `:billing_payment_failed`, `:billing_trial_ending`, `:billing_back_to_free` -- about
      the hosting plan of a server (`Dissonance.Billing.Notices`); the button opens it.

  Texts exist in Portuguese (default) and English; any other language gets English.
  The layout is a single-column table with inline styles (what Gmail, Outlook and
  Apple Mail agree on) and `max-width`, so it scales down to a phone screen. A
  plain-text alternative is always sent too.

  `build/2` only builds the message; sending goes through `Dissonance.Mail`.
  """
  import Swoosh.Email

  @brand "#7667F5"

  @billing_kinds [
    :billing_payment_failed,
    :billing_trial_ending,
    :billing_back_to_free,
    :billing_supporter_ended,
    :billing_seats_kept
  ]
  @kinds [:password_setup, :password_reset, :invite, :login_code, :two_factor_reset] ++ @billing_kinds

  @doc """
  Builds the `%Swoosh.Email{}` for `kind`. `assigns`:

    * `:to` -- `{name, address}` (required)
    * `:link` -- the URL behind the button (every kind but `:login_code`)
    * `:lang` -- the person's language tag, e.g. `"pt-BR"`
    * `:name` -- how to greet them (password kinds and `:login_code`)
    * `:minutes` -- how long the link / code lives (password kinds and `:login_code`)
    * `:code` -- the invite code, or the sign-in code of `:login_code`
    * `:inviter`, `:expires_at` -- the invite
    * `:server`, `:ends_at` -- the server's name and the end of its trial (billing kinds)
    * `:seats`, `:person` -- how many seats, and who pays or paid them (supporters)
  """
  def build(kind, %{to: to} = assigns) when kind in @kinds do
    # A sign-in code has no button: a link given by mistake is not rendered.
    link = if kind in [:login_code, :two_factor_reset], do: nil, else: assigns[:link]
    lang = locale(assigns[:lang])
    t = texts(lang, kind)
    parts = parts(lang, kind, t, assigns)

    new()
    |> to(to)
    |> from(Dissonance.Mailer.from())
    |> subject(t.subject)
    |> html_body(html(t, parts, link))
    |> text_body(text(t, parts, link))
  end

  def kinds, do: @kinds

  @doc "`:pt` for Portuguese or no preference, `:en` for everything else."
  def locale(nil), do: :pt
  def locale("pt" <> _), do: :pt
  def locale(_), do: :en

  # -- what varies per kind --------------------------------------------------------

  # `hello`, `lines` (paragraphs above the button), `code` (shown in a box, or nil) and
  # `notes` (small print under the link).
  defp parts(lang, kind, t, a) when kind in [:password_setup, :password_reset] do
    name = a[:name] || ""
    minutes = a[:minutes] || 60

    %{
      hello: fill(t.hello, name: name),
      lines: [t.body],
      code: nil,
      notes: [fill(t.valid, minutes: minutes), t.ignore],
      lang: lang
    }
  end

  defp parts(lang, :login_code, t, a) do
    %{
      hello: fill(t.hello, name: a[:name] || ""),
      lines: [t.body],
      code: a[:code],
      notes: [fill(t.valid, minutes: a[:minutes] || 10), t.ignore],
      lang: lang
    }
  end

  defp parts(lang, :two_factor_reset, t, a) do
    %{
      hello: fill(t.hello, name: a[:name] || ""),
      lines: [t.body],
      code: nil,
      notes: [t.ignore],
      lang: lang
    }
  end

  defp parts(lang, kind, t, a) when kind in @billing_kinds do
    %{
      hello: fill(t.hello, name: a[:name] || ""),
      lines: [
        fill(t.body,
          server: a[:server] || "",
          date: day(lang, a[:ends_at]),
          seats: to_string(a[:seats] || 0),
          # Someone whose account is gone has no name to give.
          person: a[:person] || Map.get(t, :someone, "")
        )
      ],
      code: nil,
      notes: [t.note],
      lang: lang
    }
  end

  defp parts(lang, :invite, t, a) do
    inviter = a[:inviter]

    %{
      hello: t.hello,
      lines: [if(inviter, do: fill(t.body_by, inviter: inviter), else: t.body), t.code_label],
      code: a[:code],
      notes: Enum.reject([invite_validity(lang, t, a[:expires_at]), t.ignore], &is_nil/1),
      lang: lang
    }
  end

  defp invite_validity(_lang, _t, nil), do: nil

  defp invite_validity(lang, t, %DateTime{} = at) do
    date =
      case lang do
        :pt -> Calendar.strftime(at, "%d/%m/%Y")
        :en -> Calendar.strftime(at, "%Y-%m-%d")
      end

    fill(t.valid, date: date)
  end

  defp day(:pt, %DateTime{} = at), do: Calendar.strftime(at, "%d/%m/%Y")
  defp day(:en, %DateTime{} = at), do: Calendar.strftime(at, "%Y-%m-%d")
  defp day(_lang, _), do: ""

  defp fill(text, vars) do
    Enum.reduce(vars, text, fn {k, v}, acc -> String.replace(acc, "%{#{k}}", to_string(v)) end)
  end

  # -- texts -----------------------------------------------------------------------

  defp texts(:pt, :password_setup) do
    %{
      subject: "Configure sua senha no Dissonance",
      preheader: "Um passo para continuar usando a sua conta do Dissonance.",
      title: "Configure sua senha",
      hello: "Olá, %{name}!",
      body:
        "Você pode configurar uma senha para continuar acessando a sua conta. O Dissonance agora entra com e-mail e senha, e tudo continua exatamente igual: amigos, mensagens e servidores.",
      button: "Configurar minha senha",
      valid: "Este link vale por %{minutes} minutos e só pode ser usado uma vez.",
      ignore: "Se você não pediu isso, ignore este e-mail: nada será alterado e a sua conta continua protegida."
    }
    |> Map.merge(common(:pt))
  end

  defp texts(:pt, :password_reset) do
    %{
      subject: "Redefinição de senha — Dissonance",
      preheader: "Use o link para escolher uma nova senha.",
      title: "Redefina sua senha",
      hello: "Olá, %{name}!",
      body: "Recebemos um pedido para redefinir a senha da sua conta no Dissonance.",
      button: "Redefinir minha senha",
      valid: "Este link vale por %{minutes} minutos e só pode ser usado uma vez.",
      ignore: "Se você não pediu isso, ignore este e-mail: sua senha atual continua valendo."
    }
    |> Map.merge(common(:pt))
  end

  defp texts(:pt, :invite) do
    %{
      subject: "Você foi convidado para o Dissonance!",
      preheader: "Crie a sua conta no Dissonance.",
      title: "Você foi convidado!",
      hello: "Olá!",
      body: "Você recebeu um convite para criar uma conta no Dissonance.",
      body_by: "%{inviter} convidou você para criar uma conta no Dissonance.",
      code_label: "Seu código de convite:",
      button: "Criar minha conta",
      valid: "Este convite é válido até %{date} (UTC).",
      ignore: "Se você não esperava este convite, pode ignorar este e-mail."
    }
    |> Map.merge(common(:pt))
  end

  defp texts(:pt, :login_code) do
    %{
      subject: "Seu código de acesso ao Dissonance",
      preheader: "Use o código para entrar em um novo dispositivo.",
      title: "Novo acesso à sua conta",
      hello: "Olá, %{name}!",
      body:
        "Alguém digitou a senha da sua conta em um dispositivo que ainda não conhecemos. Se foi você, digite este código na tela de entrada:",
      valid: "Este código vale por %{minutes} minutos e só pode ser usado uma vez.",
      ignore: "Se não foi você, não passe este código a ninguém e troque a sua senha."
    }
    |> Map.merge(common(:pt))
  end

  defp texts(:pt, :two_factor_reset) do
    %{
      subject: "O login em dois fatores da sua conta foi desligado",
      preheader: "Um administrador desligou o login em dois fatores.",
      title: "Login em dois fatores desligado",
      hello: "Olá, %{name}!",
      body:
        "Um administrador do Dissonance desligou o login em dois fatores da sua conta, porque foi pedido que o app autenticador e os códigos de reserva tinham sido perdidos. Agora basta a senha para entrar. Você pode ligar de novo em Configurações › Minha conta.",
      ignore: "Se você não pediu isso, troque a sua senha agora e fale com a equipe do Dissonance."
    }
    |> Map.merge(common(:pt))
  end

  defp texts(:en, :two_factor_reset) do
    %{
      subject: "Two-factor sign-in was turned off on your account",
      preheader: "An administrator turned off two-factor sign-in.",
      title: "Two-factor sign-in turned off",
      hello: "Hi %{name}!",
      body:
        "A Dissonance administrator turned off two-factor sign-in on your account, after being told the authenticator app and the backup codes were lost. Your password alone signs you in now. You can turn it on again in Settings › My Account.",
      ignore: "If you did not ask for this, change your password now and contact the Dissonance team."
    }
    |> Map.merge(common(:en))
  end

  defp texts(:en, :login_code) do
    %{
      subject: "Your Dissonance sign-in code",
      preheader: "Use the code to sign in on a new device.",
      title: "New sign-in to your account",
      hello: "Hi %{name}!",
      body:
        "Someone entered your account password on a device we have not seen before. If it was you, type this code on the sign-in screen:",
      valid: "This code is valid for %{minutes} minutes and can be used only once.",
      ignore: "If it was not you, do not share this code with anyone and change your password."
    }
    |> Map.merge(common(:en))
  end

  defp texts(:en, :password_setup) do
    %{
      subject: "Set up your Dissonance password",
      preheader: "One step to keep using your Dissonance account.",
      title: "Set up your password",
      hello: "Hi %{name}!",
      body:
        "You can set up a password to keep accessing your account. Dissonance now signs in with e-mail and password, and everything stays exactly the same: friends, messages and servers.",
      button: "Set my password",
      valid: "This link is valid for %{minutes} minutes and can be used only once.",
      ignore: "If you did not ask for this, ignore this e-mail: nothing will change and your account stays protected."
    }
    |> Map.merge(common(:en))
  end

  defp texts(:en, :password_reset) do
    %{
      subject: "Password reset — Dissonance",
      preheader: "Use the link to choose a new password.",
      title: "Reset your password",
      hello: "Hi %{name}!",
      body: "We received a request to reset the password of your Dissonance account.",
      button: "Reset my password",
      valid: "This link is valid for %{minutes} minutes and can be used only once.",
      ignore: "If you did not ask for this, ignore this e-mail: your current password still works."
    }
    |> Map.merge(common(:en))
  end

  defp texts(:en, :invite) do
    %{
      subject: "You're invited to Dissonance!",
      preheader: "Create your Dissonance account.",
      title: "You're invited!",
      hello: "Hi!",
      body: "You received an invitation to create a Dissonance account.",
      body_by: "%{inviter} invited you to create a Dissonance account.",
      code_label: "Your invite code:",
      button: "Create my account",
      valid: "This invite is valid until %{date} (UTC).",
      ignore: "If you were not expecting this invitation, you can ignore this e-mail."
    }
    |> Map.merge(common(:en))
  end

  defp texts(:pt, :billing_payment_failed) do
    %{
      subject: "O pagamento das vagas do seu servidor falhou",
      preheader: "A cobrança será tentada de novo.",
      title: "O pagamento falhou",
      hello: "Olá, %{name}!",
      body:
        "A cobrança das vagas que você paga no servidor %{server} não passou. Ela será tentada de novo nos próximos dias. Confira o cartão: se nenhuma tentativa passar, a assinatura é cancelada e o servidor volta ao plano gratuito.",
      button: "Abrir o servidor",
      note: "Nada é apagado quando um servidor volta ao plano gratuito."
    }
    |> Map.merge(common(:pt))
  end

  defp texts(:en, :billing_payment_failed) do
    %{
      subject: "The payment for your server's seats failed",
      preheader: "The charge will be tried again.",
      title: "The payment failed",
      hello: "Hi %{name}!",
      body:
        "The charge for the seats you pay for on the server %{server} did not go through. It will be tried again over the next days. Check your card: if no attempt goes through, the subscription is cancelled and the server goes back to the free plan.",
      button: "Open the server",
      note: "Nothing is deleted when a server goes back to the free plan."
    }
    |> Map.merge(common(:en))
  end

  defp texts(:pt, :billing_trial_ending) do
    %{
      subject: "O teste do seu servidor acaba amanhã",
      preheader: "Depois ele fica no plano gratuito.",
      title: "O teste acaba amanhã",
      hello: "Olá, %{name}!",
      body:
        "O teste do servidor %{server} acaba em %{date}. Depois disso ele fica no plano gratuito, a menos que alguém compre vagas na página Plano do servidor.",
      button: "Abrir o servidor",
      note: "O que foi feito durante o teste fica. O que passar dos limites gratuitos só não pode crescer."
    }
    |> Map.merge(common(:pt))
  end

  defp texts(:en, :billing_trial_ending) do
    %{
      subject: "Your server's trial ends tomorrow",
      preheader: "After that it is on the free plan.",
      title: "The trial ends tomorrow",
      hello: "Hi %{name}!",
      body:
        "The trial of the server %{server} ends on %{date}. After that it is on the free plan, unless someone buys seats on the server's Plan page.",
      button: "Open the server",
      note: "What was made during the trial stays. What is over the free limits just can't grow."
    }
    |> Map.merge(common(:en))
  end

  defp texts(:pt, :billing_back_to_free) do
    %{
      subject: "Seu servidor voltou ao plano gratuito",
      preheader: "Nada foi apagado.",
      title: "De volta ao plano gratuito",
      hello: "Olá, %{name}!",
      body:
        "O servidor %{server} está no plano gratuito de novo, porque o teste ou as vagas pagas acabaram. Para tirar os limites, compre vagas na página Plano do servidor.",
      button: "Abrir o servidor",
      note: "Nada foi apagado e ninguém foi removido. O que passa dos limites gratuitos só não pode crescer."
    }
    |> Map.merge(common(:pt))
  end

  defp texts(:en, :billing_back_to_free) do
    %{
      subject: "Your server is back on the free plan",
      preheader: "Nothing was deleted.",
      title: "Back on the free plan",
      hello: "Hi %{name}!",
      body:
        "The server %{server} is on the free plan again, because its trial or its paid seats ended. To lift the limits, buy seats on the server's Plan page.",
      button: "Open the server",
      note: "Nothing was deleted and nobody was removed. What is over the free limits just can't grow."
    }
    |> Map.merge(common(:en))
  end

  defp texts(:pt, :billing_supporter_ended) do
    %{
      subject: "As vagas de um apoiador do seu servidor acabaram",
      preheader: "O servidor continua pago, com menos vagas.",
      title: "As vagas de um apoiador acabaram",
      hello: "Olá, %{name}!",
      someone: "um apoiador",
      body:
        "As vagas que %{person} pagava no servidor %{server} acabaram. Vagas pagas agora: %{seats}. Se o servidor tiver mais membros do que vagas, ninguém é removido: só não entra gente nova até haver vagas para todos.",
      button: "Abrir o servidor",
      note: "Qualquer membro pode comprar vagas na página Plano do servidor."
    }
    |> Map.merge(common(:pt))
  end

  defp texts(:en, :billing_supporter_ended) do
    %{
      subject: "A supporter's seats on your server ended",
      preheader: "The server is still paid, with fewer seats.",
      title: "A supporter's seats ended",
      hello: "Hi %{name}!",
      someone: "a supporter",
      body:
        "The seats %{person} paid for on the server %{server} ended. Paid seats now: %{seats}. If the server has more members than seats, nobody is removed: no one new can join until there is a seat for everyone.",
      button: "Open the server",
      note: "Any member can buy seats on the server's Plan page."
    }
    |> Map.merge(common(:en))
  end

  defp texts(:pt, :billing_seats_kept) do
    %{
      subject: "Quem paga as vagas do servidor que você recebeu",
      preheader: "As vagas de quem passou o servidor continuam sendo dele.",
      title: "As vagas não vieram junto",
      hello: "Olá, %{name}!",
      someone: "o dono anterior",
      body:
        "Você agora é o dono do servidor %{server}. As vagas que %{person} paga continuam sendo de %{person}, como apoiador: valem enquanto a assinatura durar, e acabam se %{person} cancelar ou sair do servidor. Vagas pagas por %{person}: %{seats}, pagas até %{date} pelo menos.",
      button: "Abrir o servidor",
      note: "Para o servidor não depender disso, compre as suas vagas na página Plano."
    }
    |> Map.merge(common(:pt))
  end

  defp texts(:en, :billing_seats_kept) do
    %{
      subject: "Who pays for the seats of the server you received",
      preheader: "The former owner's seats are still theirs.",
      title: "The seats did not come along",
      hello: "Hi %{name}!",
      someone: "the former owner",
      body:
        "You now own the server %{server}. The seats %{person} pays for are still theirs, as a supporter: they last while the subscription does, and end if %{person} cancels or leaves the server. Seats paid by %{person}: %{seats}, paid until %{date} at least.",
      button: "Open the server",
      note: "So the server doesn't depend on that, buy your own seats on its Plan page."
    }
    |> Map.merge(common(:en))
  end

  defp common(:pt) do
    %{
      alt: "Se o botão não funcionar, copie e cole este link no navegador:",
      footer: "Enviado pelo Dissonance. Não responda a este e-mail."
    }
  end

  defp common(:en) do
    %{
      alt: "If the button does not work, copy and paste this link into your browser:",
      footer: "Sent by Dissonance. Please do not reply to this e-mail."
    }
  end

  # -- rendering -------------------------------------------------------------------

  defp text(t, parts, link) do
    code = if parts.code, do: "#{parts.code}\n\n", else: ""
    action = if link, do: "#{t.button}:\n#{link}\n\n", else: ""

    """
    #{parts.hello}

    #{Enum.join(parts.lines, "\n\n")}

    #{code}#{action}#{Enum.join(parts.notes, "\n")}

    --
    #{t.footer}
    """
  end

  defp html(t, parts, link) do
    e = &escape/1

    lines =
      Enum.map_join(parts.lines, "\n", fn l ->
        ~s(<p style="margin:0 0 12px;font-size:15px;line-height:1.6;color:#E6E6EA;">#{e.(l)}</p>)
      end)

    code =
      if parts.code do
        ~s(<p style="margin:0 0 24px;"><span style="display:inline-block;background:#1B1C20;border:1px solid #3A3C45;border-radius:10px;padding:12px 18px;font-family:'SFMono-Regular',Consolas,Menlo,monospace;font-size:#{if link, do: 20, else: 30}px;letter-spacing:#{if link, do: 2, else: 8}px;font-weight:700;color:#ffffff;">#{e.(parts.code)}</span></p>)
      else
        ""
      end

    action =
      if link do
        href = e.(link)

        ~s(<p style="margin:12px 0 24px;"><a href="#{href}" style="display:inline-block;background:#{@brand};color:#ffffff;text-decoration:none;font-weight:700;font-size:15px;padding:14px 28px;border-radius:12px;">#{e.(t.button)}</a></p>\n) <>
          ~s(<p style="margin:0 0 6px;font-size:13px;line-height:1.5;color:#A8A9B4;">#{e.(t.alt)}</p>\n) <>
          ~s(<p style="margin:0 0 24px;font-size:13px;line-height:1.5;word-break:break-all;"><a href="#{href}" style="color:#9D92FF;">#{href}</a></p>)
      else
        ""
      end

    notes =
      Enum.map_join(parts.notes, "\n", fn n ->
        ~s(<p style="margin:0 0 8px;font-size:13px;line-height:1.5;color:#A8A9B4;">#{e.(n)}</p>)
      end)

    """
    <!DOCTYPE html>
    <html lang="#{parts.lang}">
    <head>
    <meta charset="utf-8">
    <meta name="viewport" content="width=device-width,initial-scale=1">
    <meta name="color-scheme" content="dark">
    <title>#{e.(t.subject)}</title>
    </head>
    <body style="margin:0;padding:0;background:#1B1C20;font-family:-apple-system,'Segoe UI',Roboto,Helvetica,Arial,sans-serif;">
    <span style="display:none;max-height:0;overflow:hidden;opacity:0;">#{e.(t.preheader)}</span>
    <table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="background:#1B1C20;padding:32px 12px;">
      <tr><td align="center">
        <table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="max-width:520px;">
          <tr><td style="padding:0 0 18px 4px;font-size:22px;font-weight:800;color:#ffffff;letter-spacing:-0.3px;">Dissonance</td></tr>
          <tr><td style="background:#2B2D33;border-top:3px solid #{@brand};border-radius:16px;padding:32px 28px;color:#E6E6EA;">
            <h1 style="margin:0 0 16px;font-size:22px;line-height:1.3;color:#ffffff;">#{e.(t.title)}</h1>
            <p style="margin:0 0 12px;font-size:15px;line-height:1.6;color:#E6E6EA;">#{e.(parts.hello)}</p>
            #{lines}
            #{code}
            #{action}
            #{notes}
          </td></tr>
          <tr><td style="padding:16px 4px 0;font-size:12px;color:#7C7D88;">#{e.(t.footer)}</td></tr>
        </table>
      </td></tr>
    </table>
    </body>
    </html>
    """
  end

  defp escape(text) do
    text
    |> to_string()
    |> Phoenix.HTML.html_escape()
    |> Phoenix.HTML.safe_to_string()
  end
end
