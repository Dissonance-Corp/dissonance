# E-mails transacionais (Resend)

[English](../email.md) · **Português (Brasil)**

Tudo o que o Dissonance envia por e-mail passa por **um único serviço**,
[`Dissonance.Mail`](../../backend/lib/dissonance/mail.ex). Nenhum controller fala com o
provedor. A chave de API existe só no backend: não vai ao frontend, não aparece em
respostas da API e não é escrita em logs.

| Mensagem | Quando | Assunto | Botão |
|---|---|---|---|
| `password_setup` | conta antiga do Google, sem senha local, tenta entrar com o e-mail | Configure sua senha no Dissonance | Configurar minha senha |
| `password_reset` | "Esqueci minha senha" de quem já tem senha | Redefinição de senha — Dissonance | Redefinir minha senha |
| `invite` | admin gera um convite informando um e-mail | Você foi convidado para o Dissonance! | Criar minha conta |
| `login_code` | senha certa, mas em um navegador que a conta ainda não conhece | Seu código de acesso ao Dissonance | (nenhum: traz um código de 6 dígitos) |

Português por padrão; qualquer idioma que não seja `pt*` recebe a versão em inglês.

## Configuração

| Variável | Para quê |
|---|---|
| `RESEND_API_KEY` | chave do Resend (`re_...`). **Sem ela nenhum e-mail sai** e o resto do app segue funcionando. |
| `RESEND_FROM` | remetente. Padrão: `Dissonance <noreply@dissonance.com.br>`. O domínio precisa estar verificado no Resend. |
| `PUBLIC_URL` | endereço que vai nos links (`https://www.dissonance.com.br`). Em produção **precisa ser https** (o backend não sobe se não for). Cai em `FRONTEND_URL` se vazio. |
| `RESEND_WEBHOOK_SECRET` | segredo (`whsec_...`) do webhook; ver abaixo. Opcional. |
| `SMTP_HOST`, `SMTP_PORT`, `SMTP_TLS`, `SMTP_USERNAME`, `SMTP_PASSWORD` | alternativa **só para desenvolvimento** (Mailpit). Ignoradas se `RESEND_API_KEY` existir. |

Variáveis vazias valem como "não definidas" (o `compose.yaml` repassa as ausentes como `""`).

O transporte é escolhido em [`config/runtime.exs`](../../backend/config/runtime.exs): Resend →
SMTP → nenhum (`Dissonance.Mailer.NoDelivery`, que registra "não enviado" sem conteúdo).

### Produção

1. No Resend, o domínio `dissonance.com.br` já está verificado (SPF/DKIM/DMARC).
2. Resend → **API Keys** → criar uma chave com permissão **Sending access**, restrita ao domínio.
3. No servidor, defina `RESEND_API_KEY`, `RESEND_FROM`, `PUBLIC_URL`. Reinicie o backend.
4. (Opcional) configure o webhook abaixo.

A chave fica **só** no ambiente do servidor (`.env` que está no `.gitignore`, ou o gerenciador de segredos).

### Desenvolvimento local

Sem chave nada é enviado. Para ver os e-mails, suba um [Mailpit](https://mailpit.axllent.org/)
e aponte o SMTP para ele:

```env
SMTP_HOST=localhost
SMTP_PORT=1025
SMTP_TLS=none
PUBLIC_URL=http://localhost:5173
```

A interface do Mailpit (porta 8025) mostra cada mensagem. Para testar o Resend de verdade
em desenvolvimento, use uma chave real e um destinatário seu (ou `delivered@resend.dev`,
o endereço de teste do próprio Resend).

## Aceito não é entregue

`Dissonance.Mail.deliver/3` devolve:

* `{:ok, %{id: id}}` — o Resend **aceitou** a mensagem (`id` é o identificador dele). Não significa que chegou.
* `{:error, motivo}` — o Resend recusou ou não foi alcançado; nada foi enviado.

| `motivo` | Significa | Tentativas |
|---|---|---|
| `:not_configured` | sem `RESEND_API_KEY`/SMTP | 1 |
| `:invalid_api_key` | chave inválida/revogada | 1 |
| `:domain_not_verified` | domínio do remetente não verificado | 1 |
| `:invalid_sender` / `:invalid_recipient` | endereço inválido | 1 |
| `:quota_exceeded` | cota diária/mensal esgotada | 1 |
| `:rate_limited` | limite de requisições do Resend (429) | até 3 |
| `:unavailable` | falha de rede, timeout ou 5xx | até 3 |
| `:rejected` | qualquer outra recusa | 1 |

As tentativas reutilizam a **mesma `Idempotency-Key`**: um retry nunca gera um segundo e-mail.

A entrega de fato (ou o *bounce*) chega depois, por webhook, e fica em `mail_deliveries`
(`accepted` → `sent` → `delivered`, ou `delayed` / `bounced` / `failed` / `complained`).
A tabela guarda o id do provedor, o tipo e o usuário — **nunca o endereço do destinatário**.

### Falha de envio não deixa estado pela metade

* **Senha:** se o provedor recusa o e-mail, o token recém-criado é apagado. Ninguém recebeu o
  link, a senha não muda e a pessoa pode pedir de novo (a janela de reenvio só conta e-mail que saiu).
* **Convite:** o convite é criado de qualquer forma e **nada o consome**: enviar o e-mail não
  gasta o código. A resposta traz `data.mail` (`accepted` ou `failed` + motivo) e o admin
  pode copiar o código e mandar por outro meio.
* **Cadastro:** nenhuma conta é criada por e-mail; só o próprio `/auth/password/register` cria.

## Webhook

`POST /api/webhooks/resend` — eventos `email.sent`, `email.delivered`,
`email.delivery_delayed`, `email.bounced`, `email.failed` e `email.complained`
(aberturas e cliques são ignorados).

Configure no Resend → **Webhooks** → *Add Webhook*, URL
`https://www.dissonance.com.br/api/webhooks/resend`, e copie o *Signing Secret* para
`RESEND_WEBHOOK_SECRET`.

A autenticidade é verificada **antes de qualquer outra coisa** (o Resend usa Svix):

* assinatura = HMAC-SHA256 de `"{svix-id}.{svix-timestamp}.{corpo bruto}"`, com a chave
  decodificada do `whsec_...`, comparada em tempo constante;
* aceita qualquer uma das assinaturas do cabeçalho (rotação de segredo);
* timestamp com mais de 5 minutos é rejeitado (replay);
* sem segredo configurado responde **503** e não aceita nada.

O estado só avança: um evento atrasado ou repetido não desfaz um posterior. Do *bounce* guarda-se
apenas a categoria (`Permanent`, ...), nunca o texto do provedor (que pode citar o endereço).

Consultas úteis:

```sql
select status, count(*) from mail_deliveries group by status;
select kind, status, detail, updated_at from mail_deliveries where status in ('bounced','failed','complained') order by updated_at desc;
```

## Web e Electron

O e-mail sai sempre do backend. Os links apontam para `PUBLIC_URL`, então abrem em qualquer
navegador, com ou sem o app instalado:

* senha: `PUBLIC_URL/app/reset-password#token=...` (o token vai no fragmento: não chega aos logs);
  a página oferece "Abrir o app" (`dissonance://open`, sem token);
* convite: `PUBLIC_URL/app/?invite=CODIGO` abre o cadastro com o código preenchido.

## Código em dispositivo novo

Quando a senha está certa mas o navegador não é um dispositivo de confiança da conta, o
`POST /auth/password/login` responde `202 {verification: "code"}` e envia o `login_code` para o
e-mail da conta; **nenhuma sessão é aberta**. O `POST /auth/password/login/verify {code}` conclui
o login e marca o navegador como confiável por 30 dias (renovados a cada uso).

* o código tem 6 dígitos, vale 10 minutos, serve uma vez e é guardado só como hash;
* cada passo aceita 5 tentativas; depois disso é preciso informar a senha de novo;
* o navegador guarda dois cookies HttpOnly (`path=/auth`): `_dissonance_device` (confiança,
  30 dias) e `_dissonance_login` (passo pendente, 10 minutos). O código só vale junto do cookie
  do navegador que o pediu;
* quem cria a conta no navegador já nasce confiável; redefinir a senha esquece todos os dispositivos;
* **não é pedido** a contas sem e-mail, nem quando o servidor não tem e-mail configurado (todos
  ficariam de fora), nem aos apps nativos (Rust e Android: requisições sem `Origin`). Eles
  entram como antes até serem adaptados;
* se o envio falha, o login responde 503 e nada fica pendente.

Tabelas: `trusted_devices` e `login_challenges` (migração `…055`).

## Alterar um template

Os textos e o layout ficam em [`Dissonance.Mail.Template`](../../backend/lib/dissonance/mail/template.ex):
um layout único (cartão escuro, acento `#7667F5`, tabela de coluna única com estilos inline e
`max-width:520px`, o que Gmail/Outlook/Apple Mail entendem e se adapta ao celular) e um bloco de
textos por tipo e idioma. Tudo o que vem de fora é escapado. Há sempre uma versão em texto puro.
Os testes (`test/dissonance/mail_test.exs`) travam assuntos, botões e o escape.
