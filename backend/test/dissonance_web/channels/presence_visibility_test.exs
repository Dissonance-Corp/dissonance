defmodule DissonanceWeb.PresenceVisibilityTest do
  @moduledoc """
  Presence follows the profile's rule: you see yourself, your friends and the people who
  share a server with you. Nobody else's status, call or game.

  Before, `presence:global` sent everyone's presence to every signed-in user, and the
  client could put any room id, name or avatar in its own presence.
  """
  use DissonanceWeb.ConnCase, async: false

  import Phoenix.ChannelTest, only: [subscribe_and_join: 3, assert_push: 2, refute_push: 2, assert_reply: 3, assert_reply: 2]
  require Phoenix.ChannelTest

  alias Dissonance.{Accounts, Friendships, Servers}
  alias Dissonance.Accounts.User
  alias DissonanceWeb.{Presence, UserSocket}

  defp user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "#{name}_#{n}@example.com", google_sub: "#{name}_sub_#{n}", display_name: name})
    |> Repo.insert!()
  end

  # Connects `user` to presence:global and returns the socket and the first presence_state.
  defp open(user, payload \\ %{}) do
    {:ok, {token, _}} = Accounts.create_session(user)
    {:ok, socket} = Phoenix.ChannelTest.connect(UserSocket, %{"token" => token})
    {:ok, _, socket} = subscribe_and_join(socket, "presence:global", payload)
    assert_push "presence_state", state
    {socket, state}
  end

  # `user` online, tracked from another process: only the socket of the user under test
  # pushes to this test's mailbox (assert_push can't tell sockets apart).
  defp online_elsewhere(user) do
    parent = self()

    spawn_link(fn ->
      {:ok, _} = Presence.track(self(), "presence:global", user.id, %{user_id: user.id, status: "online"})
      send(parent, :online)
      Process.sleep(:infinity)
    end)

    assert_receive :online, 2_000
    tracked(user)
  end

  # Waits until `user` is tracked (their own :after_join ran).
  defp tracked(user) do
    Enum.find_value(1..100, fn _ ->
      if Presence.get_by_key("presence:global", user.id) != [], do: true, else: Process.sleep(10) && nil
    end) || flunk("#{user.display_name} was never tracked")
  end

  defp befriend(a, b) do
    {:ok, request} = Friendships.send_request(a, b.id)
    {:ok, _} = Friendships.accept_request(b, request.id)
  end

  defp meta(user), do: Presence.get_by_key("presence:global", user.id).metas |> hd()

  describe "who is listed" do
    test "a stranger is left out of the state and of the diffs" do
      ana = user("ana")
      stranger = user("estranho")
      stranger_id = stranger.id
      online_elsewhere(stranger)

      {_socket, state} = open(ana)
      refute Map.has_key?(state, stranger_id)

      # A second connection of the stranger: nothing about them reaches Ana.
      online_elsewhere(stranger)
      refute_push "presence_diff", %{joins: %{^stranger_id => _}}
    end

    test "people who share a server see each other" do
      ana = user("ana")
      bruno = user("bruno")
      {:ok, server} = Servers.create_server(ana, %{name: "Casa"})
      {:ok, _} = Servers.add_member(server, bruno)

      online_elsewhere(bruno)
      {_a, state} = open(ana)
      assert Map.has_key?(state, bruno.id)
    end

    test "friends see each other" do
      ana = user("ana")
      bruno = user("bruno")
      befriend(ana, bruno)

      online_elsewhere(bruno)
      {_a, state} = open(ana)
      assert Map.has_key?(state, bruno.id)
    end

    test "accepting a friendship shows them at once; undoing it hides them" do
      ana = user("ana")
      bruno = user("bruno")
      bruno_id = bruno.id
      online_elsewhere(bruno)
      {_a, state} = open(ana)
      refute Map.has_key?(state, bruno_id)

      befriend(ana, bruno)
      assert_push "presence_diff", %{joins: %{^bruno_id => _}}

      {:ok, _} = Friendships.remove_friend(ana, bruno_id)
      assert_push "presence_diff", %{leaves: %{^bruno_id => _}}
    end

    test "joining a server by invite shows its members at once" do
      ana = user("ana")
      bruno = user("bruno")
      ana_id = ana.id
      {:ok, server} = Servers.create_server(ana, %{name: "Casa"})
      {:ok, invite} = Servers.create_invite(server, ana)
      online_elsewhere(ana)
      {_b, state} = open(bruno)
      refute Map.has_key?(state, ana_id)

      {:ok, _} = Servers.consume_invite(invite.code, bruno)
      assert_push "presence_diff", %{joins: %{^ana_id => _}}
    end

    test "the REST endpoints follow the same rule", %{conn: conn} do
      ana = user("ana")
      stranger = user("estranho")
      online_elsewhere(stranger)

      {:ok, {token, _}} = Accounts.create_session(ana)
      conn = init_test_session(conn, %{token: token})

      refute Map.has_key?(conn |> get(~p"/api/presence") |> json_response(200) |> Map.get("data"), stranger.id)

      assert %{"data" => %{"online" => false, "status" => "offline"}} =
               conn |> get(~p"/api/users/#{stranger.id}/presence") |> json_response(200)
    end
  end

  describe "what the client may claim" do
    test "a room of a server they aren't in is not published" do
      ana = user("ana")
      outsider = user("fora")
      room = Dissonance.DataCase.voice_room(ana)
      {socket, _} = open(outsider)

      ref = Phoenix.ChannelTest.push(socket, "update_voice_channel", %{"voice_channel_id" => room.id})
      assert_reply ref, :error, %{reason: "invalid_voice_channel"}
      assert meta(outsider).voice_channel_id == nil
    end

    test "made-up and text channel ids are refused too" do
      ana = user("ana")
      {:ok, server} = Servers.create_server(ana, %{name: "Casa"})
      text = Repo.get_by!(Dissonance.Channels.Channel, server_id: server.id, is_default: true)
      {socket, _} = open(ana)

      for id <- [Ecto.UUID.generate(), text.id, "não-é-uuid"] do
        ref = Phoenix.ChannelTest.push(socket, "update_voice_channel", %{"voice_channel_id" => id})
        assert_reply ref, :error, %{reason: "invalid_voice_channel"}
      end

      assert meta(ana).voice_channel_id == nil
    end

    test "a room in the join payload is checked as well" do
      ana = user("ana")
      outsider = user("fora")
      room = Dissonance.DataCase.voice_room(ana)
      {_socket, _} = open(outsider, %{"voice" => %{"voice_channel_id" => room.id}})
      assert meta(outsider).voice_channel_id == nil
    end

    test "server mute comes from the database, not the client" do
      ana = user("ana")
      room = Dissonance.DataCase.voice_room(ana)
      {socket, _} = open(ana)

      ref = Phoenix.ChannelTest.push(socket, "update_voice_channel", %{"voice_channel_id" => room.id, "is_server_muted" => true})
      assert_reply ref, :ok
      assert meta(ana).voice_channel_id == room.id
      assert meta(ana).voice_server_muted == false
    end

    test "update_profile publishes the stored name and avatar, not the message's" do
      ana = user("ana")
      {socket, _} = open(ana)

      ref = Phoenix.ChannelTest.push(socket, "update_profile", %{"display_name" => "Admin", "avatar_url" => "https://evil.example/x.png"})
      assert_reply ref, :ok
      assert %{display_name: "ana", avatar_url: nil} = meta(ana)

      {:ok, _} = Accounts.update_user(ana, %{display_name: "Ana Clara"})
      ref = Phoenix.ChannelTest.push(socket, "update_profile", %{})
      assert_reply ref, :ok
      assert meta(ana).display_name == "Ana Clara"
    end
  end
end
