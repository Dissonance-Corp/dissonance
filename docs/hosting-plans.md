# Hosting plans: design

**English** · [Português (Brasil)](pt-BR/hosting-plans.md)

**Status:** the rules of sections 1 to 6 were set by the owner on
2026-11-21. **Built:** step 1 of section 9, plans and their limits in the
backend (`Dissonance.Plans`); step 2 on the web and in the native app, the
Plan page in the server settings and the refusals explained; and the first
part of step 3, the catalog and buying seats through AbacatePay
(`Dissonance.Billing`), tried against their test mode, with the webhook
endpoint and, on the web and in the native app, buying seats from the Plan
page; and, of step 4, cancelling, the end of the paid period, catching up
with the provider, refunds, the trial and the warnings; and step 5,
supporters, in the backend and in both apps. Of step 6, the code's part is
built: a rehearsal mode (`BILLING=test`) that keeps test keys away from a
live instance, the link to the instance's terms beside the button that
leads to paying, and the operator's guide
([deployment.md](deployment.md), section 6). What is left of it is outside
the code, so `BILLING` stays off everywhere.
On 2026-12-25 the owner decided that paid hosting never runs on the
personal server, www.dissonance.com.br: it gets an instance of its own, at
pro.dissonance.com.br (section 1, "Where it runs").
Section 10 lists what is still open.

How an instance can charge for hosting servers. It replaces the "payments
module" plan of November 2026: that plan's payment side is kept (section
7), its product (feature licenses handed to users) is not.

## 1. What is sold

- **Hosting a server on an instance.** A person who doesn't want to run
  their own instance creates a server on one that sells hosting. Small
  servers are free; bigger ones pay.
- **The software stays free.** Dissonance is AGPL-3.0-or-later. A
  self-hosted instance has billing off (the default): no plans, no limits,
  no purchase screens.
- **Nothing is deleted for lack of payment.** A server that stops paying
  falls back to the free plan (section 6).
- **Prices and limits live in a catalog** in the database, not in the code.
- **Payment credentials stay in the backend's environment.** The clients
  never see them.

### Where it runs

**Paid customers are never on www.dissonance.com.br.** That server is the
owner's own, shared with friends, and it takes every merge to `main` as soon
as its checks pass. Someone who pays should not be the one to find a bug,
and strangers' data should not sit beside the friends'.

- **Hosting is sold on an instance of its own, pro.dissonance.com.br:**
  another machine, with its own database, uploads, keys and backups. Nothing
  but the domain is shared with the personal server, not even the accounts:
  someone who uses both has an account on each.
- **One address for every customer.** An address per customer
  (`customer.dissonance.com.br`) is for later: an instance answers on one
  address today, so it needs new code.
- **The apps start on the personal server.** In the desktop app a customer
  types the new address once. The phone app has its address fixed when it is
  built ([mobile.md](mobile.md)), so hosting needs a phone app of its own.
- **It is installed like any self-hosted instance** (`./dissonance`,
  [setup-wizard.md](setup-wizard.md)) and moves only to `server-vX.Y.Z`
  releases, never to `main`.
- **`BILLING` stays off on www.dissonance.com.br, for good.** Its servers
  keep having no plans and no limits.
- **On the hosting instance, `BILLING=on` comes before the first
  customer.** A server created while it is off is a legacy one: free, with
  no limits, forever (section 2).
- **A paying owner brings people in without asking an admin:**
  `SERVER_INVITE_SIGNUP=on` there, so a server's invite link also creates
  the account ([security.md](security.md), "Registration", says what that
  opens).
- **The desktop app's new versions have to reach it too.** The app takes its
  updates from the server it talks to, and the release job hands each build
  to one server, www.dissonance.com.br today. Before the first customer it
  has to hand them to both, or customers' apps never update.

The backend and the desktop app need no change for this; the release job
does, and the phone app needs a build for the new address. The instance does
not exist yet, nor does its subdomain.

## 2. Plans

Each server has one plan. Direct messages and group conversations have no
plan and no limits.

| Plan | Which servers | Limits |
| --- | --- | --- |
| Legacy | Every server that exists on the day billing is turned on | Today's, forever, at no cost |
| Free | Every server created after that | Section 3 |
| Trial | A new server in its first 3 days, if its owner wants (section 4) | As paid, with up to 20 members |
| Paid | A server with paid seats (section 4) | Today's, with members up to the seats, never fewer than the free plan's |

"Today's" limits are the ones in the code now: 50 emojis, 30 stickers, 100
soundboard sounds, no limit on members, channels or messages.

## 3. The free plan

| Limit | Free | Today |
| --- | --- | --- |
| Members | 10 | no limit |
| Text channels | 3 | no limit |
| Voice channels | 3 | no limit |
| Messages shown, all channels together | the newest 10,000 | all |
| Emojis | 10 | 50 |
| Stickers | 10 | 30 |
| Soundboard sounds | 10 | 100 |
| GIF searches (KLIPY/GIPHY) | 20 per person per day | 90 per minute |
| Server cover | the default one | any two colors |
| Clips of a live | no | yes |
| Free and trial servers one person can own | 3 | no limit |

- **Only what the server can enforce is limited.** Drawing on a shared
  screen, asking for its control, and the microphone and screen qualities
  are the same on every plan. Only the apps could hold those back, and a
  modified app could ignore it; Dissonance is free software, so such an
  app can exist.
- **Messages.** A free server keeps accepting messages and shows the
  newest 10,000, counted over all its channels. Older ones are kept, are
  not shown or found by search, and come back when the server is paid.
  Deleted messages still count: deleting one doesn't bring an older one
  back. Deleting a whole channel does: its messages are gone for good, so
  older ones from other channels take their places.
- **Servers per person.** The free and trial servers a person owns are
  counted; legacy and paid ones are not. The limit applies when creating a
  server and when receiving the ownership of one.
- **GIFs.** A search is not made in a server (the picker also opens in
  direct messages), so this limit follows the person: someone whose
  servers are all free has 20 searches a day, everywhere; someone in a
  paid or a legacy server has no limit. A search counts when it reaches
  the provider, each page of results included; an answer that comes from
  the cache is free. The trending list, favorites and the server's own GIF
  library are not counted. The day is counted in UTC.
- **Clips** are refused by the server when they are uploaded.

The server answers each request with the server's plan, its limits and its
usage, so the clients show "7 of 10 emojis" and explain a refusal instead
of failing silently.

## 4. The paid plan

**Price per member** (a "seat"), from the catalog:

| | Monthly | Yearly |
| --- | --- | --- |
| BRL | R$ 4,90 | R$ 39,90 |
| USD | US$ 2.90 | US$ 23.90 |

The yearly price is about 8 months of the monthly one, in both currencies.

- A subscription buys a number of seats for one server. **Every member
  takes a seat,** the owner included: the server's member limit is its
  seats, never fewer than the free plan's (section 3), and a subscription
  starts with at least as many seats as the server has members.
- **Seats that don't cover the members don't buy the paid plan.** A paid
  server with fewer seats than members is limited as a free one (section 6)
  until the seats cover everyone again: more seats, or fewer members. It
  happens when one of several subscriptions ends, or when a purchase is paid
  after the server grew. Without this, 20 seats and then 1 more, with the 20
  cancelled, kept a server of 20 paid for the price of one.
- What a server pays:

  | Members | Monthly | Yearly |
  | --- | --- | --- |
  | 5 | R$ 24,50 | R$ 199,50 |
  | 21 | R$ 102,90 | R$ 837,90 |
  | 50 | R$ 245,00 | R$ 1.995,00 |
  | 100 | R$ 490,00 | R$ 3.990,00 |

- AbacatePay charges only in BRL. The USD prices sit in the catalog and are
  sold when a provider that charges in USD is added (section 7).
- **More seats in the middle of a cycle are a separate subscription,** with
  its own start date and its own renewal, at the full price. A server's
  seats are the sum of its active subscriptions. Nothing is charged in
  proportion, and each subscription is reduced or cancelled on its own, at
  the end of its cycle.

### Trial

A new server can spend its first **3 days** as a paid one, at no cost,
with up to 20 members.

- The owner chooses when creating the server: start with the trial, or
  start on the free plan. Nothing is asked for payment.
- A server has one trial. Legacy servers and servers that were already
  paid have none.
- A trial server counts among the 3 free and trial servers a person can
  own (section 3).
- When the 3 days end the server goes to the free plan, by the rules of
  section 6: what was made during the trial stays, and what is over the
  free limits can't grow. The owner is warned the day before.
- Subscribing during the trial keeps the server paid with no gap.

## 5. Supporters

Members can help pay for the server they are in. It looks like Discord's
"server boost", with one difference: **it pays the bill and unlocks
nothing.**

- A member buys seats for a server, with their own subscription and their
  own payment method. Those seats count toward the server's total, next to
  the owner's.
- **Only the owner makes a server a paid one.** A paid server's member limit
  is its seats, so the first purchase decides how many people fit, and the
  owner can't cancel what someone else pays: one member paying for 5 seats
  would lock a free server of 5 (limit 10) at 5, for a year on the yearly
  price. A member supports a server that is already paid, where more seats
  only make room.
- Once paid, a server can be paid by its owner, by its supporters, or by
  both. Paid by supporters alone (the owner's own seats ended), it still
  takes at least as many members as a free server: their seats only add
  room.
- **The money goes to whoever runs the instance, never to the server's
  owner.** There are no balances, no transfers between people and no
  payouts.
- Supporters are shown to the other members of the server.
- Only the person who pays can cancel their subscription. The owner sees
  who supports the server and with how many seats.
- Nothing changes by itself when a supporter arrives: the owner's seats
  stay as they are until the owner reduces them.
- A supporter who leaves the server, or is removed from it, has the
  subscription cancelled at the end of the paid period. The seats stay
  until then.
- When a supporter's seats end, the owner is warned. If the server then has
  more members than seats, section 6 applies.

**When the server passes to another person.** A subscription belongs to
whoever pays it, not to the owner's role, and supporting a server never
changes who owns it. After a transfer every subscription goes on as it
was: the former owner keeps paying theirs, as a supporter, until they
cancel it or leave the server. Before confirming the transfer the owner
sees which seats are theirs and until when they are paid, and the new
owner is told the same.

## 6. When a payment fails or a subscription ends

```
active ── renewal fails ──> grace ── retries run out ──> ended ──> free plan
   │                          └── a retry is paid ──> active
   └── cancelled by the payer ──> paid until the end of the period ──> ended
```

- **Cancelling stops the renewal, not the access.** The server stays paid
  until the end of the period already paid.
- **Grace: 7 days on a monthly plan, 30 on a yearly one.** While the
  provider retries a failed charge, the server stays paid and the payer is
  warned at each attempt, in the app and by e-mail. With AbacatePay the
  length is the subscription's retry policy.
- **Refunds and disputes** end the subscription at once.
- **Falling back to the free plan deletes nothing:**

  | Over the free limit | What happens |
  | --- | --- |
  | More than 10 members | Nobody is removed. Nobody new can join. |
  | More than 3 channels of a kind | All stay. No new one can be created. |
  | More than 10,000 messages | The newest 10,000 are shown. The older ones are kept and come back when the server is paid again. |
  | More than 10 emojis, stickers or sounds | All stay usable. No new one can be added. |
  | A custom cover | Kept, but the default one is shown. |
  | Clips | No new clips. |
  | An owner with more than 3 free servers | Keeps them all. Can't create another. |

- **Paying again restores everything at once,** since nothing was removed.
- **A paid server whose seats don't cover its members** is under the same
  table until they do (section 4). Its plan is still "paid", its
  subscriptions go on, and the Plan page says how many seats are missing.

## 7. How it is built

In this repository, in two layers.

**Plans (`Dissonance.Plans`), always there.** The plan of each server, the
limits of each plan, and one function the rest of the backend asks before
letting something through ("may this server take one more member?"). With
billing off, every server is unlimited.

**Billing (`Dissonance.Billing`), off by default** (`BILLING=on` turns it
on), like federation. `BILLING=test` rehearses it with the provider's test
key and payments that are not real, and `BILLING_TERMS_URL` is where the
instance publishes its terms. The AbacatePay provider reads `ABACATEPAY_API_KEY`
and `ABACATEPAY_WEBHOOK_SECRET`, and receives its webhooks at
`/api/webhooks/abacatepay`, next to the other webhooks.

| Piece | What it does |
| --- | --- |
| Catalog | Plans, cycles, prices per currency and limits, in tables an administrator edits |
| Subscriptions | Who pays for how many seats of which server, until when, in which state |
| Provider | An interface: create a checkout, read a subscription, change its seats, cancel it, verify a webhook |
| AbacatePay provider | The first implementation of that interface |
| Webhooks | Receives, verifies, records and queues the provider's events |
| Reconciliation | Reads every active subscription from the provider from time to time and corrects what differs |

For the apps: `GET /api/health` says `billing: true` where hosting is
charged; a server carries its `plan`; `GET /api/servers/:id/plan` gives the
plan, the seats, the limits and the usage; a refusal is a 403 with
`{"error": "plan_limit", "limit": "members", "max": 10}`; and a page of
messages says `older_hidden: true` when the history ends because of the
plan.

The only thing billing does to the rest of the system is set a server's
plan and seats. Nothing outside it knows which provider was used.

Rules for the webhooks:

- The request is checked before anything else (the provider's secret, and
  its signature of the raw body), and the event is recorded with its
  provider id, which is unique: a repeated event is answered with 200 and
  not processed again.
- Only what points at a subscription is recorded. The event's body carries
  the payer's name, e-mail and document, and none of that is stored.
- An event never changes a plan by its own content. It makes the backend
  read the subscription from the provider's API, and that answer is what
  counts. This also handles events that arrive out of order.
- The endpoint answers as soon as the event is recorded and the work runs
  in a worker, like the federation outbox. An event the provider's API
  does not agree with yet, or could not be asked about, is tried again,
  with longer waits, up to ten times.

Compared with the plan of November 2026:

| That plan | Here |
| --- | --- |
| PaymentService, PaymentProvider, AbacatePayProvider, PaymentWebhookHandler, SubscriptionService, PaymentReconciliationService | Kept, inside `Dissonance.Billing` |
| PurchaseService (one-off purchases) | Not built for now: hosting is a subscription |
| LicensePool, LicenseGrant, LicenseAssignment | Replaced by seats on the server; nothing is assigned to a person |
| Entitlement Engine | `Dissonance.Plans` |
| Audit | The event log and the history of each subscription |

**Buying seats, as built.** The owner asks for a checkout
(`POST /api/servers/:id/billing/checkout` with the cycle and the seats) and
gets the provider's page to pay on. A subscription is made here first,
pending, and its id is the reference the provider is given. Coming back
from that page proves nothing: the app asks for the subscription to be
confirmed (`POST …/billing/subscriptions/:id/sync`), the backend reads it
at the provider, and only an active one makes the server paid, with the sum
of its subscriptions' seats. `GET /api/servers/:id/billing` lists what is
on sale and who pays. Deleting a server cancels its subscriptions at the
provider.

**Seats and members, as built.** How many seats a purchase needs is checked
when the checkout is made; what is true later is checked where limits are
read. `Plans.limits/2` gives a paid server the free plan's limits while
`Plans.seats_short/1` (members minus seats) is above zero, so every limit
follows at once, with no state to keep in step: channels, emojis, the
message window, clips, the cover, and the GIF searches of its members. The
plan stays `paid`; `GET …/plan` and `GET …/billing` carry `seatsShort`, and
both apps say it on the Plan page. A paid server whose seats do cover its
members takes the larger of its seats and the free plan's member limit
(none if the free plan has none); that is the `members` in `GET …/plan`'s
`limits`.

**From the native app** the provider's page opens in the browser, so the
app can't see the payment end. While a checkout is open, the Plan page says
so and the app asks for the confirmation each time its window comes back to
the front (for half an hour) and when the person says they paid. It also
reads the page again when the server tells it the plan changed, which is
how a payment confirmed by a webhook shows up. After paying, the browser
lands on the web app's address for that server, which asks for the
confirmation too if the person is signed in there.

**The life of a subscription, as built.**

- **Cancelling** (`DELETE …/billing/subscriptions/:id`) is for whoever pays,
  not even for the server's owner. It stops the renewal at the provider;
  the seats stay until the end of the period already paid.
- **Grace** needs no state of its own: while the provider retries a failed
  renewal it keeps the subscription active, so the server stays paid. When
  the retries run out the provider cancels it, with nothing more paid.
- **The end of the paid period.** Once a minute, cancelled subscriptions
  whose paid period is over are ended, and a server with no seats left
  goes back to the free plan. Nobody is removed and nothing is deleted.
- **Catching up.** A webhook can be missed, so the provider is asked again
  on a schedule: every hour about a subscription whose renewal is due,
  once a day about the other active ones, and every six hours, for a week,
  about a checkout that was not paid yet.
- **A refund or a dispute** ends the subscription at once, there and here,
  after the provider confirms it.
- A cancelled subscription is never active again, whatever the provider
  answers afterwards: its answers lag behind a cancel.
- **The trial** is a plan of its own in the `plans` table (20 members, 3
  days), chosen when the server is created (`trial: true`) and offered
  ticked in both apps' dialog. `/api/health` says how many days it lasts.
  Once a minute, trials that are over become free servers. Buying seats
  during it makes the server paid at once.
- **The warnings** (`Dissonance.Billing.Notices`) are an inbox item of kind
  `billing` and an e-mail, each with the server's name and a way to it:

  | Warning | To whom | When |
  | --- | --- | --- |
  | The payment failed | Whoever pays the subscription | At each failed attempt: each is an event of the provider, counted once |
  | The trial ends tomorrow | The owner | Once, within a day of its end, unless the server already pays |
  | The server is back on the free plan | The owner of that moment | When the trial or the paid seats ended. It says nothing was deleted |
  | A supporter's seats ended | The owner | When seats paid by someone else ended and the server is still paid. It says how many seats are left |
  | The former owner still pays for seats | The new owner | When the server passes to them. It says whose the seats are, how many, and until when at least |

  A warning never fails what caused it. The e-mails exist in Portuguese and
  in English and go out in Portuguese, since the server keeps no language
  for a person yet; the inbox item is in the language of the app.

**Supporters, as built** (section 5).

- **Any member buys seats of a server that is paid,** through the same
  checkout as the owner. The rule for how many is the same too: a purchase
  needs a seat for every member the server's seats don't cover yet, and one
  at least. So a supporter can add a single seat, or the ones that are
  missing.
- **On a server that is not paid (free, or on trial) only the owner buys.**
  Anyone else gets 403 `owner_starts`, and `GET …/billing` says
  `ownerStarts` so the apps explain it instead of showing the form. A
  checkout a member made while the server was paid, and paid after it went
  back to the free plan, does not make it paid either
  (`Billing.apply_to_server/1`): the subscription runs, and its seats count
  from the moment the owner buys again.
- **A guest from another instance can't buy:** their account is not this
  instance's to charge. A legacy server sells nothing to anyone.
- **Who supports** is whoever pays seats that count, other than the owner.
  Each member in a server's list carries `supporter`, and each subscription
  in `GET …/billing` says whether it is a supporter's.
- **Only the payer cancels,** as before. The owner can't cancel a
  supporter's subscription, nor the new owner the former one's.
- **A supporter who is no longer in the server** (left, kicked, banned, or
  the account is gone) has the renewal stopped within a minute, by the same
  worker that ends what is over. The seats stay until the end of the period
  already paid. If the provider can't be told, it is tried again each
  minute. A checkout paid after leaving is honoured for its first period
  and stopped the same way.
- **A transfer changes no subscription.** The former owner's seats become a
  supporter's, and the new owner is told.
- **It unlocks nothing for the supporter:** the limits belong to the server.
- **In both apps:** the server's menu has a **Plan** item
  for every member, which opens only the Plan page for someone who can
  change nothing in the settings. There a member who is not the owner is
  offered to support the server, and told it unlocks nothing for them.
  Whoever supports has a mark beside their name in the member list and a
  tag in the list of who pays. Before confirming a transfer, the owner
  reads how many seats they pay for, until when, and that those stay
  theirs.

**AbacatePay, from its documentation and from its test mode on
2026-11-21:**

- A product there is a price with a cycle, and can't be changed afterwards.
  Each catalog price is a product whose reference carries the cycle and the
  amount (`dissonance-seat-monthly-490`): another price is another product.
- A subscription checkout takes one product and a quantity, and is paid by
  card. Pix Automático is released account by account by their support, and
  subscriptions must be enabled on the account for production.
- Their checkout asks the payer for a name, CPF or CNPJ, e-mail, phone and
  address. Dissonance sends nothing about the payer and stores none of it.
- A paid subscription says until when it is paid (`currentPeriodEnd`), and
  that is the date Dissonance keeps.
- **Their "get subscription" lags behind a change.** After a cancel it kept
  answering "active" for about two minutes, while their list already said
  "cancelled". So an event can arrive before their own API agrees with it:
  the backend asks again later until the two agree, and never takes the
  state from the event.
- A charge of R$ 14,70 showed a platform fee of R$ 1,00. If the fee is a
  fixed R$ 1,00 per charge, one monthly seat (R$ 4,90) loses a fifth of it.
  To confirm on their pricing page before production.
- A change of quantity takes effect on the next cycle, with no proportional
  charge.
- Failed charges are retried by a policy we set (1 to 10 attempts, 1 to 30
  days apart). Dissonance asks for four: over 7 days for a monthly price,
  over 30 for a yearly one. After the last one AbacatePay cancels the
  subscription itself.
- Cancelling through the API is immediate.
- Events: `subscription.completed`, `subscription.renewed`,
  `subscription.payment_failed`, `subscription.plan_changed`,
  `subscription.cancelled`, `checkout.refunded`, `checkout.disputed`,
  `checkout.lost`, each with an id that repeats on a retry.
- Verification: a secret (`X-Webhook-Secret`), and an HMAC-SHA256 of the raw
  body in `X-Webhook-Signature`. The key of that signature is a constant
  printed in their documentation, the same for every account: it shows the
  body arrived whole, and only the secret shows who sent it.
- Charges only in BRL. Production needs a company (CNPJ; MEI is accepted).
  Until the account is verified, only the test mode works.

## 8. In the apps

- A **Plan** page in the server's settings: the plan, usage against each
  limit, seats, who pays for them, and the buttons to subscribe, change
  seats, support and cancel. Web first, then native.
- Paying opens the provider's checkout in the browser, from both apps.
- When a limit refuses something, the app says which limit and, to whoever
  can pay, how to raise it.
- Every string goes in `frontend/src/i18n/catalog`, in the nine languages.
- On an instance with billing off none of this appears.

## 9. Order of work

1. **Plans and limits** in the backend. Existing servers become legacy.
   With billing off nothing changes for anyone.
2. **The apps** show the plan and the limits, and explain refusals.
3. **Billing** against AbacatePay's test mode: catalog, checkout, webhooks.
4. **The life of a subscription:** the trial, renewal, grace, cancelling,
   falling back, warnings, reconciliation.
5. **Supporters.**
6. **Production:** the company, the verified AbacatePay account, terms of
   service and refund policy, then the hosting instance (section 1, "Where
   it runs"), with `BILLING=on` and the desktop app's builds before its
   first customer.

The limits come with `BILLING=on`, so only in step 6: before that a new
server would be limited with no way to pay.

## 10. Open questions

None blocks the first five steps.

1. **A provider that charges in USD.** Until there is one, only the BRL
   prices are sold.
2. **Outside the code.** The company (CNPJ or MEI), invoices, terms of
   service, and the seven-day right to cancel an online purchase. Needed
   for step 6.
3. **Who may create an account on the hosting instance.** With
   `REGISTRATION=invite`, the default, a new customer needs an admin before
   they can buy anything; with `open`, anyone can sign up and use the free
   plan. Needed for step 6.
