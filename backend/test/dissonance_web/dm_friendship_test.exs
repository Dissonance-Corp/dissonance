defmodule DissonanceWeb.DmFriendshipTest do
  @moduledoc """
  Direct messages are between friends.

  Before, anyone signed in could open a conversation with any user id (or email) and
  send there, friend or not; unfriending didn't stop it either.
  """
  # Not async: the DM channel process shares the sandbox.
  use DissonanceWeb.ConnCase, async: false

  import Phoenix.ChannelTest, only: [subscribe_and_join: 3, assert_reply: 3]
  require Phoenix.ChannelTest

  alias Dissonance.{Accounts, DirectMessaging, Friendships}
  alias Dissonance.Accounts.User
  alias DissonanceWeb.UserSocket

  defp user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "#{name}_#{n}@example.com", google_sub: "#{name}_sub_#{n}", display_name: name})
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  defp socket_for(user) do
    {:ok, {token, _}} = Accounts.create_session(user)
    {:ok, socket} = Phoenix.ChannelTest.connect(UserSocket, %{"token" => token})
    socket
  end

  describe "opening a conversation" do
    test "with a stranger is refused", %{conn: conn} do
      ana = user("ana")
      stranger = user("estranho")

      assert %{"error" => "not_friends"} = conn |> as(ana) |> post(~p"/api/dm", %{userId: stranger.id}) |> json_response(403)
      assert DirectMessaging.list_conversations(stranger) == []
    end

    test "with a pending request is refused too", %{conn: conn} do
      ana = user("ana")
      bruno = user("bruno")
      {:ok, _} = Friendships.send_request(ana, bruno.id)

      assert conn |> as(ana) |> post(~p"/api/dm", %{userId: bruno.id}) |> json_response(403)
    end

    test "with a friend works", %{conn: conn} do
      ana = user("ana")
      bruno = user("bruno")
      Dissonance.DataCase.befriend(ana, bruno)

      assert %{"data" => %{"id" => _, "canSend" => true}} =
               conn |> as(ana) |> post(~p"/api/dm", %{userId: bruno.id}) |> json_response(201)

      assert [%{"canSend" => true}] = conn |> as(ana) |> get(~p"/api/dm") |> json_response(200) |> Map.get("data")
    end

    test "an old conversation still opens after unfriending, to read it", %{conn: conn} do
      ana = user("ana")
      bruno = user("bruno")
      Dissonance.DataCase.befriend(ana, bruno)
      {:ok, conv} = DirectMessaging.open_conversation(ana.id, bruno.id)
      {:ok, _} = Friendships.remove_friend(ana, bruno.id)

      assert %{"data" => %{"id" => id, "canSend" => false}} =
               conn |> as(bruno) |> post(~p"/api/dm", %{userId: ana.id}) |> json_response(201)

      assert id == conv.id
      assert [%{"canSend" => false}] = conn |> as(bruno) |> get(~p"/api/dm") |> json_response(200) |> Map.get("data")
      assert %{"data" => %{"canSend" => false}} = conn |> as(ana) |> get(~p"/api/dm/#{conv.id}") |> json_response(200)
      assert conn |> as(bruno) |> get(~p"/api/dm/#{conv.id}/messages") |> json_response(200)
    end
  end

  describe "sending" do
    setup do
      ana = user("ana")
      bruno = user("bruno")
      Dissonance.DataCase.befriend(ana, bruno)
      {:ok, conv} = DirectMessaging.open_conversation(ana.id, bruno.id)
      %{ana: ana, bruno: bruno, conv: conv}
    end

    test "between friends works, over REST and the channel", %{conn: conn, ana: ana, conv: conv} do
      assert conn |> as(ana) |> post(~p"/api/dm/#{conv.id}/messages", %{content: "oi"}) |> json_response(201)

      {:ok, _, s} = subscribe_and_join(socket_for(ana), "dm:#{conv.id}", %{})
      ref = Phoenix.ChannelTest.push(s, "new_message", %{"content" => "tudo bem?"})
      assert_reply ref, :ok, %{id: _}
    end

    test "stops for both once they are no longer friends", %{conn: conn, ana: ana, bruno: bruno, conv: conv} do
      {:ok, _} = Friendships.remove_friend(bruno, ana.id)

      for who <- [ana, bruno] do
        assert %{"error" => "not_friends"} =
                 conn |> as(who) |> post(~p"/api/dm/#{conv.id}/messages", %{content: "oi"}) |> json_response(403)

        {:ok, _, s} = subscribe_and_join(socket_for(who), "dm:#{conv.id}", %{})
        ref = Phoenix.ChannelTest.push(s, "new_message", %{"content" => "oi"})
        assert_reply ref, :error, %{reason: "not_friends"}
      end

      assert DirectMessaging.list_messages(conv.id).messages == []
    end
  end
end
