defmodule DissonanceWeb.PresenceChannelTest do
  use ExUnit.Case, async: false

  import Phoenix.ChannelTest
  alias Dissonance.Repo
  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias DissonanceWeb.UserSocket

  @endpoint DissonanceWeb.Endpoint

  setup do
    :ok = Ecto.Adapters.SQL.Sandbox.checkout(Repo)
    Ecto.Adapters.SQL.Sandbox.mode(Repo, {:shared, self()})
    :ok
  end

  defp insert_user(overrides \\ %{}) do
    attrs =
      %{
        email: "user_#{System.unique_integer([:positive])}@example.com",
        google_sub: "sub_#{System.unique_integer([:positive])}",
        display_name: "User #{System.unique_integer([:positive])}"
      }
      |> Map.merge(overrides)

    %User{}
    |> User.changeset(attrs)
    |> Repo.insert!()
  end

  test "authenticated user can join presence:global and receives presence_state" do
    user = insert_user()
    {:ok, {token, _session}} = Accounts.create_session(user)

    {:ok, socket} = connect(UserSocket, %{"token" => token})
    assert {:ok, _reply, socket} = subscribe_and_join(socket, "presence:global", %{})

    assert socket.assigns.current_user.id == user.id
    assert_push "presence_state", %{}
  end

  describe "mobile flag" do
    defp presence_meta(user) do
      DissonanceWeb.Presence.get_by_key("presence:global", user.id).metas |> hd()
    end

    test "a connection that says it is a phone is tracked as mobile" do
      user = insert_user()
      {:ok, {token, _session}} = Accounts.create_session(user)

      {:ok, socket} = connect(UserSocket, %{"token" => token})
      {:ok, _reply, _socket} = subscribe_and_join(socket, "presence:global", %{"mobile" => true})
      assert_push "presence_state", %{}

      assert presence_meta(user).mobile == true
    end

    test "a regular connection is not mobile, and only a literal true counts" do
      user = insert_user()
      {:ok, {token, _session}} = Accounts.create_session(user)

      {:ok, socket} = connect(UserSocket, %{"token" => token})
      {:ok, _reply, _socket} = subscribe_and_join(socket, "presence:global", %{"mobile" => "true"})
      assert_push "presence_state", %{}

      assert presence_meta(user).mobile == false
    end
  end

  test "a socket without a valid session is refused (so presence:global can't be joined)" do
    assert :error = connect(UserSocket, %{})
    assert :error = connect(UserSocket, %{"token" => "not-a-session"})
  end

  test "update_status updates user status" do
    user = insert_user()
    {:ok, {token, _session}} = Accounts.create_session(user)

    {:ok, socket} = connect(UserSocket, %{"token" => token})
    {:ok, _reply, socket} = subscribe_and_join(socket, "presence:global", %{})

    ref = push(socket, "update_status", %{"status" => "dnd"})
    assert_reply ref, :ok
  end

  describe "update_voice_channel" do
    setup do
      user = insert_user()
      {:ok, {token, _session}} = Accounts.create_session(user)
      {:ok, socket} = connect(UserSocket, %{"token" => token})
      {:ok, _reply, socket} = subscribe_and_join(socket, "presence:global", %{})
      # Let :after_join finish tracking the user before updating its metadata.
      assert_push "presence_state", %{}
      {:ok, socket: socket, user: user, room: Dissonance.DataCase.voice_room(user).id}
    end

    defp voice_meta(user) do
      DissonanceWeb.Presence.get_by_key("presence:global", user.id).metas |> hd()
    end

    test "update_game publishes the character only while sharing is on", %{socket: socket, user: user} do
      character = %{"name" => "Aa", "classFile" => "MAGE", "level" => 10, "zone" => "Tirisfal", "realm" => "Forever"}
      {:ok, user} = Accounts.update_user(user, %{show_game_activity: false})

      ref = push(socket, "update_game", %{"game" => "World of Warcraft", "character" => character})
      assert_reply ref, :ok
      assert Map.get(voice_meta(user), :game) == nil

      {:ok, _} = Accounts.update_user(user, %{show_game_activity: true})

      ref = push(socket, "update_game", %{"game" => "World of Warcraft", "character" => character})
      assert_reply ref, :ok
      game = Map.get(voice_meta(user), :game)
      assert %{game: "World of Warcraft", name: "Aa", class_file: "MAGE", level: 10, zone: "Tirisfal"} = game
      assert is_integer(game.since)
      refute Map.has_key?(game, :realm)

      # The same game reported again keeps the moment it started.
      since = game.since
      ref = push(socket, "update_game", %{"game" => "World of Warcraft", "character" => %{character | "level" => 11}})
      assert_reply ref, :ok
      assert %{level: 11, since: ^since} = Map.get(voice_meta(user), :game)

      # Other games (no character) show only their name.
      ref = push(socket, "update_game", %{"game" => "Dota 2"})
      assert_reply ref, :ok
      assert %{game: "Dota 2"} = Map.get(voice_meta(user), :game)
      refute Map.has_key?(Map.get(voice_meta(user), :game), :class_file)

      ref = push(socket, "update_game", %{"game" => nil})
      assert_reply ref, :ok
      assert Map.get(voice_meta(user), :game) == nil
    end

    test "publishes mute, deafen and sharing state", %{socket: socket, user: user, room: channel_id} do

      ref =
        push(socket, "update_voice_channel", %{
          "voice_channel_id" => channel_id,
          "is_muted" => true,
          "is_deafened" => false,
          "is_sharing" => true,
          "is_video" => true
        })

      assert_reply ref, :ok
      meta = voice_meta(user)

      assert meta.voice_channel_id == channel_id
      assert meta.voice_muted == true
      assert meta.voice_deafened == false
      assert meta.voice_sharing == true
      assert meta.voice_video == true
    end

    test "the camera is cleared when leaving and never taken from a non-boolean",
         %{socket: socket, user: user, room: room} do
      ref = push(socket, "update_voice_channel", %{"voice_channel_id" => room, "is_video" => "yes"})
      assert_reply ref, :ok
      assert voice_meta(user).voice_video == false

      ref = push(socket, "update_voice_channel", %{"voice_channel_id" => room, "is_video" => true})
      assert_reply ref, :ok
      assert voice_meta(user).voice_video == true

      ref = push(socket, "update_voice_channel", %{"voice_channel_id" => nil, "is_video" => true})
      assert_reply ref, :ok
      assert voice_meta(user).voice_video == false
    end

    test "sharing is cleared when leaving the voice channel", %{socket: socket, user: user, room: room} do
      push(socket, "update_voice_channel", %{
        "voice_channel_id" => room,
        "is_sharing" => true
      })

      ref =
        push(socket, "update_voice_channel", %{
          "voice_channel_id" => nil,
          "is_sharing" => true
        })

      assert_reply ref, :ok
      meta = voice_meta(user)

      assert meta.voice_channel_id == nil
      assert meta.voice_sharing == false
    end

    test "only literal booleans are accepted as state", %{socket: socket, user: user, room: room} do
      ref =
        push(socket, "update_voice_channel", %{
          "voice_channel_id" => room,
          "is_muted" => "true",
          "is_sharing" => "yes"
        })

      assert_reply ref, :ok
      meta = voice_meta(user)

      assert meta.voice_muted == false
      assert meta.voice_sharing == false
    end
  end
end
