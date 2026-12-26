# Dissonance security

**English** · [Português (Brasil)](pt-BR/security.md)

What protects the server and the users today, where it lives in the code and
what must be configured in production. Reviewed in November 2026.

If you change any of these rules, update this page in the same PR.

Found a problem? [SECURITY.md](../SECURITY.md) says how to report it.

---

## 1. Accounts and sessions

**Signing in**
- Username and password (`/auth/password/*`). The password is stored with
  **Argon2**. A user that doesn't exist also costs one Argon2
  (`Argon2.no_user_verify/0`), so the response time doesn't reveal who exists.
- Google: the button is hidden in production (`GOOGLE_LOGIN_ENABLED` not
  set). A new Google account follows the same registration rule as a password
  account.
- Accounts that only had Google set a password through the link sent by e-mail
  (`Dissonance.Accounts.PasswordRecovery`). The link is valid for 60 minutes,
  is single-use, and only its hash is kept in the database.
- **Two-factor** (`Dissonance.Accounts.TwoFactor`, 9.7): an authenticator app
  (TOTP, RFC 6238, 6-digit codes every 30 s).
  - Turning it on asks for the password again and a first code from the app.
    It produces 10 single-use backup codes, stored only as hashes and shown
    once.
  - The secret is encrypted in the database with its own key,
    `DATA_ENCRYPTION_KEY`, separate from `SECRET_KEY_BASE`. A copy of the
    database alone doesn't give the codes. To change the key, the old one goes
    into `DATA_ENCRYPTION_OLD_KEYS`; each secret is encrypted again with the
    current one when it is used. Without `DATA_ENCRYPTION_KEY`,
    `SECRET_KEY_BASE` is used, as before.
  - With two-factor on, every password login asks for the code, **in the
    native apps too**: they receive the step in the response (`challenge`),
    since they have no cookie. A browser that passed is trusted for 30 days,
    as after the e-mail code, and two-factor replaces that code.
  - Each app code is valid once (the accepted 30 s step is stored), and the
    tolerance is one step on each side.
  - Turning it off and generating new backup codes ask for a current code. The
    admin sees whether it is on, never the secret.
  - For someone who lost their phone and backup codes: an **admin** (the
    `staff` team cannot) turns off two-factor for the account (`DELETE
    /api/admin/users/:id/2fa`), only for accounts below their own level. The
    action goes into the admin log and the person gets an e-mail about it, so
    a fake request doesn't go unnoticed. Check who is asking before turning it
    off.
  - Attempts: the same limit as the login codes, and 5 wrong codes end the
    step.
  - A team role (staff, admin) only goes to an account that already has
    two-factor on (`Accounts.set_role/3`, `platform_two_factor`). The role's
    powers need it anyway, and turning it on asks for the password only: an
    account given the role first was one step from those powers for anyone
    who had its password (where there is no e-mail code, or with access to
    the mailbox). Accounts made team before this, and one whose two-factor an
    admin turned off, are still in that state until they turn it on.
- **New device** (`Dissonance.Accounts.DeviceChallenge`): with the right
  password on a device the account doesn't know, the login asks for a 6-digit
  code sent by e-mail. This applies to **every client**: browser (the device
  cookie), native apps (`device` in the body) and anything else. Before, a
  request with no `Origin` and no `device` (e.g. `curl`) got in with the
  password alone. Native apps up to 0.9.0 don't send `device` and now land on
  this step.
- **A device stops being trusted** when its access is ended from elsewhere,
  because a trusted device plus the password signs in with no code. Each
  session records the device it was opened from (`sessions.device_hash`, the
  hash, never the secret), and:
  - signing a session out in Settings › Sessions forgets that session's
    device;
  - "sign out everywhere else" forgets every device but the one doing it,
    including devices with no session left;
  - an admin revoking access, a suspension and a password reset forget all of
    them;
  - turning two-factor on forgets all but the device it was turned on from, so
    a device trusted by an e-mailed code doesn't skip the app's code.

  Logging out of your own browser keeps it trusted. Before, only a password
  reset ended a device's trust: a device signed out from elsewhere came back
  with the password alone, also after two-factor was turned on. Sessions from
  before this have no device on record: signing one of them out doesn't
  forget its device ("sign out everywhere else" does).
- Native apps: the login in the browser ends in a single-use code, with PKCE
  and a 2-minute validity (`Dissonance.Accounts.NativeAuth`), exchanged for the
  token at `/auth/desktop/exchange`. The old mode, in which
  `/auth/desktop/google` with no parameters sent the session token to
  `dissonance://auth?token=…`, was removed: any app that registered that scheme
  would receive the token.
- The native desktop app takes no token from a `dissonance://` link: a link
  only brings its window up (`dissonance-core/src/single.rs`). Sign-in ends
  on a loopback listener that answers only a request the app itself made
  (`dissonance-core/src/login.rs`). Up to 0.25.0 it still accepted
  `dissonance://auth?token=…`, which the server no longer produces: any web
  page could sign the app in to an account of its choosing, ending the
  session it had and replacing the saved one.
- After a Google login on the web, the redirect goes to the configured address
  (`GOOGLE_REDIRECT_URI` or `FRONTEND_URL`), never to the request's
  `X-Forwarded-Host` (which would become an open redirect).

**Registration** (`REGISTRATION`)
- `invite` (default): only e-mails on the allow list (`allowed_emails`) or with
  an account invite.
- `open`: anyone. `closed`: nobody.
- `SERVER_INVITE_SIGNUP=on` (off by default) lets the invite link of a chat
  server create an account too, already in that server
  (`Accounts.server_invite_signup?/0`). It hands the choice of who gets in
  from the instance's admins to **whoever may create invites in any server**,
  and anyone with an account can create a server. The links that already exist
  count, and by default they never expire and have no use limit: one posted in
  public opens the instance to everyone until somebody revokes it. Someone
  banned from a server can come back through its link with a new account.
  An invite made by a guest of another instance, or by somebody suspended,
  creates no account. The member's page shows who invited them. It has no
  effect with `closed`, on the first account, or on Google sign-in.
- **First account** (empty database): it becomes the owner of the instance and
  needs the **setup code** that the backend writes to the log on startup
  (`[Accounts] No accounts yet …`), in the invite code field
  (`Accounts.setup_code/0`). The code is an HMAC of `SECRET_KEY_BASE`, so it
  is the same after a restart and isn't stored anywhere. Without it, whoever
  found a new installation before the owner would keep it.
- `FIRST_ADMIN_EMAIL` gets in through Google without an invite. An arbitrary
  Google account no longer gets in just because the database is empty: before,
  it got in as a member, and the real owner, registered later, never became
  the owner. In `open` mode the first Google account still got in, until now.
  An e-mail on the allow list does get in, since an admin (or the operator)
  put it there.

**Sessions**
- Random token. The database stores only its SHA-256 (`Dissonance.Accounts`).
  Valid for 30 days (`SESSION_MAX_AGE`).
- Web: `HttpOnly`, `SameSite=Lax` cookie and, in production, `Secure`
  (`config/prod.exs`). Native apps: `Authorization: Bearer`.
- The token never reaches the web's JavaScript: `/api/me` doesn't
  return it, the login only returns it to clients that aren't browsers (no
  `Origin`) and the websocket gets in through the cookie. The socket reads the
  session without a CSRF token (`check_csrf: false`); what blocks other sites
  is `check_origin`.
- A guest of another instance never opens the members' socket (`/socket`),
  with its token or a cookie: it has its own (`/socket/guest`). Before, the
  token in `?token=` was taken.
- The one exception is a guest of another instance (section 4 and
  [federation.md](federation.md), 7.4): their guest session's token lives in
  that tab's `sessionStorage` and goes as `Authorization: Bearer`, because
  this instance never gives a guest a cookie. It lasts at most a day, the
  person's home can end it at any time, and it can do only what
  `GuestGuard` lets a guest do. The person's home session stays in its
  `HttpOnly` cookie.
- Signing out, "sign out of all devices" and the admin revoking access delete
  the session **and** drop the websockets opened with it.
- **A phone's push token lasts as long as the session that registered it**
  (`push_tokens.session_id`, `Dissonance.Push`). A push shows the author's
  name and the start of the message on the phone's screen, so:
  - when the session ends, however it ends, the token's row goes with it;
  - a token whose session expired, or of a suspended account, gets nothing.

  Before, the token belonged to the account only: a phone signed out from
  elsewhere, or whose access an admin revoked, went on getting message
  previews. Tokens from before this have no session. They keep working until
  the app opens again (it registers the token on every start, now with its
  session), for one session's lifetime at most, and are removed when any
  session of the account is ended from elsewhere.
- **Settings › Sessions** (9.7): lists where the account is signed in. It
  shows the device or browser, described from the `User-Agent` on the server
  (`Accounts.UserAgent`), when it signed in and when it was last used
  (`last_seen_at`, written at most every 5 minutes). It doesn't show IP or
  location. You can sign out of one session (except the current one, which is
  "Sign out") or of all the others; both actions drop their websockets.
- **Blocking** (`Dissonance.Blocks`, 9.7): blocking someone ends the
  friendship or the pending request between the two. With that, DMs and
  nudges, which require friendship, end too. Friend requests are refused in
  both directions, with the usual refusal (it doesn't say there was a block).
  The blocked person doesn't see this anywhere. In shared servers, the clients
  hide the blocked person's messages, and the server doesn't notify the one
  who blocked: no unread marks, mentions or push for their messages, and no
  push when they start a call (`Blocks.without_blockers/2`).

**Attempt limits** (`DissonanceWeb.AuthRateLimit`)

| What | Limit |
| --- | --- |
| Login, per IP | 20 per minute |
| Login, per account (from any IP; username and e-mail count together) | 10 every 5 minutes |
| Registration, per IP | 10 every 10 minutes |
| Password recovery, per IP | 20 every 10 minutes |
| Recovery e-mails, per address | 3 per hour |

- A device the account already trusts (the device cookie in the browser, the
  native apps' `device`) doesn't count toward the per-account limit. This way,
  someone guessing the password doesn't lock the owner out of their own
  computer or phone. The per-IP limit still applies to everyone.
- The IP is the visitor's (`DissonanceWeb.ClientIP`). In production the request
  goes through the frontend's Caddy, which puts the IP in `X-Forwarded-For`,
  and the backend only trusts it with `TRUST_PROXY=true`. Without that,
  all users would share the same IP and a single one would lock everyone's
  login.
- Even with `TRUST_PROXY=true`, `X-Forwarded-For` only counts when the request
  comes from a local or private-network address (the proxy's container or the
  host). A request that reaches the backend's port directly from the internet
  (`PUBLISH_IP` left at `0.0.0.0`) doesn't choose its own IP through the
  header.
- The counts are kept in Redis (`Dissonance.RateLimit.Storage`): a backend
  restart doesn't reset them, and several instances would share the same ones.
  If Redis goes down, each backend goes back to counting in its own memory
  until it returns.

---

## 2. Who can access what

**Servers and channels**
- Permissions per role, as bits (`Dissonance.Servers.Permissions`). The backend
  checks the permission on every action, through the API and the socket. What
  the app shows or hides is only a convenience.
- Role hierarchy:
  - a role is only given or taken away by someone above the one receiving it;
  - nobody hands out permissions they don't have;
  - nobody touches the role of someone at the same level or above.
- Invites, roles and categories only apply inside their own server.
- An invite link (`/app/invite/<code>`) shows the server and joins only when
  the person says so. It used to join as the page opened, so any site could
  send someone signed in there and put them in a server. The native app
  joins only from its join dialog. The same goes for an invite of another
  instance (`/app/federation/go?…&join=<code>`): it opens that instance's
  invite page, which asks, unless the person typed it in "join a server" at
  home, which is the asking.
- A server's icon can only be a file stored by this server (`/uploads/...`),
  like a group's. Before, any address was taken, and every app that showed
  the server fetched it: a way to learn the members' addresses. An icon set
  before stays until it is changed.
- Through the socket, editing, deleting, pinning, reacting and replying only
  apply to messages of the channel that was joined. Pinning requires
  "manage messages".
- A kick, a ban or leaving closes the channels open in that server right away
  and removes the person from calls. They also stop following the
  server's threads (`Threads.forget_member/2`), and a thread's message goes
  only to followers who are still members (`Threads.audience/3`). Before,
  someone who followed a thread kept getting its messages after leaving.
- **Timeout** (`Servers.timeout_member/4`): until the set time, the person
  reads but doesn't send (socket and REST), doesn't edit what they wrote,
  doesn't react, doesn't create or vote in the server's polls, doesn't start
  a thread nor rename or archive one, and doesn't get a voice token. Before,
  editing and threads were left open. Someone who was in
  a call leaves it right away. Everything is checked in the database on each
  action, so it applies even to connections already open. It ends on its own.
  Same level rule as the kick.
- The ban list (with the reason) and unbanning require "Manage members".
- `Dissonance.ChatAccess` is the single place that answers "does this user see
  this chat?" for polls, reminders, search and focus mode, and "may they
  write in it?" (`can_write?/3`) for polls: creating one, suggesting an option
  and commenting need what a message needs, "Send messages" in a server and
  the friendship in a direct message. Voting does not, like a reaction.
  Before, seeing the chat was enough.

**Direct messages**
- One-to-one conversation: only friends can open a new conversation and only
  friends can send.
- Removing the friendship closes sending for both sides. The history stays
  readable.
- A conversation is opened by the other person's id only (`POST /api/dm`).
  It also took an e-mail, and "not found" against "not friends" told anyone
  whether an address had an account here.
- A friend request (`POST /api/friends/requests`) takes a username, a user id
  or, with federation on, `name@instance`. It took an e-mail too, with the
  same leak: an unknown address answered "not found" and a registered one got
  the request. An e-mail now answers like an unknown user.

**Group DMs** (9.14, `Dissonance.DirectMessaging`)
- Up to 10 people. You can only add a **friend of yours**: nobody is put into
  a group by a stranger. Someone who blocked you (or was blocked) is no longer
  a friend, so they can't add you.
- Inside the group, **every member writes**, whether or not they are friends
  with the others. It is the only place where a message from a friend of a
  friend arrives. Those who don't want it leave: leaving is always allowed.
- Messages from someone you blocked: the server doesn't notify (no unread
  marks or push, `Blocks.without_blockers/2`) and the clients hide them, as in
  servers.
- Only the owner removes another person. Any member adds friends, renames and
  changes the icon. When the owner leaves, the member who has been there the
  longest becomes the owner; when the last one leaves, the conversation and
  the messages are deleted.
- Someone who left or was removed loses access to the history right away: the
  routes check membership on each request, and the websocket open on the
  conversation is closed by the server (`DmEvents.removed/2`).
- The group icon can only be a file stored by this server (`/uploads/...`),
  like attachments.
- The status of a member who isn't your friend and doesn't share a server with
  you doesn't appear (the presence rule, below).
- Old apps don't see groups: `GET /api/dm` only returns them with
  `?groups=true`, and group messages use their own event (`new_group_dm`).

**Presence**
- `presence:global` is a single topic, but each connection receives only those
  it can see: itself, friends and people who share a server. The rule is the
  same as the profile's (`Dissonance.PresenceVisibility`).
- This applies to the initial state, to each update and to `/api/presence`.
  Status in friend requests and DMs too.
- The client doesn't choose what it publishes:
  - the voice room must be a channel it can join;
  - "muted by the server" comes from the database;
  - name and picture come from the saved profile.
- The game only appears with "Show game activity" turned on.
- The game's icon (`GET /api/users/:id/game-icon`) follows the same rule.
  Before, anyone signed in could ask for anyone's icon of a game they named,
  and learn whether that person plays it.

**Instance admin**
- `/api/admin/*` requires `role == "admin"` (`RequireAdminPlug`).
- Everything the admin changes is recorded in `admin_logs`: promoting,
  revoking access, the e-mail list and registration invites, with who did it,
  to whom and from which IP. `GET /api/admin/logs` lists the last 200 entries.
  If the admin's account is deleted, the entries stay, without the author.
- A platform admin can enter a server hidden. Then they are in no count and
  no list of it: members, each role's count, the calendar's server size and
  the people an event can invite. Before, the role counts and the calendar
  showed them.
- The admin sees the user list and the metrics. They don't read conversations
  through the API, but whoever has the database can read every message
  outside an end-to-end encrypted conversation (see section 6).

**Hosting plans** (where the instance charges, `docs/hosting-plans.md`)
- Only the owner makes a server a paid one. Before, any member could: a paid
  server's member limit is its seats, so one member paying for 5 seats locked
  a free server of 5 (limit 20) at 5 until the paid period ended, and the
  owner could not cancel it. A member adds seats to a server already paid.
- A paid server keeps the paid plan only while its seats cover its members
  (`Plans.seats_short/1`). Before, the seats were checked when a checkout was
  made and never again: 20 seats, then 1 more, with the 20 cancelled, kept a
  server of 20 paid for the price of one, and so did a checkout paid after
  the server grew.
- A paid server's member limit is never below the free plan's
  (`Plans.limits/2`: the larger of its seats and the free limit). Before,
  once the owner's own seats ended, a supporter's 5 seats kept a server of 5
  paid with a limit of 5 (the free plan's is 20) until their paid period
  ended, and the owner could not cancel them. Supporters may still keep a
  server paid; their seats only add room.

**API responses**
- A person's e-mail doesn't appear to others: friends, DMs and members show
  the username.
- The e-mail only appears to the person themselves and to the admin.

---

## 3. Uploaded files

- **Type:** only the list in `Dissonance.Storage` (images, video, audio, PDF,
  text, zip). SVG, HTML and executables are refused. The saved extension comes
  from the server, never from the name that was sent.
- **Message attachments** (channel and DM): only files stored by this server
  (`/uploads/<name>`), of an accepted type and within the limit. Never an
  outside address (tracking image) or a `javascript:` link. The DM ones always
  come out in the same format (`DirectMessage.clean_attachment/1`).
- **Your own app sounds** (`Dissonance.AppSounds`, `POST /api/me/sounds`):
  only MP3, Ogg or WAV, recognized from the file's first bytes (the type the
  client sends is ignored), up to 1 MiB and 32 per person. Deleting one
  removes its file at once.
- **Name and path:** each file gets a random name, with nothing coming from
  the user, so there is no way to write outside the folder.
- **Images:** they are decoded and rewritten on the server
  (`Dissonance.ImageOptimizer`). A file that isn't a real image fails. The
  longest side is capped at 2048 px, and EXIF and GPS are removed. GIF and
  animated WebP pass as they are.
  - The original is kept when the WebP would not be at least 10% smaller,
    but only when it has no metadata (EXIF, XMP, IPTC). Before, a photo in
    that case was stored as sent, with the place where it was taken.
- **Size:**
  - images up to 10 MB and other files up to 25 MB (`Dissonance.UploadLimits`,
    `MAX_IMAGE_UPLOAD_BYTES` and `MAX_UPLOAD_BYTES`);
  - measured on the received file, not on what the client says;
  - a `Content-Length` above the limit is refused before the body is read.
- **When serving** `/uploads` (`DissonanceWeb.UploadHeaders`):
  `nosniff`, a CSP with `sandbox` and `Content-Disposition: attachment` for
  anything that isn't image, video or audio. A file never runs as a page on
  the app's domain.
- The files are kept on the server's disk (`backend/priv/static/uploads`),
  with an optional copy in an S3 bucket.
- **Unused files** (`Dissonance.UploadSweeper`): deleting a message (channel
  or DM) removes its attachments and previews. Every 6 hours, a file in the
  folder that is more than 7 days old and that no database column mentions
  (`uploads/<name>`) is deleted, along with the copy in S3. The whole database
  is scanned instead of a list of fields, so a new feature that stores a
  file's address is already protected. `UPLOAD_SWEEP`: `report` (default, only
  writes to the log how many would go), `delete` or `off`. Subfolders
  (`desktop/`) are never touched.
- **Clips of a live** (`Dissonance.ClipExpiry`): an attachment sent with
  `"expires": "1d"` is deleted a day later, with its file (the private copy
  and the upload it came from). Whoever sends the message chooses the file and
  that it expires, and any upload can be attached, so a file goes only when no
  other database column mentions it (`UploadSweeper.referenced/1`, asked after
  the expired attachments are removed). An avatar, an icon or a file of
  another message attached as a "clip" stays. An attachment's `id` is taken
  from the client only when it is the id of the upload its own `url` points to
  (`Attachment.own_id/1`): before, any id was accepted, and the upload with
  that id was deleted along with the clip.
- **Signed links** (`Dissonance.AttachmentLinks`, in progress): message
  attachments live in `/uploads/a/`, served only with a signed link that is
  still valid (`DissonanceWeb.PrivateUploadPlug`; 403 `link_expired` outside
  that). The folder is recognised the way the file server opens it, not as the
  request spells it: `/uploads/%61/<file>` (the file server decodes `%61` to
  `a`), another letter case or a trailing dot get the same check, and only the
  plain spelling can carry a valid signature. Before, the encoded spelling
  skipped the check and opened the file without a link. The link is valid until the end of the next UTC day (24 to 48 hours)
  and is the same all day; the database stores only the path, and the
  signature is made on the way out (REST, websocket, GIF library, reports).
  `POST /api/attachments/links` gives new links only for files of messages the
  person can read. Someone who already has a valid link (for example, kicked
  today) opens the file until it expires.
- **`SIGNED_ATTACHMENTS=true`** (`Dissonance.PrivateAttachments`): when a
  message is sent, each `/uploads/<file>` attachment gets a new name in
  `a/` (a hard link to the same bytes; a copy where that isn't possible). The
  file is never moved: anyone can attach a public upload, including someone's
  avatar. Once the message is saved (channel, thread, DM, encrypted DM), the
  public original is deleted when nothing else mentions it (`UploadSweeper.referenced/1`):
  every reader gets the attachment's id, which is the original's name, and
  could otherwise open `/uploads/<id>.<ext>` without a signature after losing
  access. Originals left by messages sent before this change are removed by
  the `UploadSweeper` (which also cleans `a/`) only with `UPLOAD_SWEEP=delete`.
  On startup with the option on, old messages (channels, DMs and the copies in
  reports) get the private name once. A signed link that leaves a message (a GIF from the server's library
  sent in the text, or saved to favorites) becomes a public copy, so it keeps
  working. Avatars, emoji, stickers, sounds and icons stay public.
- The web renews an attachment link ten minutes before it expires, or when the
  file doesn't load, through `POST /api/attachments/links`
  (`frontend/src/lib/attachmentLinks.ts`). Each link is requested only once,
  so a file the person can no longer see doesn't loop.

---

## 4. HTTP requests and websocket

**Size** (`DissonanceWeb.RequestSizePlug`)
- On every route, a body above the limit gets a 413 before it is read: the
  largest upload plus the framing, about 26 MB.
- Only `POST /api/desktop/releases` accepts up to `MAX_REQUEST_BYTES` (300 MB,
  for the installers).
- JSON, forms and the text fields sent with a file: up to 1 MB. A body with no
  size (chunked) gets a 411.
- Websocket frames: up to 1 MB.

**Origin: CSRF** (`DissonanceWeb.OriginCheck`)
- `POST`, `PUT`, `PATCH` and `DELETE` with an `Origin` from another site get a
  403, even with the session cookie. This also stops a form on another site
  from logging in to the attacker's account (login CSRF).
- Accepted addresses: `FRONTEND_URL`, with and without `www.`.
- Requests **without** `Origin` pass: native apps, the release workflow and
  the webhook. They aren't browsers and use a token or a signature, not a
  cookie.
- The websocket accepts only these same origins (`check_origin`, in
  `config/runtime.exs`).
- The websocket only opens with a valid session (the cookie on the web,
  `?token=` in the native apps, `DissonanceWeb.UserSocket`). Before, with no
  session, it opened without a user and only the channels refused the join.
- A request whose `Origin` is another site is never signed in by the
  session cookie, reads included (`AuthPlug`): only an `Authorization`
  header counts for it.
- Federation ([federation.md](federation.md), only with `FEDERATION` on):
  the web apps of the instances this one talks to (the `web` origin of their
  cards) pass CORS, and `OriginCheck` lets their writes through only with
  a guest session's token in `Authorization` (before, any `Authorization`
  header, which opened the routes that need no session to those pages).
  Their pages open the guest socket
  (`/socket/guest`, `DissonanceWeb.GuestSocket`), which takes a guest
  session's token and never a cookie; `/socket` keeps accepting this
  instance's pages only. A guest session is never accepted from the cookie.

**Per-user limits** (`Dissonance.RateLimit`, `DissonanceWeb.Throttle`)

| What | Limit |
| --- | --- |
| Messages (channels and DMs together, websocket or REST) | 10 every 10 seconds |
| Message edits | 20 per minute |
| Reactions (adding and removing) | 20 every 10 seconds |
| Friend requests | 20 per hour |
| Uploads | 30 per minute |
| Servers created | 10 per hour |
| Server invites created | 30 per hour |
| Group DMs created | 10 per hour |

- Refused: REST gets a 429 with `Retry-After` and
  `{"error": "rate_limited", "retry_after": seconds}`; on the websocket the
  reply is `{reason: "rate_limited", retry_after}`. Nothing is written.
- Channel **slow mode**: the server now enforces it (before, only the field
  existed). One message every `slowmode_seconds` per person; the reply is the
  same with `"slowmode"`. The owner and those who can manage channels or
  delete messages don't wait.
- The numbers are changed through `config :dissonance, Dissonance.RateLimit`
  and are kept in the same Redis as the login limits.

**Link previews** (`Dissonance.LinkPreviews`)
- The server fetches the page, never the apps: the reader's IP doesn't reach
  the link's site. The preview image also goes through the server
  (`/api/link-previews/image`), and only with a URL signed by it (HMAC with
  `SECRET_KEY_BASE`); the route can't be used to fetch anything else.
- **A picture linked in a message** (`https://…/x.png`) goes through the same
  route: each message carries its image links already signed (`images`,
  `LinkPreviews.image_links/1`), and the apps show those. Before, every
  reader's app fetched the picture from its site, and whoever posted the
  link learned the readers' addresses. Kept direct: GIPHY's and KLIPY's
  hosts, which the GIF picker loads from anyway. Both apps read the host
  the way the browser or the HTTP client connects to it (WHATWG URL
  parsing), so `https://media.giphy.com:x@evil.example/…` or
  `https://evil.example\.giphy.com/…` count as evil.example; the native
  app also never fetches directly a link with a user name or password. An
  image link without a signed address (an encrypted message, whose text the
  server doesn't have) shows only as a link.
- Against SSRF:
  - only http(s), on ports 80, 443, 8080 and 8443;
  - the name is resolved once and all the addresses must be public (no
    loopback, private networks, link-local, CGNAT, multicast, documentation
    ranges, cloud metadata or IPv6 that embeds IPv4). The connection goes to
    the address already checked, with the real name only in `Host` and in
    TLS, so DNS can't change the answer between the check and the connection;
  - redirects followed by hand, at most 3, each one checked;
  - 5 s in total, up to 2 MB of HTML and 5 MB of image (PNG, JPEG, GIF or
    WebP; never SVG); no cookie sent.
- Up to 3 links per message; links inside code or written as `<…>` don't
  generate a preview. Each URL is cached for one day in Redis.
- The author can remove the previews from their own message
  (`suppress_embeds`).

**Outside checks for self-hosting** (`Dissonance.SelfhostCheck`,
`/api/selfhost/*`): public, so `./dissonance setup` on another machine can
ask, with the person's consent, the address it calls from and whether its
domain answers from outside (docs/setup-wizard.md, decision 4). Off with
`SELFHOST_CHECKS=off`.
- `GET /api/selfhost/ip` answers the caller's own address, nothing else.
- `POST /api/selfhost/reach {domain}` connects only when every IPv4 address
  of the domain is the caller's own, and public: it can't be pointed at
  anyone else's machine. Then exactly two things: an HTTPS request to
  `/api/health` through the federation's guarded client, pinned to that
  checked address (the certificate verified), and a TCP connection to port
  7881. The answer is a short word for each (`ok`, `refused`, `timeout`,
  `certificate`…), never what the other side sent.
- 30 an hour per IP, and nothing about the caller is kept beyond that
  counter.
- On the other side, `./dissonance` does not trust what this route answers
  (docs/setup-wizard.md, decision 4): one value per answer, a narrow set of
  characters, an address only when the whole value is one, and `.env`
  rewritten without a sed program. Before, an answer of several lines passed
  the address check with one good line: the rest went into `.env`, and on
  `restore` into a `sed` program run as root (GNU sed's `e` ran it as a
  command). Whoever controlled the checking instance could do that to anyone
  setting up or restoring with the outside checks on.
- `./dissonance restore` hands the backups' passphrase and the S3 secret to
  the backup container by name (`-e NAME`), from the command's environment
  (`read_backup`). Before, they were on its command line, where any user of
  the machine could read them in `ps` while the backup was read.

**CORS:** only `FRONTEND_URL`, with credentials (`DissonanceWeb.Endpoint`).

**Headers** (`frontend/Caddyfile`)
- 1-year HSTS, `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`,
  `frame-ancestors 'none'` and `Referrer-Policy: strict-origin-when-cross-origin`.

**Resend webhook:** the signature (svix) is checked with
`RESEND_WEBHOOK_SECRET`. Old events or events with a wrong signature are
refused.

**Database:** every query goes through Ecto, with parameters. The message
search escapes the `LIKE` wildcards.

**Logs:** production logs at the `info` level, without the request parameters
(Phoenix only shows them at `debug`). The websocket connection, however, is
logged at `info` with the parameters, and the native app gets in with
`?token=`. That is why `filter_parameters` (`config/config.exs`) hides
`password`, `token`, `secret`, `code`, `code_verifier`, `challenge` and
`device` (any key that contains one of them). Until that fix, the native
app's session tokens went to the backend log. Tokens, passwords and codes are
not logged. The Google login records the e-mail of whoever signed in.

---

## 5. Clients

**Web**
- React escapes all text. There is no `dangerouslySetInnerHTML` in the app.
- A file of an encrypted message is shown with a type from a fixed list
  (raster pictures, audio, video) or as an opaque download
  (`frontend/src/e2ee/fileTypes.ts`). Its type comes from the sender, inside
  the ciphertext, so the server's upload rules don't reach it. Before, a file
  sent as SVG became a `blob:` of the app's origin that ran its script when
  opened in a new tab.

**Electron (retired)**
- 0.4.2 was the last version. Installed copies keep working but get no
  updates, so a flaw found in the shell stays there: the native app
  replaces it.
- `contextIsolation`, `sandbox` and `webSecurity` on; `nodeIntegration` off.
- It only navigates inside the app's address. The rest opens in the system
  browser, and only `http`/`https`.

**Native (`desktop-native/`)** and **mobile (Capacitor)**
- The native app uses the Bearer token, stored in the system's password vault
  (keyring).
- "Start with Windows" (the app's setting and the installer's box) writes the
  app's path quoted in the Run key. Unquoted, a path with a space
  (`C:\Users\Ana Maria\…`) is tried piece by piece, `C:\Users\Ana.exe`
  first. The app rewrites a value from before once at start.
- The native app's log file (`dissonance.log`, what "Report a problem"
  attaches) never holds what a command carries. A command, which is what the
  person typed on its way to the core, prints as its name only
  (`dissonance-core/src/cmd.rs`). Up to 0.25.0 a command dropped while the
  connection was down was logged whole: message text (also of encrypted
  conversations), passwords, the recovery key of the encrypted backup, a
  channel's passphrase. When it starts, the app cuts those lines out of the
  log files already on disk (`diagnostics::scrub_log`), and a report masks
  passwords, recovery keys and passphrases besides tokens.
- The native app decides by itself that a conversation is end-to-end
  encrypted, once it has seen it so ([e2ee.md](e2ee.md), "No silent
  downgrade"). Up to 0.25.0 it asked the server's list each time: a server
  that listed an encrypted conversation as a plain one got the next messages
  in plain text, with no warning; it could also put plain text among the
  encrypted messages, and replace the text of an encrypted message with an
  edit of its own. Up to 0.27.1 the device read what it knew only once it
  had opened, which takes the server's answer: a server that refused it
  (or answered as one without end-to-end encryption) and listed the
  conversation as plain still got the next messages in plain text.
  Up to 0.27.1 it also showed the server's link previews
  under an encrypted message (a title, a link and a picture of the server's
  choosing under someone's real words); the web client took the server's
  edits and previews for an encrypted message too. Both now ignore them.
- The native app installs a newer version only when the project's release
  job signed it: an Ed25519 signature over the version, the platform, the
  file's name, its size and its SHA-256, checked against a key built into the
  app, and then the download against that size and hash
  ([desktop-code-signing.md](desktop-code-signing.md), "The update
  signature"). Up to 0.25.0 nothing was signed: the size and the hash came
  from the same answer as the file's address, and were optional. Whoever
  controlled the server an app talks to (any instance), or had the token that
  publishes builds, chose what the app downloaded and, on Windows, ran
  without asking; the file's name, taken as it came, also chose where it was
  saved. On Linux and macOS, "Download" now fetches and checks the package
  itself instead of opening the server's address in a browser.
- The native app hands the system only two things to open: a folder, and a
  video named as the server stores videos (`.mp4`, `.webm`), when its own
  player can't play it (`dissonance-core/src/player.rs`). That an attachment
  is a video is the sender's word (its `contentType`), and the file's name
  comes from the address the server gives; the system picks the program by
  how the name ends. Up to 0.25.0, pressing play on a "video" whose address
  ended in anything else saved it under that name and opened it: a document
  in its program with this server, and with a server that names files as it
  likes, a `.bat` or a `.lnk` that would run. Now such an attachment is not
  fetched to play, and the chat shows it as a file to download.
- The mobile app loads the site from the server itself, with the same origin
  as the web.

**End-to-end encryption, in both apps** (the shared engine,
`dissonance-e2ee`; [e2ee.md](e2ee.md), section 15)
- A person's account key that changes, or stops being listed, is always told
  in the conversation, to everyone. Before, only those who had compared
  safety numbers were told: for the others, a server could stop listing
  someone's key, which makes every device under their name count, and bring
  in one of its own with nothing but the usual "added a device" line.
- That line goes to every encrypted conversation with the person on the
  device. Before, it went only to the first one looked at after the change
  (the key is remembered once per person): the server could have that be a
  conversation nobody had open, then bring its device into another, which
  showed only "added a device".
- Nothing is sent to a group whose members changed until the app has looked
  at who is in it. Before, a review that failed (the server did not answer)
  was not tried again for ten minutes, and messages kept going to whoever
  had just joined. Closing the app does not forget a failed review either:
  once it opens again, nothing goes to a conversation before its first
  review ends.
- Not closed: the server can still do the first, with the line shown. See
  "What this does not stop" in that section.

**How the apps are built (the release workflows)**
- The jobs that build and publish the desktop app (`desktop-release.yml`,
  `ffmpeg-helper.yml`) run with the token
  that publishes a version to every installed app
  (`DESKTOP_RELEASE_TOKEN`), write access to the GitHub releases and, when
  configured, the code-signing secrets.
- In a workflow, every action that isn't GitHub's own (`actions/*`) is named
  by a full commit, with its version in a comment, never by a tag or a
  branch. Before, four of them were `@v3`, `@v0`, `@v2` and `@stable`:
  whoever controlled one of those repositories, or took its owner's account,
  could point the tag at other code, and the next release would run it with
  those secrets and the files about to be published.
- `.github/scripts/pinned-actions.sh` refuses a tag or a branch. It runs on
  every pull request that changes something under `.github/`
  (`ci-workflows.yml`). To update an action: read what changed, then write
  the new release's commit.
- In a public repository every job runs on GitHub's machines. A release
  tag's build jobs wait there for a maintainer's approval, and only then
  receive those secrets (the `release` environment).
- In a private repository those jobs and the pull requests' checks share the
  self-hosted runners (the owner's PC), except a pull request from a fork,
  which is sent to GitHub's machines. `.github/scripts/fork-runners.sh`
  refuses a workflow that would send a public repository's job, or a fork's,
  to those runners.
- Neither works by the files alone: a fork can rewrite the workflow it runs,
  and GitHub creates a missing environment with no reviewers. What must be
  set on GitHub is in [self-hosted-runner.md](self-hosted-runner.md), "In a
  public repository".

---

## 6. Voice and video

- LiveKit runs on the VPS. The backend only issues the room token
  (`Dissonance.Voice.issue_token/2`) to those who are members of the server
  and have "Connect".
- Speaking and video depend on the permissions and on the mute imposed by a
  moderator.
- A soundboard sound is a data message in the call, which anyone in it can
  send. The apps play it only from someone LiveKit lets publish a
  microphone: the server takes that away from whoever lacks "Speak" or is
  muted by a moderator, and everyone in the call sees it
  (`maySpeak` on the web, `soundboard::may_speak` in the native app).
  Before, only the sender's own app checked.
- The token is valid for 10 minutes. Connected apps receive a new one before
  it expires.
- **Moderation in calls asks LiveKit where the person is**, never presence,
  which the app reports itself. Server mute, a change of roles, disconnect,
  move and timeout act on the server's voice rooms as LiveKit sees them
  (`Dissonance.Voice`). Before, someone who joined a room without announcing
  it in presence was not silenced, disconnected or dropped. Someone in a call
  who loses "Connect" through a change of roles (a role taken from them,
  edited or deleted) is taken out of it, their Cast viewer with them. Before,
  only what they could publish changed, and they kept hearing the call.
- **Whoever joins a server's call is checked again.** A token can't be taken
  back: one from before a kick, a ban, a timeout or a silencing still opens
  the room until it expires. When LiveKit reports the arrival
  (`POST /api/webhooks/livekit`, `Voice.participant_joined/2`), someone who
  is no longer a member, lost "Connect", is timed out or suspended is taken
  out, and someone restricted gets the current permissions in place of the
  token's. This needs LiveKit's webhook pointed at the backend
  (`infra/livekit/livekit*.yaml` does it); without it, such a token works
  until it expires.
- **The Cast spectator** (a TV playing a call's shared screen, hidden from the
  others) exists only next to its person: they have to be in that call, as
  LiveKit says, to get it, and it is taken out when they leave, lose
  "Connect" or are kicked, banned, timed out, disconnected or suspended. Details in
  [cast.md](cast.md).
- Media travels encrypted between each app and the server (DTLS-SRTP). It is
  **not** end-to-end: LiveKit decrypts it to forward it to the others. The
  exceptions are a voice channel where the people set the same passphrase and
  a call in an encrypted conversation: there the media is encrypted between
  the apps, and LiveKit only forwards it.
- Messages are readable in the database, except in direct messages and group
  DMs with end-to-end encryption turned on ([e2ee.md](e2ee.md)).

---

## 7. Production: what must be configured

| Variable / file | Why |
| --- | --- |
| `FRONTEND_URL` | Accepted origins (CORS, `OriginCheck`, socket) and the host of the links. Without it, the production backend doesn't start. |
| `TRUST_PROXY=true` (`compose.prod.yaml`) | The visitor's real IP in the login limits. |
| `X-Forwarded-For {client_ip}` (`frontend/Caddyfile`) | Sends only the visitor's IP to the backend. |
| `SECRET_KEY_BASE` | Signs the session cookie. Changing it signs everyone out. |
| `DATA_ENCRYPTION_KEY` | Encrypts the two-factor secrets and the federation key. It almost never changes; to change it, the old one goes into `DATA_ENCRYPTION_OLD_KEYS`. Without it, `SECRET_KEY_BASE` is used, and changing that one would make everyone with two-factor sign in with a backup code. |
| `RESEND_WEBHOOK_SECRET` | Checks the e-mail events. |
| `LIVEKIT_API_KEY`, `LIVEKIT_API_SECRET` | Sign the call tokens and check the LiveKit webhook. In production the backend **doesn't start** without them, with the development pair (`devkey`/`secret`) or with a secret shorter than 32 bytes (`Dissonance.LiveKit.Credentials`): `/rtc` and `/twirp` are public, and with the default pair anyone would join any call without showing up. |
| `MIX_ENV=prod` (release) | No detailed error pages, `Secure` cookie. |
| `REGISTRATION` | `invite` by default. |
| `SERVER_INVITE_SIGNUP` | `off` by default: a chat server's invite creates no accounts. |

The secrets are kept in the VPS's `.env` (`/opt/dissonance`), never in the
repository.

No key to the server is kept on GitHub: it fetches `main` by itself and
updates once the merged pull requests' checks passed ([deployment.md](deployment.md),
section 7). So whoever can merge into `main` can run code on the server, and
a stolen GitHub secret can't open it. While the repository is private, the
server holds a token that can only read it, in `/etc/dissonance-github-token`
(root only). Before, a workflow signed in to the server over SSH, with the key
and the whole production `.env` kept as GitHub secrets.

---

## 8. Federation between instances

Off by default (`FEDERATION=off`) and **experimental**: it has had two
internal security reviews (November 2026) and no independent
one yet. The design is [federation.md](federation.md); the contract, with
what each side checks, is [federation-protocol.md](federation-protocol.md).
How to run it: [deployment.md](deployment.md), section 5.

**Who we defend against.** Another instance (a peer) that is hostile or was
taken over; someone on the network between two instances; someone who is no
instance at all and calls the federation routes. Not against the instance
that holds a person's own account (see "Not protected" below).

| Protection | Where |
| --- | --- |
| Every request between instances is signed (RFC 9421, Ed25519) over the method, the full address and the body's digest, at most 5 minutes old, with a nonce that is never accepted twice. Exactly one form is accepted; anything else is refused, not guessed at. | `Federation.Signature`, `FederationPlug` |
| A peer's keys are learned on first contact (or checked against a fingerprint the team pasted), and a new key is accepted only if a remembered one signed it. A key that changes any other way pauses the peer until the team trusts it. With a fingerprint, only that key and the keys it signed are remembered. | `Federation.Peers` |
| A peer's request limit counts only requests whose signature holds; requests that make this instance fetch a key are limited per IP; why a key couldn't be had is never told to the caller. | `FederationPlug` |
| Calls to other instances go through the guarded client: the name resolved once, public addresses only (IPv4 inside IPv6 and Teredo count as private), no redirects, answers capped in size and time. | `Federation.Http` (section 4) |
| A guest signs in with a single-use token from their home, valid two minutes, for this instance only. The session is a bearer token (never a cookie), lasts 24 hours, and is checked on every request: blocking, pausing or removing their home, its key changing, or turning federation off ends it. | `Federation.Guests`, `Accounts.get_user_by_session_token/1` |
| A guest can't own servers, make friends, open direct messages or reach the admin panel, here or through the socket. | `GuestGuard`, `GuestSocket` |
| Another instance can't accept a friend request for someone here, and its requests to one person are limited before anything is stored. | `Federation.Friends` |
| In a conversation across instances, the hub can't name, ring or add anyone who isn't in it, can't touch a message of another conversation, and can't put someone here in a group except as a friend of whoever added them. Who added them is the hub's word only for its own people: for someone of a third instance, that person's home must have signed that they added that person to that group (before, a hub that knew of a friend of someone here, on a third instance, could name that friend as the adder and put them in any group). Every follower gets that statement, so for its 7 days and an hour this instance remembers a group it dropped or that ended (its hub and who left): no other instance hosts a group of that id here, and a statement from before someone left doesn't bring them back (before, another follower could replay it, once the copy here was gone, and put the person back in a group of its own). Only someone's own instance renames their card. | `Federation.Direct`, `DirectGroups`, `GroupAdds`, `DirectCalls`, `Cards` |
| Device lists of a third instance's people are taken through a hub only as their home signed them, at most a day old: a hub can't invent a device or an account key for them. The home's key is the one remembered for it (`Peers.public_key/2`); before, a key id this instance didn't know was taken from the home's card as it stood. | `Federation.DeviceLists` |
| A block holds through a third instance: a hub can't bring someone of a blocked instance, or their lines, into a group here. | `DirectGroups.resolve/2` |
| Messages across instances are always end-to-end encrypted (MLS); files are sealed by the apps; calls use a key from the conversation's group. No instance can read them. | [e2ee.md](e2ee.md) |
| Limits per peer and per person: key packages (also per device), files each way, rings, notifications, reports, identity tokens. | `RateLimit` (`federation_*`) |
| A report passed on to another instance carries neither who made it nor anyone's name but the reported instance's own people. | `Federation.Reports` |

**Not protected:**

- **A person from their own home instance.** It holds the account and can
  act as them anywhere. It can't read their encrypted conversations, and a
  device it invents for them is caught by the account key and safety
  numbers (e2ee.md, sections 6 and 15), not by the servers.
- **Metadata.** The hub and the followers of a conversation know who talks
  to whom, when and how much. A person's home knows which instances they
  visit. The instance a guest visits, and the hub's LiveKit during a call,
  see their IP address.
- **Availability.** A server is offline while its instance is; a
  conversation stops while its hub is.
- **What was already delivered** to another instance (a card, ciphertext)
  can be asked to be deleted, not forced.
- **`open` mode** accepts any instance that isn't blocked. Every limit still
  applies per peer, but someone who runs many domains gets many peers.
  `allowlist`, with fingerprints, is the recommended mode.

---

## 9. Not covered yet

- Two-factor doesn't apply to the Google login (Google has its own step).
- Messages in server channels have no end-to-end encryption. In direct
  messages and group DMs it is turned on per conversation, and it is
  experimental until an independent review ([e2ee.md](e2ee.md)).
- Calls are end-to-end encrypted only in an encrypted conversation or in a
  voice channel where the people set the same passphrase.
