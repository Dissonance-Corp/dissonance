defmodule DissonanceWeb.DmCallControllerTest do
  # The calls live in one process (Dissonance.DmCalls), which writes the call's line: shared sandbox.
  use DissonanceWeb.ConnCase, async: false

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.DirectMessaging
  alias Dissonance.DmCalls

  import Ecto.Query

  setup do
    DmCalls.reset()
    on_exit(fn -> DmCalls.reset() end)
    :ok
  end

  defp insert_user(name) do
    %User{}
    |> User.changeset(%{
      email: "call_#{System.unique_integer([:positive])}@example.com",
      google_sub: "sub_#{System.unique_integer([:positive])}",
      display_name: name
    })
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  defp friends_with_conversation do
    ana = insert_user("Ana")
    bruno = insert_user("Bruno")
    :ok = Dissonance.DataCase.befriend(ana, bruno)
    {:ok, _} = Dissonance.Push.register_token(bruno, "token-#{bruno.id}")
    {:ok, conv} = DirectMessaging.get_or_create_conversation(ana.id, bruno.id)
    {ana, bruno, conv}
  end

  defp call_lines(conv_id) do
    conv_id
    |> DirectMessaging.list_messages()
    |> Map.fetch!(:messages)
    |> Enum.filter(&(&1.kind == "call"))
  end

  test "a call rings for the other, who answers it: both get a token for the call's own room", %{
    conn: conn
  } do
    {ana, bruno, conv} = friends_with_conversation()
    DissonanceWeb.Endpoint.subscribe("user:#{bruno.id}")

    data =
      conn |> as(ana) |> post(~p"/api/dm/#{conv.id}/call", %{video: true}) |> json_response(200)

    assert data["data"]["call"]["state"] == "ringing"
    assert data["data"]["call"]["video"] == true
    assert data["data"]["call"]["calleeId"] == bruno.id
    assert data["data"]["voice"]["room"] == "dm:" <> conv.id
    assert is_binary(data["data"]["voice"]["token"])

    assert_receive %Phoenix.Socket.Broadcast{
      event: "dm_call",
      payload: %{state: "ringing", callerName: "Ana"}
    }

    # And their phone rings.
    assert_received {:push, [%{tag: "call:" <> _, body: "Chamada de vídeo"}]}

    assert [%{"state" => "ringing"}] =
             conn |> as(bruno) |> get(~p"/api/dm-calls") |> json_response(200) |> Map.get("data")

    answered = conn |> as(bruno) |> post(~p"/api/dm/#{conv.id}/call/accept") |> json_response(200)
    assert answered["data"]["call"]["state"] == "active"
    assert answered["data"]["voice"]["room"] == "dm:" <> conv.id
    assert Enum.sort(answered["data"]["call"]["participants"]) == Enum.sort([ana.id, bruno.id])
    assert_receive %Phoenix.Socket.Broadcast{event: "dm_call", payload: %{state: "active"}}

    # Both leave: the call ends and the conversation says how long it lasted.
    conn |> as(ana) |> post(~p"/api/dm/#{conv.id}/call/leave") |> response(204)

    assert [] !=
             conn |> as(bruno) |> get(~p"/api/dm-calls") |> json_response(200) |> Map.get("data")

    conn |> as(bruno) |> post(~p"/api/dm/#{conv.id}/call/leave") |> response(204)

    assert_receive %Phoenix.Socket.Broadcast{
      event: "dm_call",
      payload: %{state: "ended", reason: "ended"}
    }

    assert [] ==
             conn |> as(bruno) |> get(~p"/api/dm-calls") |> json_response(200) |> Map.get("data")

    assert [%{author_id: author, meta: %{"missed" => false, "video" => true, "seconds" => s}}] =
             call_lines(conv.id)

    assert author == ana.id and is_integer(s)
  end

  test "nobody answers: the call is missed and the conversation says so" do
    {ana, bruno, conv} = friends_with_conversation()
    DissonanceWeb.Endpoint.subscribe("user:#{ana.id}")
    {:ok, _} = DmCalls.start(conv.id, ana, false)

    assert_receive %Phoenix.Socket.Broadcast{
                     event: "dm_call",
                     payload: %{state: "ended", reason: "missed"}
                   },
                   2_000

    assert [%{meta: %{"missed" => true, "video" => false}}] = call_lines(conv.id)
    assert {:error, :no_call} = DmCalls.accept(conv.id, bruno)
  end

  test "said no to, or given up by the caller", %{conn: conn} do
    {ana, bruno, conv} = friends_with_conversation()

    {:ok, _} = DmCalls.start(conv.id, ana, false)
    # Only the one called can say no.
    assert conn |> as(ana) |> post(~p"/api/dm/#{conv.id}/call/decline") |> json_response(404)
    conn |> as(bruno) |> post(~p"/api/dm/#{conv.id}/call/decline") |> response(204)
    assert [%{meta: %{"missed" => true, "declined" => true}}] = call_lines(conv.id)

    {:ok, _} = DmCalls.start(conv.id, ana, false)
    :ok = DmCalls.leave(conv.id, ana)
    assert length(call_lines(conv.id)) == 2
    assert DmCalls.list_for(bruno) == []
  end

  test "calling back while being called answers the call" do
    {ana, bruno, conv} = friends_with_conversation()
    {:ok, %{state: "ringing"}} = DmCalls.start(conv.id, ana, false)
    assert {:ok, %{state: "active"}} = DmCalls.start(conv.id, bruno, true)
  end

  test "a call going on can be rejoined; LiveKit saying someone left counts as leaving" do
    {ana, bruno, conv} = friends_with_conversation()
    {:ok, _} = DmCalls.start(conv.id, ana, false)
    assert {:error, :no_call} = DmCalls.rejoin(conv.id, bruno)
    {:ok, _} = DmCalls.accept(conv.id, bruno)

    DmCalls.participant_left("dm:" <> conv.id, ana.id)
    assert [%{participants: [only]}] = DmCalls.list_for(bruno)
    assert only == bruno.id
    assert {:ok, %{participants: both}} = DmCalls.rejoin(conv.id, ana)
    assert length(both) == 2

    # Another room's events are not a call's.
    assert :ok = DmCalls.participant_left(conv.id, ana.id)
    DmCalls.participant_left("dm:" <> conv.id, ana.id)
    DmCalls.participant_left("dm:" <> conv.id, bruno.id)
    assert DmCalls.list_for(ana) == []
  end

  test "only the two friends of a direct conversation", %{conn: conn} do
    {ana, bruno, conv} = friends_with_conversation()
    carla = insert_user("Carla")

    # Not in the conversation.
    assert conn |> as(carla) |> post(~p"/api/dm/#{conv.id}/call") |> json_response(404)

    # A group is not a call between two.
    :ok = Dissonance.DataCase.befriend(ana, carla)
    {:ok, group} = DirectMessaging.create_group(ana, [bruno.id, carla.id])

    assert %{"error" => "not_direct"} =
             conn |> as(ana) |> post(~p"/api/dm/#{group.id}/call") |> json_response(422)

    # No longer friends.
    {:ok, _} = Dissonance.Friendships.remove_friend(ana, bruno.id)

    assert %{"error" => "not_friends"} =
             conn |> as(ana) |> post(~p"/api/dm/#{conv.id}/call") |> json_response(403)
  end

  test "in an encrypted conversation, only an app that encrypts calls gets a token", %{
    conn: conn
  } do
    {ana, bruno, conv} = friends_with_conversation()

    {1, _} =
      Repo.update_all(
        from(c in Dissonance.DirectMessaging.Conversation, where: c.id == ^conv.id),
        set: [e2ee: "mls1"]
      )

    # An app from before docs/e2ee.md section 16: refused, and nothing rings.
    assert %{"error" => "update_required"} =
             conn |> as(ana) |> post(~p"/api/dm/#{conv.id}/call") |> json_response(409)

    assert DmCalls.list_for(bruno) == []

    # One that encrypts calls.
    assert %{"data" => %{"voice" => %{"token" => _}}} =
             conn
             |> as(ana)
             |> post(~p"/api/dm/#{conv.id}/call", %{e2ee: "mls1"})
             |> json_response(200)

    assert %{"error" => "update_required"} =
             conn |> as(bruno) |> post(~p"/api/dm/#{conv.id}/call/accept") |> json_response(409)

    assert %{"data" => %{"voice" => %{"token" => _}}} =
             conn
             |> as(bruno)
             |> post(~p"/api/dm/#{conv.id}/call/accept", %{e2ee: "mls1"})
             |> json_response(200)

    assert %{"error" => "update_required"} =
             conn |> as(bruno) |> post(~p"/api/dm/#{conv.id}/call/join") |> json_response(409)
  end
end
