# Federation between instances: design

**English** · [Português (Brasil)](pt-BR/federation.md)

**Status:** built, steps 2 to 10 of section 15, and **experimental**: off by
default until an independent review. The protocol as a specification is
[federation-protocol.md](federation-protocol.md); how to run it,
[deployment.md](deployment.md), section 5. The decisions of section 2 were taken
on 2026-11-17, all as recommended; decision 2 was weighed again against
instances run at home, and section 17 says why it stands. Section 3 says
what the other options would have looked like.

This page says what federation will let people do in Dissonance, what it
will and will not protect, how it works, and in which order it is built. It
is written before the code so the design can be reviewed on its own, like
[e2ee.md](e2ee.md).

Two words are used all through the page. An **instance** is one installation
of Dissonance (`dissonance.com.br`, a friend group's own install). A
**server** is a community inside an instance, with its channels and roles.

---

## 1. Goal

A person with an account on one instance can, without making another
account:

- join servers that live on other instances, by invite;
- be friends with people of other instances;
- exchange direct messages and calls with them.

Each instance stays the property of whoever runs it. Its operator decides
whether it federates at all, and with whom.

What the project promises shapes the design:

- **Security:** few moving parts between instances, standard cryptography,
  and no rule that two instances must agree on by merging their histories.
- **Privacy:** data stays where it was created. An instance learns about a
  person only what it needs to serve them.
- **Autonomy:** a server belongs to one instance, and its rules, bans and
  deletes are real. An instance can leave the federation at any moment and
  keep working.

**Not goals** of the first version: talking to other networks (Matrix, XMPP,
the fediverse), moving an account to another instance, a public directory of
instances or servers, and servers that survive the end of their instance.
Section 16 says which of these can come later.

## 2. Decisions

Taken on 2026-11-17: every recommendation below. Encryption of direct
messages across instances (4) and servers first (6) were chosen in so many
words; the direct connection (2) after section 17.

| # | Question | Decided | The alternative |
| --- | --- | --- | --- |
| 1 | Protocol | Our own, small, made of standard pieces (signed HTTP requests, signed tokens, MLS). Not Matrix | Become a Matrix homeserver (section 3) |
| 2 | Servers on another instance | The app connects **directly** to that instance, with an identity its home instance vouches for. Nothing of the server is copied elsewhere | Everything goes through the home instance, which keeps a copy (section 3) |
| 3 | Friends and direct messages | Instance to instance. Each conversation lives on one instance (its **hub**), which orders it; the others follow | A shared history every instance merges (Matrix) |
| 4 | Encryption of direct messages that cross instances | Always end to end encrypted ([e2ee.md](e2ee.md)). Plain text never leaves an instance | Allowed in plain text too |
| 5 | Who federates with whom | `FEDERATION=off` by default. The operator chooses `allowlist` (only instances they added) or `open` (any, minus a block list) | Open by default |
| 6 | Order | Base, then joining servers (the largest gain for the least protocol), then friends, then direct messages | Friends and direct messages first |
| 7 | The home instance knows which instances its people connect to | Accepted in the first version (section 7 says why) | Tokens that don't name the instance: more privacy, and no way to cut access or to relay notifications |
| 8 | Moving an account to another instance | Later, built on the account key that encryption already has | In the first version |
| 9 | Servers of another instance in the web app (decided 2026-11-18) | They open in that instance's own web app, as a guest, in a tab of their own (section 7.4) | One page at home calling every instance, with all servers in one rail |
| 10 | Guests owning a server (decided 2026-11-18) | Never: a server is owned by someone of the instance that hosts it | Allowed |

## 3. The options considered

| Option | What it is | Why not (or why yes) |
| --- | --- | --- |
| **Matrix, as a homeserver** | The backend speaks Matrix's server-to-server protocol, or is replaced by a homeserver such as Conduit, and the apps become Matrix clients | See below. The largest ecosystem, and the worst fit |
| **ActivityPub** | The fediverse's protocol (Mastodon) | Made for public posts and followers. No end-to-end encryption, no notion of channels, roles or calls |
| **XMPP** | Mature server-to-server chat; a group chat lives on one server | Servers, roles, threads, emoji, polls and calls would all be extensions of our own, so no other XMPP app would understand them. Its encryption (OMEMO) is not the MLS we built |
| **IETF MIMI** | A draft standard for messaging between providers, built on MLS: each room has a hub provider that orders it | The right shape for direct messages, and the same as what [e2ee.md](e2ee.md) already does inside one instance. Still an Internet-Draft (`draft-ietf-mimi-protocol-07`, November 2026), and it covers conversations, not servers. **Used as the model for section 9** |
| **polyproto** | A young protocol for Discord-like apps: the home server signs an identity for each session, and the app presents it to other servers | The same idea as section 7. In early beta, with X.509 certificates we don't need. **Used as inspiration, not as a dependency** |
| **Our own, with standard pieces** | This page | Fits the features we have, keeps the encryption we built, and is small enough to review |

### Why not Matrix

Matrix is the most complete open federation there is, and this design
borrows from it (below). Adopting it whole is another matter.

- **Every instance in a room keeps a full copy of it.** A Matrix room is a
  shared history that each participating server stores and merges. A server
  would live on every instance that has one member in it, for good. A delete
  becomes a request the other instances may ignore, and so does a ban. That
  is the opposite of "data stays where it was created" and of "a server
  belongs to its instance".
- **The merging is the hard part.** Servers that disagree about a room run an
  algorithm (state resolution) to decide who is a member and who has power.
  It is subtle, it has needed security fixes as recently as room version 12
  (2025), and every server implementation must get it exactly right. Conduit,
  the example in the request, describes itself as beta, and its work now
  continues mostly in forks (Continuwuity, Tuwunel). We would either write
  that algorithm in Elixir or replace our backend with someone else's.
- **Our features don't map.** Roles with permission bits, channel
  categories, a server as one unit with one member list, custom emoji,
  stickers, the soundboard, voice channels: in Matrix these are loose
  collections of rooms, power levels from 0 to 100, and proposals not yet in
  the specification. The apps' visual parity with the web would be rebuilt on
  another data model.
- **The encryption we just built would go.** Matrix encrypts with Olm and
  Megolm. MLS on Matrix is experimental. Everything in [e2ee.md](e2ee.md)
  (one audited crate, the server-ordered sequence, the backup, the account
  key, calls keyed from the group) would be set aside or run beside a second
  system.
- **Metadata.** Who is in which room, and when each person writes, is
  visible to every server in the room.

What Matrix would give is its network: people on other Matrix servers and
its bridges. If that became the goal, the honest path is a **bridge** (an
instance connects chosen channels to Matrix rooms), not a rewrite; section
16.

**Taken from Matrix:** the home instance vouches for its people; each
instance has a signing key that others fetch and remember; requests between
instances are signed, queued and retried; an identity token lets a person
prove who they are to a third party; the rules have a version; an operator
can block an instance.

### Why not "everything through the home instance"

The other way to join a server elsewhere: the app talks only to its home
instance, which relays to the server's instance and keeps a copy to serve
its people.

- Every feature would exist twice: once in the API the apps use, once
  between instances. Channels, roles, threads, polls, emoji, stickers,
  sounds, pins, reactions, search, moderation, voice tokens and uploads, and
  every feature added from then on.
- The server's content would be stored on the instance of every member, as
  in Matrix, with the same weak deletes.
- Voice and files would still go straight to the other instance, or be
  relayed at a high cost.

What it would give: one connection per app, the other instance never sees
the person's IP address, and notifications in one place. Section 16 keeps a
door open for the IP address (a relay mode); section 10 handles
notifications.

## 4. The model: one authority for each thing

Nothing is ever merged between instances, because everything has exactly one
instance that decides.

| Thing | Who decides | Who else holds it |
| --- | --- | --- |
| An account: its name, password, sessions, devices, encryption keys | Its **home instance** | Nobody. Other instances keep a small card: address, display name, picture, account key |
| A server: channels, roles, members, messages, files, voice | The instance where it was created | Nobody |
| A friendship | The two home instances, each for its side | — |
| A direct message or group conversation | Its **hub**: the instance of whoever created it | The other members' instances keep a copy of the encrypted sequence, to serve their own people |

- **Address.** A person is `username@domain`, where the domain is their home
  instance's (`ana@dissonance.com.br`). Inside their own instance they stay
  `ana`. What identifies them for good is the pair (domain, account id): the
  address is how they are shown and found.
- **Domain.** `FEDERATION_DOMAIN`, by default the host of `FRONTEND_URL`
  without `www.`. Once an instance federates, it must not change: every
  address and every remembered key points at it.
- **Guest.** A person using a server on an instance that is not their home.
- **Peer.** Another instance this one talks to.

## 5. Instances: identity and trust

- **Key.** Each instance has an Ed25519 signing key, made the first time
  federation is turned on. The private half is kept in the database,
  encrypted with `DATA_ENCRYPTION_KEY` like the two-factor secrets
  ([security.md](security.md)).
- **Card.** `GET https://<domain>/api/federation/instance` answers, with no
  sign-in: the domain, the protocol versions, the public keys (each with an
  id and its dates), what it accepts (guests, direct messages and with which
  encryption protocol), the software's name and version, and where its
  source code is. It lives under `/api` so every reverse proxy already
  forwards it.
- **Remembered keys.** The first time an instance meets a peer, it fetches
  the card over HTTPS and remembers the key. From then on it accepts a new
  key only if the old one signed it. A key that changes any other way pauses
  that peer and warns the team: it is either a reinstall or an attack, and a
  person has to say which. In `allowlist` mode the operator can paste the
  key's fingerprint when adding the peer, so not even the first contact is
  taken on trust: then only that key, and the keys it signed, are
  remembered.
- **Modes** (`FEDERATION`), like `REGISTRATION`:
  - `off` (default): no card, no requests in or out, no guests.
  - `allowlist`: only the instances the team added.
  - `open`: any instance, except the blocked ones.
- A block list applies in every mode. Blocking, pausing or removing a peer
  ends its guests' sessions, stops deliveries both ways and refuses its
  requests. A guest session is also checked on every request, so one never
  outlives its home being blocked, or federation being turned off.
- A block also holds through a third instance: a group's hub can't bring
  someone of a blocked instance into a group here, nor their lines
  (`DirectGroups.resolve/2`). A group that comes to include them is not
  taken from that hub.
- The team manages peers in the admin panel: add, block, pause, see when
  each last answered, and how many guests and conversations it has here.

## 6. Requests between instances

- **Signed.** Every request carries an HTTP Message Signature
  ([RFC 9421](https://www.rfc-editor.org/rfc/rfc9421)) made with the
  sender's instance key over the method, the full address, the digest of the
  body ([RFC 9530](https://www.rfc-editor.org/rfc/rfc9530)), the time and a
  random number. The receiver refuses one older than five minutes or whose
  number it has seen (kept in Redis for that long). TLS protects the
  transport; the signature says which instance is speaking. Client
  certificates, which MIMI uses, don't fit instances that sit behind a
  reverse proxy.
- **Queued.** What must arrive (a friend request, a conversation's events)
  is written to an outbox table in the same transaction as the change, and a
  worker delivers it, in order for each peer, with growing waits (up to an
  hour) for up to seven days. Each item has an id, so a repeated delivery
  changes nothing. After seven days the peer is marked unreachable and the
  people affected see it.
- **Not queued:** typing and status. They are sent once and forgotten.
- **Limited.** Per peer: requests per minute, body size (the same limits as
  the apps' API), and how much of the queue it may hold. A peer that goes
  over is slowed, not trusted more. A peer's limit is counted only once its
  signature holds, so nobody else can use it up in its name. A request
  whose key has to be fetched first (an instance not known yet, or a new
  key) is limited per address instead, and the answer never says why the
  key couldn't be had.
- **Guarded.** An instance only calls the address a peer's domain gives,
  through the same checks link previews use against requests to private
  networks ([security.md](security.md), section 4): public addresses only,
  the name resolved once, redirects not followed.
- **Versioned.** The routes are under `/api/federation/v1/`. The card lists
  the versions an instance speaks; two instances use the highest they share.

## 7. Joining a server on another instance

The app talks to the other instance itself, as it does with its own. What
federation adds is how it signs in there.

### 7.1 Signing in as a guest

1. The person opens an invite link of instance B, or adds B by its domain.
   Their app reads B's card: B must accept guests, and their home instance A
   must allow B.
2. The app asks A for an **identity token** for B. A answers with a small
   signed document (a JWT signed with A's instance key): who signs (A's
   domain), who the person is (account id, username, display name, picture
   and its hash, account key if they have one), who it is for (B's domain),
   an id, and an expiry two minutes ahead. A gives one only to a signed-in
   session of an account in good standing, and only for a peer it allows.
3. The app sends the token to B. B checks that A is a peer it accepts, A's
   signature with the key it remembers, that the token is for B, still valid
   and never used; then finds or creates the **guest account** of that
   (domain, account id), refreshes its card, and opens a session.
4. With that session the app uses B's ordinary API, websocket, uploads and
   voice. In the server, the person is a member like any other, shown as
   `ana@a.example`.

- A guest session lasts **24 hours**. To renew it the app repeats steps 2
  and 3, without the person noticing. So an account that was suspended,
  deleted or signed out everywhere at home loses its guest sessions within a
  day, even if no message between the instances arrives.
- A also tells the instances it gave tokens for, at once, when it ends a
  person's sessions or account ("end this person's sessions"). The 24 hours
  are the guarantee; the notice is the fast path.
- The token names B, lasts two minutes and works once. A copy of it is
  useless to any other instance, and to B a second time.

### 7.2 What a guest account is, and is not

It is an ordinary account row with a home domain, so everything a server
does with members works unchanged: roles, permissions, bans, timeouts,
automod, mentions, read marks, reports, voice.

It has **no** password, e-mail, two-factor or platform role. And on B a
guest cannot:

- create servers (an operator may allow it);
- have friends or direct messages there: those go through the person's home
  instance (sections 8 and 9), and B's API says so;
- register an encryption device: devices belong to the home instance.

A guest's picture is copied to B when the session is made (fetched through
the guarded client of section 6, re-encoded like any upload), so B's pages
never load a picture from another site. The display name follows the home
account at each renewal.

A server's owner can turn off "People from other instances can join" in
their server. Joining is by invite, as today.

### 7.3 What each side learns

| Who | Learns |
| --- | --- |
| Home instance A | That the person connects to instance B, and when the session is renewed. Not which servers they are in there, nor what they do |
| Instance B | What it learns of its own members inside its servers, the person's IP address included; of the account itself only the card. Not the person's e-mail, friends, other instances or other servers |
| Other instances | Nothing |

A knowing "B" is decision 7. A token that didn't name its audience would hide
it, but then A could neither tell B to end a session nor accept B's request
to notify a phone (section 10), and the list of a person's instances has to
be kept somewhere for their other devices anyway.

**What a home instance can do.** It vouches for its people, so it can also
pretend to be one of them on another instance. This is true of every
federation where a server holds the accounts. It is the same trust a person
already puts in the instance they chose, and the reason to choose it well,
or to run one's own.

### 7.4 In the apps

- **Home keeps the list.** The instances a person connected to, and the
  remote servers in their rail (order and folders, `/api/rail`), are kept by
  the home instance, so a second device shows the same rail.
- **Native app.** It already keeps a list of instances and signs in to one
  at a time. It will hold one home session and one guest session per
  connected instance, each with its own API client and websocket, and show
  all the servers in one rail. Guest tokens go in the system's password
  vault like the home one.
- **Web app** (decided 2026-11-18). A server on another instance opens in
  that instance's own web app, in a tab of its own, not inside the home's
  page. Every web app keeps calling only its own instance, as it always
  has.
  - **From home.** The rail lists the instances the person visits; each
    one, and an invite link of another instance pasted in "join a server",
    opens `/app/federation/go?to=<instance>` at home in a new tab. That
    page asks first when the instance was never visited (it gets the
    person's name, username and picture), then gets a one-time identity
    token and sends the tab to `<its web app>/app/guest#token=…`, with the
    invite code when there is one. The token is in the fragment, which
    browsers never send to a server. The other instance joins that server
    at once only when the person asked for that invite in "join a server"
    at home (home adds `asked=1`); a link alone opens the other instance's
    invite page, which shows the server and asks, as `/app/invite/<code>`
    does.
  - **On the other instance.** `/app/guest` trades the token for a guest
    session, wipes it from the address bar, and keeps the session's token
    in that tab only (`sessionStorage`). Every call to that instance's API
    carries it as `Authorization: Bearer`, without cookies, and the socket
    is the guest one (`/socket/guest`). The tab shows whose instance it is
    and how to go back home; DMs, friends, the calendar and the account's
    settings stay at home.
  - **Renewing.** In the session's last hour, and after it ends or is
    revoked, the tab offers to sign in again through home: it goes to
    `/app/federation/go` there (signed in by home's cookie), which sends it
    back with a new token, to the page it was on.
  - The home session's token still never reaches JavaScript. A guest
    session's does, in its own tab, as the native app's tokens are in the
    app: it lasts at most a day and home can end it at any time.
  - Not chosen, for now: one page at home calling every instance from the
    browser. It shows all servers in one rail, as the native app does, but
    the web app assumes one instance in each of its calls, picture
    addresses and stores, so it means rewriting most of it.
- **On the other instance's side**, for requests from another site (what
  that unified page would need; kept, since they also hold for any page of
  another site):
  - a guest session is only ever accepted from the `Authorization` header,
    never from a cookie, so a foreign page cannot ride on someone's sign-in;
  - `OriginCheck` and the websocket's `check_origin` accept a foreign
    origin only together with a guest token, and only the origin a known
    peer declared in its card;
  - CORS for those routes allows that origin without credentials.
- **Names.** Anyone from another instance is shown with the address
  (`ana@a.example`) wherever a username is shown, and a server from another
  instance shows its domain. Strings come from the catalog, as always.

### 7.5 Voice and files

- **Voice.** B issues the LiveKit token and says which address to connect
  to (the token answer already carries `url`). The app connects to B's
  LiveKit. Nothing between instances is involved.
- **Files.** Uploaded to B and served by B, with its limits and its signed
  links.

## 8. Friends across instances

Between the two home instances, on behalf of their people.

| Message | What it does |
| --- | --- |
| Look up | "Is there a `bruno` here?" by exact username only. The answer is the card (account id, names, picture, account key) or "not found". Someone who turned off requests from other instances is "not found" too |
| Friend request | From Ana (with her card) to Bruno. Bruno's instance applies its own rules (blocks, limits) and shows it like any request, with the address |
| Accept, remove | Each instance updates its side |

- **Declining and blocking say nothing.** A block stays inside the instance
  of whoever blocked. To the other side everything looks like a request that
  was never answered, the same rule as today (it doesn't say there was a
  block).
- Each instance keeps a card of the other person: the same kind of row as a
  guest account (section 7.2), without a session.
- A person can turn off "Friend requests from other instances" in their
  settings. Requests from another instance count against a limit per person
  and one per peer.
- Two people who met in a server on a third instance become friends through
  their two home instances. The third one takes no part.

## 9. Direct messages across instances

The design is [e2ee.md](e2ee.md) with the server's role split in two, after
the model of IETF MIMI.

### 9.1 Always encrypted

A conversation with someone from another instance is end-to-end encrypted
from its first message. There is no plain-text period and no switch.

- Neither instance can read it. Each still sees what e2ee.md section 3
  lists: who, when, sizes.
- What crosses instances is opaque bytes, so the part of the protocol that
  carries content is small, and a bug in it leaks ciphertext.
- If a member has no device that can encrypt, the app says who and stops, as
  today. A group that is not encrypted has to turn encryption on before
  someone from another instance is added.

### 9.2 Hub and followers

- The **hub** is the instance of the person who created the conversation. It
  does what the server does today: numbers every message and commit in one
  sequence, accepts one commit per epoch, keeps the group information and
  the welcomes, and records the facts kept outside the ciphertext (who sent,
  replies, pins, deletes).
- A **follower** is the instance of any other member. Its people's apps talk
  only to it, with the API they use today:
  - what an app sends, the follower passes to the hub and returns the hub's
    answer (the number it got, or "wrong epoch");
  - what the hub accepts, it delivers to every follower, in order (section
    6). A follower applies item *n* only after *n − 1*, and asks the hub for
    what it is missing;
  - the follower keeps a copy of the encrypted sequence, so its people read
    their history, and their devices catch up, even when the hub is away.
- A follower talks only to the hub. Two followers never need to be peers of
  each other; the hub must be a peer of every member's instance.
- **What a hub says is checked against the conversation.** The people an
  item, a call or a group's line names must be in that conversation; an
  item never touches a message of another one; a call rings only its
  members, within limits. People are added only as friends of whoever adds
  them, and their own instance is the one that checks it. Who added them is
  the hub's word only for the hub's own people: for someone of a third
  instance, that person's home signs who they added to which group, the hub
  passes it on, and the instance of the person added checks it
  (`Dissonance.Federation.GroupAdds`). Once someone left, what was signed
  before doesn't bring them back, and when a copy is dropped no other
  instance can host a group of that id there in the hub's place, for as
  long as a statement is valid. A card is renamed
  only by the person's own instance: a hub naming someone of a third
  instance can make their card, never change it.

### 9.3 Devices and keys

- **Device lists and key packages** come from each person's home instance,
  through the hub, and only for people in the conversation or being added
  to it by a friend. Taking key packages is limited per peer and per person.
- **A device list is signed by the home instance** that made it. A person's
  own instance checks that signature before giving the list to their app, so
  a hub cannot invent a device for someone of another instance. The list
  names the person, their account key, their devices and when it was
  signed; a hub passes it on unchanged, and one older than a day is
  refused, so a hub can't keep passing on a list its home replaced
  (`Dissonance.Federation.DeviceLists`). The home's key is the one
  remembered for it, under the same rules as for its requests (section 5):
  a key its card shows later counts only if a remembered one signed it.
  An instance
  can still lie about its own people's devices: that is what the account key
  and safety numbers are for (e2ee.md section 6), and they work unchanged,
  since they compare keys taken from the group, not from any server.
- **Identities in the group.** A device states who it is as `user/device`.
  For someone whose home is not the hub this becomes `user@domain/device`;
  the short form keeps meaning "of the hub's instance", so today's
  conversations need no change. The apps check each member against the
  device list of the right domain. This is a change to the shared crate,
  with cases in `design/e2ee/`.

### 9.4 Files, calls, and the end of a hub

- **Files.** A sealed file is uploaded to the sender's home instance. The
  other instances fetch it once, through the hub's record of which files a
  message holds, and serve it to their own people with their own signed
  links, so an app never fetches from an instance that is not its own and
  the rule "a file's address must be an upload of its own server" stays. A
  copy is ciphertext, bounded in size, and dropped when the message is
  deleted.
- **Deleting** is decided by the hub and relayed. A follower that ignores it
  keeps ciphertext it cannot read.
- **Calls** use the hub's LiveKit. A follower asks the hub for a token for
  its person; the app connects to the hub's LiveKit, with the call key from
  the group as today (e2ee.md section 16). The hub's LiveKit sees the
  person's IP address, and no audio or video.
- **A hub that is gone.** The conversation stops accepting messages. What
  each device already has stays (the local store, the backup). The people
  start a new conversation, on another hub. Moving a live conversation to
  another hub is left for later.
- **Reports.** As in e2ee.md: the reporter's app sends the decrypted text to
  its own instance's team.

## 10. Status, typing and notifications

- **Status** crosses instances only between friends, the rule
  `PresenceVisibility` already applies, and only the status itself (online,
  away, do not disturb, offline). Game activity crosses only for someone who
  shows it. A person can turn off "Show my status to friends on other
  instances".
- Inside a server on another instance, status works as it does today,
  because the app is connected there.
- **Typing** in a conversation is relayed by the hub, sent once.
- **Notifications with the app closed** (the phone's push). The push token
  belongs to the home instance. For a mention or a call in a server
  elsewhere, that instance asks the person's home to notify: the server's
  name and the kind of event, never the text. Only for people who turned it
  on for that instance, and limited per peer.

## 11. Moderation and abuse

- **The instance's team:** the peers (section 5); the guests of each peer;
  blocking one guest by address; limits per peer; and `FEDERATION=off`,
  which cuts everything at once.
- **A server's moderators:** nothing new to learn. Kick, ban, timeout and
  automod act on guests because guests are accounts. A ban holds: the banned
  person's instance has no say and no copy of the server.
- **Reports** about a guest go to the team of the instance where it
  happened, as today. That team can pass a report on to the guest's home
  instance (step 9, `Dissonance.Federation.Reports`); what the home does
  with it is its own decision.
- **Spam.** The limits per person stay, and each peer has limits of its own
  on top. In `open` mode a new peer starts with lower ones.
- **A hostile instance** can make any number of accounts. That is why invites
  remain the way into a server, why friend requests from other instances can
  be turned off, and why `allowlist` exists.

## 12. What is protected, and what is not

**Protected:**

- A server's content never leaves its instance. Nobody else has a copy to
  leak, keep after a delete, or hand over.
- A direct message that crosses instances cannot be read by either of them.
- An instance cannot speak for a person of another instance: it has neither
  that instance's key nor a token made for it.
- A request between instances cannot be forged, changed or replayed by
  someone in the middle.
- An instance that never turns federation on is exactly what it is today.

**Not protected:**

- **A person from their own home instance.** It holds the account and can
  act as the person anywhere (section 7.3). Encrypted conversations are the
  exception: it cannot read them, and a device it invents is caught by the
  account key.
- **Metadata between instances.** The hub and the followers of a
  conversation know who talks to whom, when and how much. A person's home
  knows which instances they connect to.
- **The IP address** of a guest, from the instance they are a guest on, and
  from the hub's LiveKit during a call.
- **Availability.** A server is offline while its instance is; a
  conversation stops while its hub is. Nothing is replicated to survive
  that.
- **What was already delivered.** A person's card on other instances, and
  ciphertext on followers, are deleted on request (an account deleted at
  home tells the peers), but another operator's database cannot be forced.

[security.md](security.md) gets a section with this list when the first step
ships, and the apps say it in plain words where a person connects to another
instance.

**The license.** Federation changes nothing in the AGPL's terms: whoever
runs a modified instance offers its source to the people who use it, and
guests are among them. The card's source field is where an instance says
where its code is.

## 13. Where it lands in the code

| Area | Where | What |
| --- | --- | --- |
| Instance identity, peers, modes | new context `Dissonance.Federation` (`Keys`, `Peers`, `Card`), admin routes and screen | The key, the card, remembered keys, allow and block lists |
| Requests between instances | `Dissonance.Federation.Signature` (a plug and a client), `Outbox` (a table and a worker, like `Reminders.Worker`), the guarded HTTP client shared with `Dissonance.LinkPreviews` | Signing, checking, queueing, limits |
| Guests | `Dissonance.Accounts` (`User` gains a home domain and a home account id; `Session` gains a kind), `Dissonance.Federation.Guests`, `OriginCheck`, `UserSocket`, CORS | Identity tokens, guest sessions, what a guest cannot do |
| Friends | `Dissonance.Friendships`, `Dissonance.Blocks` | Requests to and from another instance, the cards |
| Direct messages | `Dissonance.DirectMessaging`, `Dissonance.E2ee.Conversations` (hub and follower), `Dissonance.E2ee` (device lists and key packages for other instances) | Section 9 |
| Shared crate | `desktop-native/crates/dissonance-e2ee` (`identity`), then the web's package | The domain in a device's identity |
| Native app | `dissonance-core` (`config.rs`, `session.rs`, `api.rs`, `rail.rs`), the rail and the member views | Several sessions at once, addresses |
| Web app | the API client and sockets per instance, the stores, the rail | The same |
| Test stack | a second backend in `compose.e2e.yaml` | Two instances that talk to each other |

## 14. Rules for the implementation

- **No cryptography of our own.** Ed25519, HTTP Message Signatures, JWT and
  MLS, from maintained libraries.
- **One authority.** No code ever merges two instances' versions of
  something. If a design needs that, the design is wrong.
- **Another instance's data is input.** Everything a peer sends is checked
  like something a stranger typed: sizes, types, names
  (`Dissonance.Names`), addresses.
- **Plain text of a direct message never crosses.** The route that accepts
  events from another instance has no field for it.
- **Nothing private in the logs:** not tokens, not signatures' inputs, not
  bodies.
- **Off means off.** With `FEDERATION=off` no federation route answers and
  no request leaves.
- **Failures are visible.** A peer that cannot be reached, a key that
  changed, a message that could not be delivered: the person or the team
  sees it.
- **Everything has a version:** the routes, the card, the token.
- **Tests:** two real backends talking (join as a guest, a friend request, a
  conversation with a commit conflict, a peer that is down and comes back, a
  changed key); shared cases in `design/federation/` (a signed request, a
  token) that a second implementation can check itself against.
- The feature is called **experimental** until someone independent has
  reviewed it, like encryption.

## 15. Order of work

One pull request (or a few) per step, backend first, then native, then web.

1. This document, and the decisions of section 2.
2. **The base:** the instance key and card, the modes, peers and their
   screen in the admin panel, signed requests in both directions, the
   outbox, the limits, the two-instance test stack. Nothing a person can use
   yet.
   **Started:** the backend (`Dissonance.Federation`). The card is
   `GET /api/federation/instance`; other instances deliver to
   `POST /api/federation/v1/inbox` (signed); the team's routes are under
   `/api/admin/federation` (the key, peers, a ping that tests the
   connection both ways, a new key). Tested between two local instances:
   an instance not added is refused, a signed key change is followed at
   once, an unsigned one pauses the peer until its team trusts it. Next: the
   screens in the admin panel and the test stack.
3. **Guests, in the backend:** identity tokens, guest accounts and sessions,
   what they cannot do, the rules for requests from another origin, ending
   sessions, the server's "people from other instances" setting.
   **Built** (`Dissonance.Federation.Guests`), except the rules for requests
   from another origin, which come with the web app (step 5), the first
   client that sends them. Home side: `POST /api/federation/identity-token
   {audience}` (a JWT signed with the instance key, two minutes, once) and
   `GET /api/federation/connections`. Visited side:
   `POST /api/federation/guest-session {token}` answers a 24-hour session,
   in the body only. A guest's username is `name@domain`; their picture is
   copied when it changes. `DissonanceWeb.GuestGuard` answers `403 guest` to
   friends, direct messages, encryption, two-factor, sessions, creating
   servers and editing the profile (only `status`). A server's
   `allow_guests` (on by default) keeps guests from joining; both apps show
   it at the top of the server's Invites to whoever may change the server,
   while federation is on (`/api/me` says `federation`). Ending a
   person's sessions at home queues `guest.revoke` to every instance they
   connected to. Tested between two local instances: join by invite, a
   message, a voice token, and the guest session ending two seconds after
   "sign out of other sessions" at home.
4. **Guests, in the native app:** several sessions at once, joining by an
   invite of another instance, addresses on names, the rail kept by home.
   **Built** (`desktop-native/crates/dissonance/src/federation.rs`): one
   core (store, socket, voice) per instance, the one the person is on being
   the active core the screens read. A guest session runs no encryption,
   game activity or keychain. The home session asks for each guest session;
   the app renews it an hour before it ends and, at sign-in, reopens the
   instances home remembers. The rail shows home's part, then each
   instance's servers under its name; settings, the admin panel and the home
   page always belong to home; one call at a time. A link of another
   instance in "Join a server" connects there first. People from another
   instance show `@domain` under their name in the member list. Not yet:
   the address in message headers (the server sends only the author's
   name), notifications from instances one is not on, push-to-talk in a
   call on another instance.
5. **Guests, in the web app:** the same. **First release:** join a server
   on another instance with the account you have.
   **Started:** the server's part. Each card names its web app's origin
   (`web`); the web apps of the instances this one talks to pass CORS, write
   only with an `Authorization` header, and open the guest socket
   (`/socket/guest`), which takes a guest's token and never a cookie. A
   request from another site is never signed in by the cookie
   ([security.md](security.md), section 4). Messages carry `authorHome`, the
   instance a guest author comes from. Peers' cards are read again every
   hour. **Then the web app**, as decided on 2026-11-18 (section 7.4): a
   server of another instance opens in that instance's web app, as a guest,
   through `/app/federation/go` at home and `/app/guest` there. The rail
   lists the instances visited; an invite of another instance goes the
   same way.
6. **Friends across instances:** look up, request, accept, remove, the
   setting; backend, then both apps.
   **Built in the backend** (`Dissonance.Federation.Friends`, with
   `Dissonance.Federation.Cards`, the account row of a person from another
   instance, shared with guests): the apps' "add friend" takes
   `name@domain` of an instance this one talks to (any other address is an
   e-mail, as before); `GET /api/federation/v1/users/:username` (signed)
   answers the look-up; `friend.request`, `friend.accept` and
   `friend.remove` cross in the outboxes; declining and blocking say
   nothing. `PATCH /api/me {"federatedRequests": false}` turns requests from
   other instances off. A direct message with such a friend answers `422
   remote` until step 7. Tested between two local instances: request,
   accept, the refused DM, removal. The setting is on screen in both
   apps (account settings, under "Nudges"), while federation is on.

7. **Direct messages across instances:** the shared crate (identities with
   a domain), hub and follower in the backend, files, then both apps (which
   change little: they keep talking to their home).
   **Started:** the crate's identities. A credential is `user/device` or
   `user@domain/device` (cases in `design/e2ee/identity.json`), and inside a
   conversation the crate names people as `Identity::person` does (`user`,
   or `user@domain`): the members the server lists, the sender it gives, the
   account keys, safety numbers (a case in `design/e2ee/safety.json`),
   notices. A conversation within one instance is exactly as before.
   **Then the backend** (`Dissonance.Federation.Direct`), for one-to-one
   conversations with text and edits:
   - Opening one with a friend of another instance creates it here (the
     hub) and, in the same request, its mirror there (the follower), with
     the same id; if that instance does not answer, nothing is created.
     It is encrypted from its first message: plain text is refused, and
     the conversation says `e2eeRequired`.
   - On the hub the friend is their card, and their devices are mirrored
     rows of it, read from their home (`GET /api/federation/v1/e2ee/devices`,
     at most every 30 seconds) with their account key. Key packages of a
     mirrored device are asked of its home
     (`POST /api/federation/v1/e2ee/key-packages`), which gives them from
     the second set of key packages a device publishes (`"federated": true`,
     credential `user@domain/device`) whenever the conversation is hosted
     elsewhere.
   - Only the hub's people start or reset the group (`403 hub_only` on the
     follower). What the hub accepts (an item, a new state, a welcome for a
     mirrored device) reaches the follower through the outbox, in order
     (`dm.event`, `dm.state`, `dm.welcome`); the follower keeps the same
     numbers and message ids, and asks the hub for what it lacks
     (`GET /api/federation/v1/dm/:id/events`).
   - What a follower's app sends goes to the hub
     (`POST /api/federation/v1/dm/:id/events`, as that person and device),
     and the hub's answer, or `wrong_epoch`, comes back to the app.
   - Everything an app reads also names people as the conversation does:
     `person` on members and devices, `senderPerson` on items, `you` on the
     conversation's encryption.
   - Not yet: files, deleting and pinning across instances, calls, groups
     with someone of another instance (still refused).
   Tested between two local instances with placeholder bytes (the servers
   read none): request and accept, open, devices, key packages from the
   second set, turning it on, the welcome reaching the follower, a message
   each way, a commit from the follower, and the old epoch refused on both
   sides. **Then the crate**: in a group, a device is who its own leaf
   says (`user@domain/device` in a conversation hosted elsewhere), and
   before it joins, who the server's `you` says; it keeps the second set
   of key packages topped up while its instance talks to others, joins
   from outside under its instance's name, and reads `person`, `domain`,
   `senderPerson` and `you` where the server gives them. The crate's
   in-memory server plays both instances' rules: someone of another
   instance talks both ways, both read the same safety number, and a new
   device of theirs joins from outside under their instance's name.
   **Then the native app**: in a conversation across instances it turns
   encryption on by itself when its person is of the hub (and a message
   waits, with a note, until it is on), and shows people by their account
   here while the engine knows them by the conversation's names (device
   lines, safety numbers, verification). Tested on two local instances
   with real MLS: the engine of the native app on both sides (a message
   each way, the same safety number, no warning), then each side's native
   app as a new device joining from outside and reading, live, what the
   other side wrote. **Then the web app**, the same way (its engine is the
   crate's, through WebAssembly): on by itself on the hub's side, nothing
   to press on the other, a message waits until it is on, and device
   lines and safety numbers show this app's accounts. Tested on the two
   instances: the web app on the follower, a new device, joins from
   outside under its instance's name and reads, live, what the hub's side
   wrote. **Then deleting and pinning**: the hub decides. A follower's app
   asks its own instance as before; the follower asks the hub
   (`POST /api/federation/v1/dm/:id/messages/:message_id`, as that person:
   only a message's author deletes it) and keeps the change once the hub
   agreed. The hub passes what it did to the other followers (`dm.message`),
   and every item it hands out says whether its message is deleted or
   pinned now, so a follower that reads the sequence later learns it too.
   Deleting drops the message's ciphertext on every instance that keeps it.
   The apps change nothing. **Then files** (`Dissonance.Federation.DirectFiles`):
   an app uploads the sealed file to its own instance and names it in the
   message, as before. A follower passing on such a message first offers
   its files to the hub (`POST /api/federation/v1/dm/:id/files`); the hub
   fetches each one from it
   (`GET /api/federation/v1/dm/:id/uploads/:upload_id`, served only to
   that hub, for ten minutes, and of exactly the size offered) and answers
   with its own paths, which the message then names. Every item the hub
   hands out lists its message's files by size; a follower fetches them
   (`GET /api/federation/v1/dm/:id/messages/:message_id/files/:index`)
   before it keeps the item, off the request that delivered it and one run
   at a time per conversation, so the items after it wait and the order
   holds. A file it cannot fetch yet is tried again. Each instance serves
   its copy with its own links, a copy goes with its message, and the
   sender's instance keeps its upload rather than fetching it back. The
   apps change nothing. **Then groups** (`Dissonance.Federation.DirectGroups`):
   a group with friends of other instances is hosted by its creator's
   instance, and each of their instances takes its copy before the group
   exists (`POST /api/federation/v1/dm` with `kind: "group"`; all of them,
   or nothing is made). The same when the first person of another
   instance is added later, which only an encrypted group allows
   (`group_not_encrypted`). After any change the hub sends each follower
   the whole group, with the line it left (`dm.group`), and the instance
   of someone who left too, which drops its copy when they were its last.
   A follower keeps its own people only when they are friends with
   whoever added them (and, when that is someone of a third instance, only
   with what their home signed). Its people change the group through it:
   it asks the hub as them (`POST /api/federation/v1/dm/:id/group`; adding,
   it checks they are friends, which the hub cannot, and signs who adds
   whom), the hub applies its
   usual rules, and the follower keeps the answer. People are named
   between instances by their home and their id there, so someone of a
   third instance is a card on the follower too, and the follower reads
   their devices and key packages through the hub
   (`GET /api/federation/v1/e2ee/devices` takes `domain`). Opening, adding
   and the hub not answering now have their own messages in both apps
   (`remote`, `unreachable`, `dm_conflict`, `group_not_encrypted`); the
   apps change nothing else. A group's picture stays on its hub: changing
   it from another instance is refused. Calls are step 8.
8. **Status and typing** between friends; **calls** in those conversations.
   **Started: typing** (`Dissonance.Federation.Typing`). Someone typing in a
   conversation across instances is told to the others once, never queued:
   a follower tells the hub, the hub its followers
   (`POST /api/federation/v1/dm/:id/typing`, with the person named by their
   home and id there). The apps say "typing" with every key, so another
   instance hears it at most every 3 seconds per person, and when they
   stop. A stop that is lost or overtakes its start would leave it shown,
   so the receiving instance ends it by itself 8 seconds after the last
   start it heard. The apps change nothing. **Then status**
   (`Dissonance.Federation.Presence`). A person's status (online, away, do
   not disturb; offline otherwise, invisible included) goes only to the
   instances where they have friends, and only while "Show my status to
   friends on other instances" is on (`users.federated_presence`, a card in
   account settings of both apps). The game they play goes with it, by
   name, when they show their game activity. Never queued: a change goes
   within two seconds, and every minute each of those instances gets the
   whole list (`POST /api/federation/v1/presence {people, full}`), which
   makes up for anything lost. The receiving instance shows it as one more
   connection of the person's card in `presence:global`, marked `remote`,
   so the apps and `PresenceVisibility` work unchanged; only for cards that
   are friends of someone there. A whole list drops whoever it no longer
   has, and an instance quiet for three minutes takes its people offline.
   **Then calls** (`Dissonance.Federation.DirectCalls`), in a direct
   conversation with someone of another instance. The hub hosts the call
   in its LiveKit with its usual rules (`Dissonance.DmCalls`); a
   follower's apps call, answer, rejoin, decline and leave through their
   own instance as before, which asks the hub as them
   (`POST /api/federation/v1/dm/:id/call`). The hub's answer carries a
   token for its room in which they go by their id at home, so their own
   app knows itself, and LiveKit's webhooks are mapped back to their card.
   The room's address for other instances is `LIVEKIT_PUBLIC_URL`, else
   `LIVEKIT_URL`, else, when that is on a private network, the instance's
   own address (where the web app also reaches LiveKit). Every change of
   the call goes to the follower at once, not queued (a ring cannot wait
   five seconds for the outbox), stamped so a late one never undoes a
   newer one (`POST …/dm/:id/call-state`); the follower tells its
   people's apps in their own ids, rings their phone, and keeps the call's
   line when it is over. While it keeps a call, the follower asks the hub
   every 20 seconds how it is (`GET …/dm/:id/call`); one the hub no longer
   has is over. The call stays encrypted with the key from the
   conversation's group (e2ee.md section 16): the hub's LiveKit sees who
   is in it, and no audio or video. The apps change nothing; in the call,
   the person of the other instance shows with the name the token carries
   and a letter for a picture.
9. **Notifications** through the home instance; passing reports on.
   Notifications of conversations across instances needed nothing new: the
   follower keeps each message the hub accepted as any message, which tells
   its people and their phones. **Mentions in a server elsewhere**
   (`Dissonance.Federation.Notify`): when a message would notify a guest,
   mentions them (by name, or @everyone/@here) and they are not using the
   app there, that instance asks their home to notify them
   (`POST /api/federation/v1/notify {person, kind, server, serverId,
   channelId}`): the server's name and where, never the text. The home
   notifies only when the person turned it on for that instance (a list of
   the instances they visit, in account settings of both apps;
   `federation_guest_grants.notify`, off by default), at most 120 a minute
   from one instance and 10 a minute for one person. Tapping it opens that
   channel through `/app/federation/go`. **Reports of encrypted messages**,
   which every conversation across instances is, now carry their text: the
   reporter's app sends what it read of the copy (docs/e2ee.md section 9),
   marked as theirs in the admin view of both apps. **Passing a report on**
   (`Dissonance.Federation.Reports`): a report about someone of another
   instance can be passed on by this instance's team to the team of the
   person's home (`POST /api/admin/reports/:id/pass-on`, logged, once),
   from the admin view of both apps. It carries the reason and the copy (the
   reported person and their messages by their id there), never who made
   the report nor the files (`POST /api/federation/v1/reports`). There it
   is a report like any other, marked with the instance it came from and
   without a reporter; the same report passed on twice is one, and an
   instance passes on at most 20 an hour.
10. **Hardening:** the protocol written as a specification with its cases,
    the new section in security.md, the operator's guide in deployment.md,
    an independent review. Until then the default stays `off` and the
    feature is experimental. **Done, but the review:** two internal reviews
    (the transport, and conversations across instances) and their fixes;
    device lists signed by their home (section 9.3);
    [federation-protocol.md](federation-protocol.md) with cases in
    `design/federation/` that the backend and a separate implementation in
    Node both check; [security.md](security.md), section 8; and
    [deployment.md](deployment.md), section 5. The independent review has
    to come from outside the project.

Size: steps 2 to 5 are comparable to steps 4 to 6 of encryption; steps 6
to 8 to the rest of it.

**Beside them, the setup wizard** (section 17.3). It is useful without
federation and does not depend on it, so it can be built at any time; it
should exist before the first release of step 5, which is when people start
running instances to reach each other.

## 16. Not part of this (and what could come later)

- **Moving an account** to another instance. The account key of e2ee.md
  section 15 is a key the person holds and no instance can make. A move
  would be a statement signed with it ("I am now `ana@new.example`") that
  friends' instances and the servers' instances accept. It needs every
  person to have that key, which today only comes with the backup.
- **A relay mode** for guests: the home instance carries the guest session's
  requests, so the other instance does not see the person's IP address, at
  the price of the home instance seeing what passes. For people who prefer
  that trade.
- **A bridge to Matrix** (or another network): an instance connects chosen
  channels to rooms elsewhere, as a separate program using the ordinary API.
  It gives reach without changing how instances work.
- **MIMI itself.** Section 9 follows its model so that speaking the standard
  to other messaging services stays possible once it is published.
- **A directory** of public instances and servers.
- **Encryption of server channels**: a separate design, as e2ee.md says.

## 17. Instances at home or on a VPS

The project wants anyone to run their own instance: on a PC or a small
board at home, or on a rented VPS. That is what decision 2 was weighed
against.

### 17.1 Why the direct connection suits small instances

| | Direct connection (decided) | Everything through the home instance |
| --- | --- | --- |
| What a home instance carries | Only its own servers and its people's sign-ins | Everything its people do on every other instance: messages, history, files |
| Disk | Its own content | Copies of every remote server its people are in |
| A home upload of 10 to 20 Mbit/s | Enough for a family or a group of friends | The bottleneck for all of its people, everywhere |
| Home instance off (power cut, PC off, internet down) | Its people keep using servers elsewhere until their guest sessions expire (24 hours) | Its people lose every server, everywhere, at once |
| Code | Each feature exists once | Each feature exists twice (section 3) |

What the other model would have given, hiding a person's IP address from
the instances they visit, matters less here: on an instance at home the
people are usually the same household, and section 16 keeps a relay mode
for whoever wants it later.

A home instance that stays off longer than a day: its people's guest
sessions expire, and they get them back when it returns. Nothing is lost:
the other instances hold their deliveries for seven days (section 6).

### 17.2 What every federating instance needs

Whichever model, other instances must reach this one (to check its tokens,
deliver friend requests, follow its conversations). So:

- **A domain that never changes** (section 4). One's own domain, or a
  dynamic DNS name for a home connection whose address changes. A free
  subdomain can be taken back by whoever lends it, and with it every
  address on the instance.
- **HTTPS on port 443 with a valid certificate.** Caddy, which the
  production stack already uses, gets one by itself.
- **Reachable from the internet.** At home, a port forwarded on the router.
  Many home connections (CGNAT, common in Brazil) cannot receive
  connections at all; then a tunnel to a small VPS, made with WireGuard,
  carries them. Tunnel services that end TLS on their own machines (such as
  Cloudflare Tunnel) see everything that passes, so they are not offered.
- **Voice.** LiveKit needs its UDP ports, or TCP 7881, forwarded the same
  way ([livekit-setup.md](livekit-setup.md)); without them, calls on the
  instance's servers fail for people outside the home.
- **The home's IP address** is visible to everyone who connects to an
  instance at home. The VPS tunnel hides it; the wizard says so.
- **Backups.** The database, and the `.env` with `DATA_ENCRYPTION_KEY`,
  which encrypts the instance key. Losing the instance key makes every peer
  pause this instance ("key changed", section 5) until their operators
  accept the new one.
- **Updates.** Peers refuse protocol versions they no longer speak, so an
  instance left without updates for long drifts out of the federation.

### 17.3 The setup wizard

A program that sets up an instance with these practices, so that nobody
has to read this page to get them right. Its design is
[setup-wizard.md](setup-wizard.md); in short:

- **Run on the machine, from the terminal** (`dissonance setup`). Not a page
  served by a fresh install: an instance on the internet waiting to be set
  up is the race that the setup code exists to stop
  ([security.md](security.md), section 1).
- **Asks** where it runs (a PC at home, a small board, a VPS), the domain,
  who may register, and whether and how it federates (`off` by default).
- **Checks**, and explains each failure: the domain points at this
  machine; ports 443 and LiveKit's are reachable from outside (through a
  check the person chooses to run, since it tells the checker the address);
  memory and disk; an address behind CGNAT, and then offers the VPS
  tunnel.
- **Writes** the `.env` with new secrets of the right length (the backend
  refuses short or development ones), `compose.prod.yaml`, the Caddy and
  LiveKit configurations, and a daily backup of the database and `.env`,
  encrypted, to a place the person chooses.
- **Starts** the stack and shows the setup code for the first account.
- **Platforms:** Linux with Docker or Podman first; Windows through WSL;
  small ARM boards need images built for arm64 as well.
- It never sends anything anywhere unless asked: no telemetry, no account
  with the project.
