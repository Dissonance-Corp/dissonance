defmodule Dissonance.PushTest do
  use DissonanceWeb.ConnCase, async: true

  # `from` in tokens_of/1: ConnCase doesn't import Ecto.Query.
  import Ecto.Query, only: [from: 2]

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.Push
  alias Dissonance.Push.{Fcm, Token}
  alias Dissonance.{Channels, DirectMessaging, FocusMode, Servers}
  alias DissonanceWeb.Presence

  @token_a "fcm-token-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
  @token_b "fcm-token-bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"

  defp insert_user(name, overrides \\ %{}) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(
      Map.merge(
        %{email: "push_#{n}@example.com", google_sub: "push_sub_#{n}", display_name: name},
        overrides
      )
    )
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  defp tokens_of(user), do: Repo.all(from t in Token, where: t.user_id == ^user.id, select: t.token)

  describe "tokens" do
    test "register, move to another account and delete" do
      a = insert_user("A")
      b = insert_user("B")

      assert {:ok, _} = Push.register_token(a, @token_a)
      assert {:ok, _} = Push.register_token(a, @token_a)
      assert tokens_of(a) == [@token_a]

      # Same phone, another account: the token follows the last sign-in.
      assert {:ok, _} = Push.register_token(b, @token_a)
      assert tokens_of(a) == []
      assert tokens_of(b) == [@token_a]

      # Only the owner can remove it.
      :ok = Push.delete_token(a, @token_a)
      assert tokens_of(b) == [@token_a]
      :ok = Push.delete_token(b, @token_a)
      assert tokens_of(b) == []
    end

    test "a short token is refused" do
      assert {:error, %Ecto.Changeset{}} = Push.register_token(insert_user("A"), "short")
    end
  end

  describe "POST/DELETE /api/me/push-token" do
    test "requires sign-in", %{conn: conn} do
      assert conn |> post(~p"/api/me/push-token", %{token: @token_a}) |> response(401)
    end

    test "registers and removes the token", %{conn: conn} do
      user = insert_user("A")

      assert conn |> as(user) |> post(~p"/api/me/push-token", %{token: @token_a}) |> response(204)
      assert tokens_of(user) == [@token_a]

      assert conn |> as(user) |> delete(~p"/api/me/push-token", %{token: @token_a}) |> response(204)
      assert tokens_of(user) == []
    end

    test "rejects a missing or invalid token", %{conn: conn} do
      user = insert_user("A")
      assert conn |> as(user) |> post(~p"/api/me/push-token", %{}) |> json_response(400)
      assert conn |> as(user) |> post(~p"/api/me/push-token", %{token: "short"}) |> json_response(422)
    end
  end

  describe "direct messages" do
    setup do
      sender = insert_user("Remetente")
      friend = insert_user("Amigo")
      :ok = Dissonance.DataCase.befriend(sender, friend)
      {:ok, conv} = DirectMessaging.get_or_create_conversation(sender.id, friend.id)
      {:ok, _} = Push.register_token(friend, @token_a)
      %{sender: sender, friend: friend, conv: conv}
    end

    defp send_dm(conn, sender, conv, content) do
      conn |> as(sender) |> post(~p"/api/dm/#{conv.id}/messages", %{content: content}) |> json_response(201)
    end

    test "an offline recipient gets a push that opens the conversation", ctx do
      send_dm(ctx.conn, ctx.sender, ctx.conv, "oi, tudo bem?")

      assert_received {:push, [msg]}
      assert msg.token == @token_a
      assert msg.title == "Remetente"
      assert msg.body == "oi, tudo bem?"
      assert msg.url == "/app/dm/#{ctx.conv.id}"
    end

    test "the sender is not notified about their own message", ctx do
      {:ok, _} = Push.register_token(ctx.sender, @token_b)
      send_dm(ctx.conn, ctx.sender, ctx.conv, "oi")

      assert_received {:push, [msg]}
      assert msg.token == @token_a
      refute_received {:push, _}
    end

    test "an online recipient gets no push (the socket already delivers it)", ctx do
      {:ok, _} = Presence.track(self(), "presence:global", ctx.friend.id, %{})
      send_dm(ctx.conn, ctx.sender, ctx.conv, "oi")
      refute_received {:push, _}
    end

    test "a phone app in the background still gets a push, even with the socket open", ctx do
      {:ok, _} = Presence.track(self(), "presence:global", ctx.friend.id, %{active: false})
      send_dm(ctx.conn, ctx.sender, ctx.conv, "oi")

      assert_received {:push, [msg]}
      assert msg.token == @token_a
    end

    test "one active connection is enough to skip the push", ctx do
      # Each connection is its own process; the same process cannot track a key twice.
      parent = self()
      friend_id = ctx.friend.id

      spawn_link(fn ->
        {:ok, _} = Presence.track(self(), "presence:global", friend_id, %{})
        send(parent, :tracked)
        Process.sleep(:infinity)
      end)

      assert_receive :tracked
      {:ok, _} = Presence.track(self(), "presence:global", friend_id, %{active: false})
      send_dm(ctx.conn, ctx.sender, ctx.conv, "oi")
      refute_received {:push, _}
    end

    test "do-not-disturb gets no push" do
      sender = insert_user("Remetente")
      busy = insert_user("Ocupado", %{status: "dnd"})
      :ok = Dissonance.DataCase.befriend(sender, busy)
      {:ok, conv} = DirectMessaging.get_or_create_conversation(sender.id, busy.id)
      {:ok, _} = Push.register_token(busy, @token_a)

      send_dm(build_conn(), sender, conv, "oi")
      refute_received {:push, _}
    end

    test "someone without a registered device gets nothing", ctx do
      :ok = Push.delete_token(ctx.friend, @token_a)
      send_dm(ctx.conn, ctx.sender, ctx.conv, "oi")
      refute_received {:push, _}
    end
  end

  # A push puts the author's name and the start of the message on a phone's screen. A phone
  # whose session ended must stop getting them, however the session ended.
  describe "a token lasts as long as the session that registered it" do
    alias Dissonance.Accounts.Session

    setup do
      sender = insert_user("Remetente")
      friend = insert_user("Amigo")
      :ok = Dissonance.DataCase.befriend(sender, friend)
      {:ok, conv} = DirectMessaging.get_or_create_conversation(sender.id, friend.id)
      %{sender: sender, friend: friend, conv: conv}
    end

    # The phone's app: a session of its own, and its token registered through the endpoint.
    defp phone(user, token \\ @token_a) do
      {:ok, {raw, session}} = Accounts.create_session(user)

      assert build_conn()
             |> init_test_session(%{token: raw})
             |> post(~p"/api/me/push-token", %{token: token})
             |> response(204)

      {raw, session}
    end

    defp pushed?(ctx) do
      send_dm(build_conn(), ctx.sender, ctx.conv, "segredo")

      receive do
        {:push, _} -> true
      after
        0 -> false
      end
    end

    test "the token is tied to the session of the request, and delivered while it lives", ctx do
      {_raw, session} = phone(ctx.friend)
      assert Repo.get_by!(Token, token: @token_a).session_id == session.id
      assert pushed?(ctx)

      # Registering again from a newer session moves it there.
      {_raw, newer} = phone(ctx.friend)
      assert Repo.get_by!(Token, token: @token_a).session_id == newer.id
      assert tokens_of(ctx.friend) == [@token_a]
    end

    test "signed out from another device: the token goes and nothing more arrives", ctx do
      {_raw, on_phone} = phone(ctx.friend)
      {:ok, {laptop, _}} = Accounts.create_session(ctx.friend)

      assert :ok = Accounts.delete_user_session(ctx.friend, on_phone.id, laptop)
      assert tokens_of(ctx.friend) == []
      refute pushed?(ctx)
    end

    test "'sign out everywhere else' ends the phone's, and keeps the one that asked", ctx do
      {_raw, _} = phone(ctx.friend, @token_a)
      {mine, _} = phone(ctx.friend, @token_b)

      Accounts.delete_other_sessions(ctx.friend, mine)
      assert tokens_of(ctx.friend) == [@token_b]
    end

    test "an admin revoking access, and logging out on the phone itself", ctx do
      {_raw, _} = phone(ctx.friend)
      Accounts.revoke_access(ctx.friend)
      assert tokens_of(ctx.friend) == []
      refute pushed?(ctx)

      {raw, _} = phone(ctx.friend)
      Accounts.delete_session(raw)
      assert tokens_of(ctx.friend) == []
    end

    test "a session that expired gets nothing, though its row is still there", ctx do
      {_raw, session} = phone(ctx.friend)
      past = DateTime.utc_now() |> DateTime.add(-60, :second) |> DateTime.truncate(:second)
      Repo.update_all(from(s in Session, where: s.id == ^session.id), set: [expires_at: past])

      assert tokens_of(ctx.friend) == [@token_a]
      refute pushed?(ctx)
    end

    test "a suspended account gets nothing", ctx do
      {_raw, _} = phone(ctx.friend)
      now = DateTime.truncate(DateTime.utc_now(), :second)
      Repo.update_all(from(u in User, where: u.id == ^ctx.friend.id), set: [suspended_at: now])

      refute pushed?(ctx)
    end

    test "a token from before (no session) still works, for a session's time since it was registered", ctx do
      {:ok, _} = Push.register_token(ctx.friend, @token_a)
      assert Repo.get_by!(Token, token: @token_a).session_id == nil
      assert pushed?(ctx)

      old = NaiveDateTime.utc_now() |> NaiveDateTime.add(-31 * 86_400, :second) |> NaiveDateTime.truncate(:second)
      Repo.update_all(from(t in Token, where: t.token == ^@token_a), set: [updated_at: old])
      refute pushed?(ctx)
    end

    test "a token from before goes when any session of the account is ended from elsewhere", ctx do
      {:ok, _} = Push.register_token(ctx.friend, @token_a)
      {:ok, {_other, other}} = Accounts.create_session(ctx.friend)
      {:ok, {laptop, _}} = Accounts.create_session(ctx.friend)

      assert :ok = Accounts.delete_user_session(ctx.friend, other.id, laptop)
      assert tokens_of(ctx.friend) == []

      # The same with "sign out everywhere else" and with an admin revoking access.
      {:ok, _} = Push.register_token(ctx.friend, @token_a)
      Accounts.delete_other_sessions(ctx.friend, laptop)
      assert tokens_of(ctx.friend) == []

      {:ok, _} = Push.register_token(ctx.friend, @token_a)
      Accounts.revoke_access(ctx.friend)
      assert tokens_of(ctx.friend) == []
    end
  end

  describe "server channels" do
    setup do
      owner = insert_user("Dona")
      member = insert_user("Membro")
      {:ok, server} = Servers.create_server(owner, %{name: "Servidor"})
      channel = hd(Channels.list_channels(server))
      {:ok, _} = Servers.add_member(server, member)
      {:ok, _} = Push.register_token(member, @token_a)
      %{owner: owner, member: member, server: server, channel: channel}
    end

    defp post_message(conn, user, channel, content) do
      conn
      |> as(user)
      |> post(~p"/api/channels/#{channel.id}/messages", %{content: content})
      |> json_response(201)
    end

    test "an offline member gets a push that opens the channel", ctx do
      post_message(ctx.conn, ctx.owner, ctx.channel, "bom dia")

      assert_received {:push, [msg]}
      assert msg.token == @token_a
      assert msg.title == "##{ctx.channel.name} (Servidor)"
      assert msg.body == "Dona: bom dia"
      assert msg.url == "/app/servers/#{ctx.server.id}/channels/#{ctx.channel.id}"
    end

    test "a silenced channel sends no push", ctx do
      {:ok, _} = FocusMode.mute(ctx.member, ctx.channel.id)
      post_message(ctx.conn, ctx.owner, ctx.channel, "bom dia")
      refute_received {:push, _}
    end

    test "nobody who turned the phone off for the server gets a push", ctx do
      {:ok, _} = Dissonance.FocusMode.update_server(ctx.member, ctx.server.id, %{"mobile_push" => false})
      post_message(ctx.conn, ctx.owner, ctx.channel, "oi")
      refute_received {:push, _}
    end

    test "a long message is cut in the preview", ctx do
      post_message(ctx.conn, ctx.owner, ctx.channel, String.duplicate("a", 500))

      assert_received {:push, [msg]}
      assert String.length(msg.body) <= String.length("Dona: ") + 120
    end
  end

  describe "Fcm" do
    test "credentials are read from the JSON, and absent when not configured" do
      assert Fcm.credentials() == nil
    end

    test "build_message carries the title, body and the link to open" do
      body =
        Fcm.build_message(%{
          token: "t",
          title: "Título",
          body: "Corpo",
          url: "/app/dm/1",
          tag: "dm:1"
        })

      assert %{"message" => message} = body
      assert message["token"] == "t"
      assert message["notification"] == %{"title" => "Título", "body" => "Corpo"}
      assert message["data"] == %{"url" => "/app/dm/1"}
      assert message["android"]["priority"] == "HIGH"
      assert message["android"]["notification"]["tag"] == "dm:1"
      # The app creates this channel with high importance and the Dissonance sound.
      assert message["android"]["notification"]["channel_id"] == "messages_v2"
      assert message["android"]["notification"]["sound"] == "dissonance_notify"
    end

    test "build_assertion is a JWT signed with the service account key" do
      key = :public_key.generate_key({:rsa, 2048, 65_537})
      pem = :public_key.pem_encode([:public_key.pem_entry_encode(:PrivateKeyInfo, key)])
      creds = %{"client_email" => "bot@proj.iam.gserviceaccount.com", "private_key" => pem}

      jwt = Fcm.build_assertion(creds, 1_700_000_000)
      [header, claims, signature] = String.split(jwt, ".")

      assert %{"alg" => "RS256"} = header |> Base.url_decode64!(padding: false) |> Jason.decode!()

      assert %{"iss" => "bot@proj.iam.gserviceaccount.com", "iat" => 1_700_000_000, "exp" => 1_700_003_600} =
               claims |> Base.url_decode64!(padding: false) |> Jason.decode!()

      public = {:RSAPublicKey, elem(key, 2), elem(key, 3)}

      assert :public_key.verify(
               header <> "." <> claims,
               :sha256,
               Base.url_decode64!(signature, padding: false),
               public
             )
    end
  end
end
