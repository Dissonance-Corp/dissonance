defmodule DissonanceWeb.BlocksTest do
  @moduledoc "Blocking: friendship ends, no requests or DMs, a list to undo it."
  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.{Accounts, Blocks, DirectMessaging, Friendships}
  alias Dissonance.Accounts.User
  alias Dissonance.Friendships.Friendship

  defp user!(name) do
    n = System.unique_integer([:positive])

    Repo.insert!(%User{
      username: "#{name}#{n}",
      email: "#{name}#{n}@example.com",
      display_name: String.capitalize(name)
    })
  end

  defp as(user) do
    {:ok, {token, _}} = Accounts.create_session(user)
    build_conn() |> init_test_session(%{token: token})
  end

  defp friends!(a, b, status \\ "accepted"),
    do: Repo.insert!(%Friendship{requester_id: a.id, addressee_id: b.id, status: status})

  test "blocking ends the friendship (both hear it), and DMs close" do
    ana = user!("ana")
    bruno = user!("bruno")
    f = friends!(ana, bruno)
    assert {:ok, _} = DirectMessaging.open_conversation(ana.id, bruno.id)

    DissonanceWeb.Endpoint.subscribe("user:#{ana.id}")
    DissonanceWeb.Endpoint.subscribe("user:#{bruno.id}")

    assert %{"data" => %{"blocked" => true}} =
             as(ana) |> post("/api/users/#{bruno.id}/block") |> json_response(200)

    refute Friendships.friends?(ana.id, bruno.id)
    refute Repo.get(Friendship, f.id)

    assert_receive %Phoenix.Socket.Broadcast{
      topic: "user:" <> _,
      event: "friend_removed",
      payload: %{id: id}
    }

    assert id == f.id

    assert_receive %Phoenix.Socket.Broadcast{
      event: "blocks_changed",
      payload: %{userId: uid, blocked: true}
    }

    assert uid == bruno.id

    # The conversation stays, but nobody can send in it.
    {:ok, conv} = DirectMessaging.open_conversation(ana.id, bruno.id)
    refute DirectMessaging.can_send?(conv.id, ana.id)
    refute DirectMessaging.can_send?(conv.id, bruno.id)
  end

  test "a pending request ends too, and no new one either way (with the usual refusal)" do
    ana = user!("ana")
    bruno = user!("bruno")
    friends!(bruno, ana, "pending")

    as(ana) |> post("/api/users/#{bruno.id}/block") |> json_response(200)
    assert Friendships.get_friendship(ana.id, bruno.id) == nil

    for {from, to} <- [{bruno, ana}, {ana, bruno}] do
      assert %{"error" => "Unable to send friend request"} =
               as(from)
               |> post("/api/friends/requests", %{target: to.username})
               |> json_response(403)
    end

    assert {:error, :not_friends} = DirectMessaging.open_conversation(bruno.id, ana.id)
  end

  test "the list, and unblocking (the friendship doesn't come back; requests work again)" do
    ana = user!("ana")
    bruno = user!("bruno")
    carla = user!("carla")
    friends!(ana, bruno)

    as(ana) |> post("/api/users/#{bruno.id}/block") |> json_response(200)
    as(ana) |> post("/api/users/#{carla.id}/block") |> json_response(200)
    # Twice is fine.
    as(ana) |> post("/api/users/#{carla.id}/block") |> json_response(200)

    data = as(ana) |> get("/api/me/blocks") |> json_response(200) |> Map.get("data")
    assert Enum.map(data, & &1["userId"]) |> Enum.sort() == Enum.sort([bruno.id, carla.id])
    assert Enum.all?(data, &(&1["displayName"] && &1["blockedAt"]))
    # Bruno's own list is empty: being blocked isn't shown to him.
    assert [] = as(bruno) |> get("/api/me/blocks") |> json_response(200) |> Map.get("data")

    assert %{"data" => %{"blocked" => false}} =
             as(ana) |> delete("/api/users/#{bruno.id}/block") |> json_response(200)

    refute Blocks.between?(ana.id, bruno.id)
    refute Friendships.friends?(ana.id, bruno.id)

    assert as(bruno)
           |> post("/api/friends/requests", %{target: ana.username})
           |> json_response(201)
  end

  test "not yourself, nor someone who doesn't exist" do
    ana = user!("ana")
    assert as(ana) |> post("/api/users/#{ana.id}/block") |> json_response(422)
    assert as(ana) |> post("/api/users/#{Ecto.UUID.generate()}/block") |> json_response(404)
    assert as(ana) |> post("/api/users/nope/block") |> json_response(404)
    assert build_conn() |> get("/api/me/blocks") |> json_response(401)
  end

  test "in a shared server, a blocked author's messages don't reach the blocker's unread marks or pushes" do
    bruno = user!("bruno")
    ana = user!("ana")
    carla = user!("carla")
    {:ok, server} = Dissonance.Servers.create_server(bruno, %{name: "Shared"})
    channel = hd(Dissonance.Channels.list_channels(server))
    {:ok, _} = Dissonance.Servers.add_member(server, ana)
    {:ok, _} = Dissonance.Servers.add_member(server, carla)
    as(ana) |> post("/api/users/#{bruno.id}/block") |> json_response(200)

    DissonanceWeb.Endpoint.subscribe("user:#{ana.id}")
    DissonanceWeb.Endpoint.subscribe("user:#{carla.id}")

    as(bruno)
    |> post("/api/channels/#{channel.id}/messages", %{content: "@#{ana.display_name} oi"})
    |> json_response(201)

    ana_id = ana.id
    carla_id = carla.id

    assert_receive %Phoenix.Socket.Broadcast{
      topic: "user:" <> ^carla_id,
      event: "new_server_message"
    }

    refute_receive %Phoenix.Socket.Broadcast{
                     topic: "user:" <> ^ana_id,
                     event: "new_server_message"
                   },
                   100
  end

  test "without_blockers keeps everyone who didn't block the author" do
    ana = user!("ana")
    bruno = user!("bruno")
    carla = user!("carla")
    as(ana) |> post("/api/users/#{bruno.id}/block") |> json_response(200)
    assert Blocks.without_blockers([ana.id, carla.id], bruno.id) == [carla.id]
    # One way only: Bruno still hears from Ana.
    assert Blocks.without_blockers([bruno.id], ana.id) == [bruno.id]
    assert Blocks.without_blockers([], bruno.id) == []
  end
end
