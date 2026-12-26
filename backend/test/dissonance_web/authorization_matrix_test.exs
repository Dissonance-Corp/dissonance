defmodule DissonanceWeb.AuthorizationMatrixTest do
  @moduledoc """
  Every route in the router, called by someone who should not get in.

  The apps hide what a person may not do, but anyone can read the routes in the web app's
  JavaScript or in the network tab and send the request by hand. What stops them is the
  backend checking, against the database, who is asking. These tests make sure every route
  does, including the routes added after them:

    1. Without a session, every route answers 401, except the ones listed in `@public`.
    2. A signed-in person who is not on the platform team gets 403 on every `/api/admin` route.
    3. An outsider (signed in, not in the victim's server, DMs or friends) calls every route
       that takes an id, with the victim's ids, and gets 403 or 404. The outsider owns a
       server of their own and also tries "my server + their thing" (the classic IDOR: a
       permission in one server used on another server's channel, role, invite...).
       Afterwards, everything the victim had is still there.

  A new route must be classified to pass: it gets checked like the others, or it goes in
  `@public` or `@open` with the reason.
  """
  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.{Accounts, Channels, Friendships, Messaging, Polls, Reminders, Repo, Servers, Threads}
  alias Dissonance.Accounts.User
  alias Dissonance.Channels.Channel

  # No session needed, on purpose. Each has its own credential or is public data.
  @public MapSet.new([
            # Health and the ./dissonance setup checks (rate limited per IP).
            {"GET", "/health"},
            {"GET", "/api/health"},
            {"GET", "/api/selfhost/ip"},
            {"POST", "/api/selfhost/reach"},
            # Signing in and creating an account.
            {"POST", "/auth/desktop/exchange"},
            {"POST", "/auth/desktop/session"},
            {"POST", "/auth/password/login"},
            {"POST", "/auth/password/login/verify"},
            {"POST", "/auth/password/register"},
            {"POST", "/auth/password/forgot"},
            {"POST", "/auth/password/reset/check"},
            {"POST", "/auth/password/reset"},
            {"GET", "/auth/google"},
            {"GET", "/auth/google/callback"},
            {"GET", "/auth/desktop/google"},
            {"DELETE", "/auth/logout"},
            # Webhooks: the provider's signature is the credential.
            {"POST", "/api/webhooks/resend"},
            {"POST", "/api/webhooks/livekit"},
            # The payment provider's: its secret is the credential, and it is not there (404)
            # where nothing is sold.
            {"POST", "/api/webhooks/abacatepay"},
            # The TV receiver: the launch token is the credential.
            {"POST", "/api/screen-cast/receiver/authorize"},
            # Public data: invite preview, custom emoji/sticker images, signed preview images.
            {"GET", "/api/invites/:code"},
            {"GET", "/api/emojis/:id"},
            {"GET", "/api/stickers/:id"},
            {"GET", "/api/stickers/:id/info"},
            {"GET", "/api/link-previews/image"},
            # App updates: the list is public; publishing needs the release token.
            {"GET", "/api/desktop/releases/:client"},
            {"GET", "/api/desktop/releases/:client/latest"},
            {"GET", "/api/desktop/feed/:client/:file"},
            {"POST", "/api/desktop/releases"},
            # Federation between instances: the other instance's signature is the credential.
            {"GET", "/api/federation/instance"},
            {"POST", "/api/federation/guest-session"}
          ])

  # Every /api/federation/v1 route is signed by the calling instance (FederationPlug).
  @federation_signed "/api/federation/v1/"

  # Routes any signed-in person may call with someone else's id: they read public profile
  # data or change only the caller's own data.
  @open MapSet.new([
          # Public profile data.
          {"GET", "/api/users/:id/profile"},
          {"GET", "/api/users/:id/wow-armory"},
          {"GET", "/api/users/:id/presence"},
          {"GET", "/api/users/:user_id/game-icon"},
          {"GET", "/api/steam/apps/:app_id/header"},
          # Blocking anyone is the caller's own list.
          {"POST", "/api/users/:id/block"},
          {"DELETE", "/api/users/:id/block"},
          # Remove the caller's own mute / live picture / voice presence: nothing of anyone else.
          {"DELETE", "/api/channels/:channel_id/mute"},
          {"DELETE", "/api/channels/:channel_id/live/thumbnail"},
          {"POST", "/api/channels/:channel_id/voice/leave"},
          # The caller's own connection to another instance.
          {"PATCH", "/api/federation/connections/:domain"},
          # Acknowledges a welcome addressed to the caller's own device (always 204, deletes
          # only `device_id = theirs`).
          {"DELETE", "/api/e2ee/welcomes/:id"}
        ])

  # Answers that are not a way in, for routes that answer before the permission check
  # because the feature is off in tests. Each one's permission is tested where it is on.
  @feature_off %{
    # Cast is off without CAST_APPLICATION_ID; screen_cast_controller_test turns it on and
    # checks that someone outside the server gets 403.
    {"POST", "/api/channels/:channel_id/screen-cast/launch"} => [503]
  }

  defp routes do
    for r <- DissonanceWeb.Router.__routes__(), do: {r.verb |> to_string() |> String.upcase(), r.path}
  end

  defp params_of(path), do: Regex.scan(~r/:(\w+)/, path) |> Enum.map(fn [_, p] -> p end)

  defp fill(path, values) do
    Regex.replace(~r/:(\w+)/, path, fn _, param -> to_string(Map.fetch!(values, param)) end)
  end

  defp random_values(path), do: Map.new(params_of(path), &{&1, Ecto.UUID.generate()})

  defp call(conn, verb, path, body \\ %{}) do
    dispatch(conn, @endpoint, verb, path, body)
  end

  defp user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "matrix_#{n}@example.com", google_sub: "matrix_#{n}", display_name: name})
    |> Repo.insert!()
  end

  defp as(user) do
    {:ok, {token, _}} = Accounts.create_session(user)
    build_conn() |> put_req_header("authorization", "Bearer " <> token)
  end

  defp described(verb, path, conn), do: "#{verb} #{path} answered #{conn.status}: #{String.slice(conn.resp_body || "", 0, 200)}"

  # -- 1. no session ----------------------------------------------------------------------

  test "every route refuses a request without a session, except the public ones" do
    for {verb, path} <- routes(),
        not MapSet.member?(@public, {verb, path}),
        not String.starts_with?(path, @federation_signed) do
      conn = call(build_conn(), verb, fill(path, random_values(path)))
      assert conn.status == 401, "No session: " <> described(verb, path, conn) <> ". Public on purpose? Add it to @public with the reason."
    end
  end

  test "every federation instance route refuses a request that isn't signed" do
    for {verb, path} <- routes(), String.starts_with?(path, @federation_signed) do
      conn = call(build_conn(), verb, fill(path, random_values(path)))
      assert conn.status in [401, 404], described(verb, path, conn)
    end
  end

  # -- 2. admin panel ---------------------------------------------------------------------

  test "someone outside the platform team gets 403 on the whole admin API" do
    conn = as(user("Comum"))

    for {verb, path} <- routes(), String.starts_with?(path, "/api/admin") do
      res = call(conn, verb, fill(path, random_values(path)))
      assert res.status == 403, "Not on the team: " <> described(verb, path, res)
    end
  end

  # -- 3. the outsider -------------------------------------------------------------------

  # Everything the victim (`owner`) has, plus the outsider with a server of their own.
  defp world do
    owner = user("Dona")
    friend = user("Amigo")
    stranger = user("Estranho")
    outsider = user("Intruso")

    {:ok, server} = Servers.create_server(owner, %{name: "Da Dona"})
    {:ok, _} = Servers.add_member(server, friend)
    channel = Repo.get_by!(Channel, server_id: server.id, type: "text")
    voice = Repo.insert!(%Channel{server_id: server.id, name: "voz", type: "voice"})
    {:ok, category} = Channels.create_category(server, %{name: "Geral"})
    owner_member = Servers.get_membership(server, owner)
    {:ok, role} = Servers.create_role(server, owner_member, %{"name" => "Mods"})
    {:ok, invite} = Servers.create_invite(server, owner)
    {:ok, message} = Messaging.create_message(%{content: "segredo", channel_id: channel.id, author_id: owner.id})
    {:ok, thread} = Threads.create(owner, message.id, "fio")

    emoji = Repo.insert!(%Dissonance.Emojis.Emoji{server_id: server.id, name: "x", url: "/uploads/x.png", uploaded_by_id: owner.id})
    sticker = Repo.insert!(%Dissonance.Stickers.Sticker{server_id: server.id, name: "x", url: "/uploads/x.png", uploaded_by_id: owner.id})
    sound = Repo.insert!(%Dissonance.Soundboard.Sound{server_id: server.id, name: "x", url: "/uploads/x.mp3", uploaded_by_id: owner.id})

    {:ok, poll} =
      Polls.create_poll(owner, %{"scope" => "channel", "channel_id" => channel.id, "title" => "x", "options" => ["a", "b"]})

    tomorrow = DateTime.utc_now() |> DateTime.add(86_400, :second) |> DateTime.to_iso8601()

    {:ok, reminder} =
      Reminders.create_reminder(owner, %{"scope" => "channel", "message_id" => message.id, "remind_at" => tomorrow})

    event =
      as(owner)
      |> call("POST", "/api/calendar", %{title: "Raid", startsAt: tomorrow, invitees: [friend.id]})
      |> json_response(201)
      |> get_in(["event", "id"])

    theme =
      as(owner)
      |> call("POST", "/api/themes", %{"name" => "Noite", "base" => "dark", "colors" => %{"accent" => "#007E9C"}})
      |> json_response(201)
      |> get_in(["theme", "id"])

    :ok = Dissonance.DataCase.befriend(owner, friend)
    friendship = Friendships.get_friendship(owner.id, friend.id)
    {:ok, request} = Friendships.send_request(owner, stranger.id)
    {:ok, conversation} = Dissonance.DirectMessaging.open_conversation(owner.id, friend.id)
    {:ok, {_token, session}} = Accounts.create_session(owner)

    # Seats the victim pays for (docs/hosting-plans.md): nobody else confirms or cancels them.
    subscription =
      Repo.insert!(%Dissonance.Billing.Subscription{
        server_id: server.id,
        payer_id: owner.id,
        seats: 5,
        cycle: "monthly",
        currency: "BRL",
        amount_cents: 2450,
        status: "active",
        provider: "abacatepay"
      })

    # The outsider: owner of a server of their own (every permission there).
    {:ok, mine} = Servers.create_server(outsider, %{name: "Do Intruso"})
    my_channel = Repo.get_by!(Channel, server_id: mine.id, type: "text")

    %{
      owner: owner,
      friend: friend,
      outsider: outsider,
      server: server,
      channel: channel,
      voice: voice,
      category: category,
      role: role,
      invite: invite,
      message: message,
      thread: thread,
      emoji: emoji,
      sticker: sticker,
      sound: sound,
      poll: poll,
      reminder: reminder,
      event: event,
      theme: theme,
      friendship: friendship,
      request: request,
      conversation: conversation,
      session: session,
      subscription: subscription,
      mine: mine,
      my_channel: my_channel
    }
  end

  # The victim's thing each `:id` stands for, by route. Things the victim has that a test
  # can't make cheaply (an inbox item, a favorite GIF...) get a random id: the route must
  # still refuse.
  @ids [
    {"/api/servers/:server_id/channels/:id", :channel},
    {"/api/servers/:server_id/roles/:id", :role},
    {"/api/servers/:server_id/sounds/:id", :sound},
    {"/api/servers/:server_id/emojis/:id", :emoji},
    {"/api/servers/:server_id/stickers/:id", :sticker},
    {"/api/servers/:server_id/automod/flags/:id", :random},
    {"/api/servers/:server_id/billing/subscriptions/:id", :subscription},
    {"/api/threads/:id", :thread},
    {"/api/polls/:id", :poll},
    {"/api/themes/:id", :theme},
    {"/api/calendar/:id", :event},
    {"/api/reminders/:id", :reminder},
    {"/api/inbox/:id", :random},
    {"/api/friends/requests/:id", :request},
    {"/api/friends/:id/nudge", :owner},
    {"/api/friends/:id", :friendship},
    {"/api/dm/:id", :conversation},
    {"/api/users/:id", :owner},
    {"/api/me/sessions/:id", :session},
    {"/api/me/sounds/:id", :random},
    {"/api/me/gifs/favorites/:id", :random}
  ]

  defp id_for(path, w) do
    case Enum.find(@ids, fn {prefix, _} -> String.starts_with?(path, prefix) end) do
      {_, :random} -> Ecto.UUID.generate()
      {_, :owner} -> w.owner.id
      {_, :friendship} -> w.friendship.id
      {_, :request} -> w.request.id
      {_, :session} -> w.session.id
      {_, :event} -> w.event
      {_, :theme} -> w.theme
      {_, key} -> Map.fetch!(w, key).id
      nil -> flunk("#{path}: which of the victim's things is :id? Add the route to @ids.")
    end
  end

  # The victim's ids for each param of `path`; `server` is whose server goes in :server_id.
  defp victim_values(path, w, server) do
    voice? = String.contains?(path, ["/voice/", "/screen-cast/", "/live/"])

    Map.new(params_of(path), fn
      "server_id" -> {"server_id", server.id}
      "channel_id" -> {"channel_id", if(voice?, do: w.voice.id, else: w.channel.id)}
      "message_id" -> {"message_id", w.message.id}
      "user_id" -> {"user_id", w.owner.id}
      "role_id" -> {"role_id", w.role.id}
      "code" -> {"code", w.invite.code}
      "id" -> {"id", id_for(path, w)}
      other -> flunk("#{path}: no victim value for :#{other}. Teach victim_values/3 about it.")
    end)
  end

  # A body with every field the routes look at, so each request gets past input checks to
  # the permission check (a 422 would hide whether the permission was checked).
  defp body(w) do
    %{
      "name" => "x",
      "content" => "x",
      "title" => "x",
      "topic" => "x",
      "muted" => true,
      "seconds" => 60,
      "minutes" => 5,
      "reason" => "x",
      "level" => "all",
      "closed" => true,
      "archived" => true,
      "confirm" => "true",
      "roleIds" => [w.role.id],
      "user_id" => w.outsider.id,
      "user_ids" => [w.outsider.id],
      "channel_id" => w.voice.id,
      "emoji" => "x",
      "text" => "x",
      "option_ids" => [],
      "options" => ["a", "b"],
      "image" => "/9j/4AAQ",
      "sharer" => w.owner.id,
      "enabled" => true
    }
  end

  test "an outsider can't reach anyone else's things through any route" do
    w = world()
    conn = as(w.outsider)
    body = body(w)

    checked =
      for {verb, path} <- routes(),
          String.starts_with?(path, "/api/"),
          not String.starts_with?(path, "/api/admin"),
          not String.starts_with?(path, "/api/federation/v1/"),
          not MapSet.member?(@public, {verb, path}),
          not MapSet.member?(@open, {verb, path}),
          params_of(path) != [],
          # The caller's own federation connection, by domain.
          not String.contains?(path, ":domain") do
        # The victim's server, then (for server routes) the outsider's own server with the
        # victim's things in it.
        servers = if String.contains?(path, ":server_id") and length(params_of(path)) > 1, do: [w.server, w.mine], else: [w.server]

        for server <- servers do
          res = call(conn, verb, fill(path, victim_values(path, w, server)), body)
          whose = if server.id == w.mine.id, do: " (in the outsider's own server)", else: ""
          allowed = [403, 404] ++ Map.get(@feature_off, {verb, path}, [])
          assert res.status in allowed, "Outsider got in#{whose}: " <> described(verb, path, res)
        end

        {verb, path}
      end

    assert length(checked) > 100, "only #{length(checked)} routes checked: did the router change shape?"

    # Nothing of the victim's changed.
    assert Repo.get(Dissonance.Servers.Server, w.server.id)
    assert Repo.get(Channel, w.channel.id)
    assert Repo.get(Channel, w.voice.id)
    assert Repo.get(Dissonance.Servers.Role, w.role.id)
    assert Repo.get_by(Dissonance.Servers.Invite, code: w.invite.code)
    refute Repo.get!(Dissonance.Messaging.Message, w.message.id).deleted
    assert Repo.get(Channel, w.thread.id)
    assert Repo.get(Dissonance.Emojis.Emoji, w.emoji.id)
    assert Repo.get(Dissonance.Stickers.Sticker, w.sticker.id)
    assert Repo.get(Dissonance.Soundboard.Sound, w.sound.id)
    assert Repo.get(Dissonance.Polls.Poll, w.poll.id)
    assert Repo.get(Dissonance.Reminders.Reminder, w.reminder.id)
    assert Friendships.friends?(w.owner.id, w.friend.id)
    assert Repo.get(Dissonance.Friendships.Friendship, w.request.id).status == "pending"
    assert Servers.get_server(w.server.id).owner_id == w.owner.id
    refute Servers.member?(w.server, w.outsider)
    refute Dissonance.DirectMessaging.member?(w.conversation.id, w.outsider.id)
    assert Repo.get(Dissonance.Billing.Subscription, w.subscription.id).status == "active"
  end

  test "the outsider is not shut out of their own server (the matrix tests permissions, not a broken session)" do
    w = world()

    res = as(w.outsider) |> call("GET", "/api/servers/#{w.mine.id}/channels")
    assert res.status == 200
    res = as(w.outsider) |> call("DELETE", "/api/servers/#{w.mine.id}/channels/#{w.my_channel.id}")
    assert res.status in [204, 422], described("DELETE", "own channel", res)
  end
end
