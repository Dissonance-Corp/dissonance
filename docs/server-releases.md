# Server releases

**English** · [Português (Brasil)](pt-BR/server-releases.md)

What each release of the server (the backend and the web app) changes for
whoever runs an instance, and what they have to do. `./dissonance update`
shows the sections between the release an instance runs and the new one
([setup-wizard.md](setup-wizard.md)).

**Making a release** (maintainers): batch several merged PRs, as for the
native app. A PR titled `chore: server version X.Y.Z` bumps `version` in
`backend/mix.exs` and adds a `## X.Y.Z` section at the top of the list
below, here and in the Portuguese page. After it is merged, tag
`server-vX.Y.Z` on `main`. The version an instance reports
(`/api/health`) is the one in `mix.exs`, and `update` checks it against the
tag.

Each section says first what an operator has to do (or "Nothing to do"),
then what changed.

## 0.9.0

Nothing to do. Update soon: it fixes known security problems in the server's
libraries. The database gets one small change on start (the update runs the
migrations by itself). Two things to know:

- **Uploads copied to S3:** the copy never worked, and now it does. If your
  `.env` has `S3_ACCESS_KEY` and `S3_SECRET_KEY`, new uploads start going to
  your bucket. The ones from before are not sent.
- **Paid plans (`BILLING`):** the free plan now takes 10 members, not 20. A
  free server that has more keeps everyone but takes nobody new. If you set
  your own number, it stays.

What changed:

- Ten libraries of the server with known vulnerabilities were updated. The
  most serious ones let anyone use up the server's memory without signing in.
- The server starts on newer Intel processors, where it could stop with
  `Failed to set alternate signal stack`.
- Invite links ask again before letting in someone who is already signed in:
  they were stuck on "Loading…". Someone signed out goes on to the invite
  after signing in, and inviting a friend sends them the link.
- An invite for a single use lets in exactly one person, even when several
  open it at the same moment.
- New setting, off by default: with `SERVER_INVITE_SIGNUP=on`, a chat
  server's invite link also lets someone without an account create one. Read
  [security.md](security.md) before turning it on.
- The Warcraft theme is called Fortress, and the World of Warcraft pictures
  and the talent trees are gone. The talents tab lists each character's
  talents.
- The home page has the desktop app's downloads for macOS, once a version for
  it is published.

## 0.8.0

Nothing to do.

What changed:

- Server bar: direct messages, the inbox, the calendar and the other
  shortcuts share one button (⋯) at the top of the bar, with the sum of
  their alerts.
- Spoiler pictures that were opened have a key in their corner to hide them
  again.
- A message that failed to send can be deleted, from the bin next to the
  notice or with "Delete message".
- Uploads accept compressed .rar, .7z and .gz files, and .zip under the type
  some Windows computers give it (`application/x-zip-compressed`), which was
  refused before.
- In the mobile app, Friends and friend requests open the friends page, where
  a request can be accepted.
- The web app brings its own typeface (Inter), so it looks the same where
  Inter isn't installed.
- The name in a mention's highlight sits in the middle.
- The What's new window says where to open it again (the profile menu).

## 0.7.0

Nothing to do. The database gets one new column on start (the update runs the
migrations by itself). The server now calls `https://wowforeverstatus.com`
(at most once a minute, cached in Redis) while someone has the WoW Forever
status turned on; if the server can't reach the internet, the status just
shows as unknown.

What changed:

- WoW Forever status: an option in Settings > Games shows on the server bar
  whether the WoW Forever servers are online, with each realm. When they come
  back after being down, the app plays a sound, opens a popup and sends a
  system notification if the window is in the background.

## 0.6.0

Nothing to do. The database gets one new table on start (the update runs the
migrations by itself). Two things to know:

- **Friend requests no longer take an e-mail address**: only a username, a
  user ID or a federated address. Tell people who used to add friends by
  e-mail.
- **Attachments' public originals.** With `SIGNED_ATTACHMENTS=true`, the public
  copy of a new message's attachment is deleted once the message is saved.
  Older messages keep theirs until the sweeper deletes it: set
  `UPLOAD_SWEEP=delete` in `.env` to have it removed (with `report`, the
  default, nothing is deleted).

What changed:

- Security, after a second review of the fixes in 0.5.0 ([security.md](security.md)
  has the details): a friend request no longer tells whether an e-mail address
  has an account here; a private attachment's address no longer leads to its
  unsigned original; someone who loses "Connect" through a role change leaves
  the call they are in, with their Cast viewer; a paid server's member limit is
  never below the free plan's, whatever its supporters pay; with federation, an
  instance that saw a group-add statement can no longer use it to put someone
  back in a group after they left, and neither can the group's own hub with an
  old one; a link from another instance's invite asks before joining.

## 0.5.0

Nothing to do. The database gets a few new tables and columns on start (the
update runs the migrations by itself). Two things to know:

- **Team roles need two-factor sign-in now.** Staff and admin can only be
  given to an account that already has two-factor on (the panel says so).
  The roles' powers already needed it; accounts given a role before this keep
  it, powerless, until they turn two-factor on.
- **With federation on**, update the instances you talk to as well: adding
  someone of a third instance to a group now needs a statement signed by the
  adder's instance, and an older instance doesn't send one.

What changed:

- In the web app: notifications set per server; the latest people who sent
  you a DM under your servers in the rail; the camera shown in the voice
  channel's list; the game on a profile with its icon (new accounts show their
  game by default, existing ones keep their choice); marking pictures as
  spoilers and cropping your profile photo before sending; zoom on an opened
  picture, a notice for a picture that didn't load, and Enter going back to
  the message box; redesigned notices; "What's new" once after an update; a
  front page at the domain root.
- A server you join on one device shows up at once on your others, and a new
  member at once in the member list.
- An "Attacks" tab in the admin panel, with blocking an address.
- Invite links show the server and ask before joining. Pictures linked in
  messages load through this server, so their sites never see who reads them
  (GIPHY and KLIPY still load directly).
- Security, after a review of the whole code ([security.md](security.md) has
  the details): an expired clip no longer deletes a file something else uses;
  private attachments can't be reached by an odd spelling of their address;
  someone who left a server stops getting its thread messages; a trusted device
  stops being one when its access ends; voice moderation asks LiveKit where
  people are, and the Cast viewer only stays next to its person; push
  notifications stop when the session that registered them ends; hosting seats
  must cover the members, and only the owner makes a server a paid one; a
  federation hub can't add someone in the name of another instance's person, nor
  bring in someone of a blocked instance, and device lists are checked with the
  key remembered for their instance; polls need "send messages" (and the
  friendship in a DM), a timeout also stops editing and threads; game icons,
  the hidden admin and opening a DM by e-mail no longer leak anything; a guest
  can't open the members' socket; a Google account can't be the first one in
  open registration; photos no longer keep their location; a server's icon
  must be a file uploaded here; soundboard sounds play only from someone who may
  speak.
- `./dissonance`: the outside checks' answers are no longer trusted (a hostile
  answer could reach `.env` and a command run as root on `restore`), and
  `restore` no longer puts the backups' passphrase on a command line.

## 0.4.0

Nothing to do. The database gets four new tables and a few columns on start
(the update runs the migrations by itself). Charging for hosting comes turned
off (`BILLING=off`): no server is limited and nothing changes in the apps
until you turn it on.

- Hosting plans ([hosting-plans.md](hosting-plans.md)): an instance can now
  charge for hosting servers. Turned on, the servers that already exist keep
  no limits for good, and new ones start on a free plan: 20 members, 3 text
  and 3 voice channels, the newest 10,000 messages shown, 10 emojis, stickers
  and soundboard sounds, 20 GIF searches per person per day, the default cover,
  no clips, and 3 free servers per owner.
- Members buy seats to lift those limits, one per member, by the month or the
  year, through AbacatePay (cards, in BRL). The owner can pay, and so can any
  member (a "supporter", marked in the member list). A new server can spend its
  first 3 days as a paid one, with nothing asked.
- Nobody is removed and nothing is deleted for lack of payment. Cancelling
  stops the renewal and keeps the seats until the end of the paid period; a
  server left without seats goes back to the free plan, where what is over the
  limits only can't grow.
- A Plan page in the server settings, on the web and in the desktop app (from
  native-v0.17.0): the plan, the use against each limit, the seats, who pays
  for them, and buying and cancelling. When a limit refuses something, the app
  says which one.
- Warnings in the inbox and by e-mail: a payment that failed, a trial ending
  tomorrow, a server back on the free plan, a supporter's seats that ended, and
  a previous owner who keeps paying.
- To charge on your instance, read the operator's guide first
  ([deployment.md](deployment.md), section 6). `BILLING=test` rehearses it with
  the provider's test key and payments that are not real, `BILLING_TERMS_URL`
  is where you publish your terms, and the backend's log says at start-up what
  is wrong with the setup. The new variables are in `.env.example`.
- Security: the path of a private attachment only goes into a new message if
  the sender can already read the file. Someone who saw a link once (a member
  removed since) could keep making valid links to it by attaching the path to a
  message of their own. And only a participant leaves, and so ends, a call
  between friends.

## 0.3.0

Nothing to do. The database gets one new table on start (the update runs the
migration by itself).

- Inbox: a new key on the server rail, between direct messages and the
  calendar, opens a list of what happened while the person looked elsewhere:
  mentions (by name even in a silenced channel; @everyone/@here only where the
  message would notify them), replies, reminders that came due, calendar
  notices (an event added, an invite, an answer, a cancellation, "tomorrow",
  "starting soon"), friend requests, accepted requests and nudges. The key shows
  how many are unread. "All" or only mentions; "mark all as read"; a click goes
  to the message, event or requests and marks it read.
- It is kept on the server, so every device and the desktop app (from
  native-v0.16.0) show the same list, including what came while the app was
  closed (`/api/inbox`). Reading a channel marks its mentions read; a deleted
  message leaves every inbox.
- Items older than 90 days, and past a person's newest 300, are removed every
  hour.

## 0.2.0

Nothing to do. The database gets two new tables on start (the update runs the
migration by itself).

- App sounds: 150 new sounds in five packs (Dissonance, Ocean, Material,
  Minimal, Classic), and a Sounds tab in the settings where each person picks
  the pack and, for each moment, its sound, volume and on/off, or a sound of
  their own (MP3, OGG or WAV, up to 5 seconds and 1 MB, 32 per person). These
  choices are kept in the account, so they follow the person to every device
  and to the desktop app (`/api/me/sounds`, see security.md for the uploads).
- New sounds: a mention, a reply, a direct message, a message sent, a friend
  coming online, the call's connection lost and back, being moved to another
  room, and a call ending. Channel message notices now say whether they mention
  the person or reply to them.
- Sound settings kept in each browser until now move to the account on the
  first visit.
- The settings tabs are in a new order (the account, the admin panel, then
  appearance, voice, sounds, activity, language, blocked and sessions).
- A server's soundboard holds up to 100 sounds (it was 48).
- On Android, the camera in portrait shows upright and uncropped.

## 0.1.1

Nothing to do.

- On arm64 machines (a Raspberry Pi 4/5), Redis starts: it used to exit at
  start over its check for an arm64 kernel bug that only touches saving to
  disk in the background, which this Redis never does.
- `./dissonance restore` builds the backup image afresh, and tries again,
  when Docker can't start it (its image store can lose a cached layer); and
  then says it was Docker, not where the backups are or the passphrase.
- The setup wizard's whole test passes on arm64 (under emulation): see
  setup-wizard.md, sections 7 and 8.

## 0.1.0

Nothing to do.

The first release that `./dissonance setup` installs and
`./dissonance update` moves from: everything merged up to the setup wizard,
with its nightly backups (setup-wizard.md, section 8).
