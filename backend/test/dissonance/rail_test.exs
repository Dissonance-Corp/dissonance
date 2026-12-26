defmodule Dissonance.RailTest do
  @moduledoc "The server rail: what is kept, merged and broadcast."

  use Dissonance.DataCase, async: true

  alias Dissonance.{Rail, Servers}
  alias Dissonance.Accounts.User
  alias Dissonance.Servers.ServerMember

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "rail_#{n}@example.com",
      google_sub: "rail_sub_#{n}",
      display_name: name
    })
    |> Repo.insert!()
  end

  defp server(owner, name) do
    {:ok, server} = Servers.create_server(owner, %{name: name})
    server
  end

  # Joined `minutes` ago (several servers are made in the same second here).
  defp joined(server, user, minutes) do
    at = DateTime.utc_now() |> DateTime.add(-minutes * 60) |> DateTime.truncate(:second)

    from(m in ServerMember, where: m.server_id == ^server.id and m.user_id == ^user.id)
    |> Repo.update_all(set: [joined_at: at])
  end

  setup do
    me = insert_user("Ana")
    a = server(me, "Alfa")
    b = server(me, "Bravo")
    c = server(me, "Charlie")
    %{me: me, a: a, b: b, c: c}
  end

  test "with nothing saved, the rail is the servers by name", %{me: me, a: a, b: b, c: c} do
    assert Rail.get(me) == [%{"server" => a.id}, %{"server" => b.id}, %{"server" => c.id}]
  end

  test "an order and a folder are kept", %{me: me, a: a, b: b, c: c} do
    items = [
      %{"server" => c.id},
      %{"folder" => "f1", "name" => " Jogos ", "color" => 3, "servers" => [b.id, a.id]}
    ]

    folder = %{"folder" => "f1", "name" => "Jogos", "color" => 3, "servers" => [b.id, a.id]}

    assert Rail.put(me, items) == {:ok, [%{"server" => c.id}, folder]}
    assert Rail.get(me) == [%{"server" => c.id}, folder]
  end

  test "unknown servers, repeats and empty folders are dropped; a folder of one is its server",
       %{me: me, a: a, b: b, c: c} do
    stranger = server(insert_user("Bruno"), "Alheio")

    items = [
      %{"server" => a.id},
      %{"server" => stranger.id},
      %{"server" => a.id},
      %{"folder" => "empty", "servers" => [stranger.id]},
      %{"folder" => "one", "name" => "Só um", "servers" => [a.id, b.id]},
      %{"server" => c.id}
    ]

    assert Rail.put(me, items) ==
             {:ok, [%{"server" => a.id}, %{"server" => b.id}, %{"server" => c.id}]}
  end

  test "servers joined since go on top, newest first; left ones disappear", %{
    me: me,
    a: a,
    b: b,
    c: c
  } do
    {:ok, _} = Rail.put(me, [%{"server" => c.id}, %{"folder" => "f", "servers" => [a.id, b.id]}])

    other = insert_user("Carla")
    d = server(other, "Delta")
    e = server(other, "Eco")
    {:ok, _} = Servers.add_member(d, me)
    {:ok, _} = Servers.add_member(e, me)
    joined(d, me, 10)
    joined(e, me, 1)
    :ok = leave(b, me)

    assert Rail.get(me) == [
             %{"server" => e.id},
             %{"server" => d.id},
             %{"server" => c.id},
             %{"server" => a.id}
           ]
  end

  test "malformed entries are refused", %{me: me, a: a, b: b} do
    for bad <- [
          [%{"server" => "not-a-uuid"}],
          [%{"server" => a.id, "extra" => 1}],
          [%{"folder" => "f", "servers" => [a.id, b.id], "color" => 9}],
          [%{"folder" => "f", "servers" => [a.id, b.id], "name" => String.duplicate("x", 33)}],
          [%{"folder" => "f", "servers" => "nope"}],
          [%{"nothing" => true}]
        ] do
      assert {:error, :invalid} = Rail.put(me, bad), inspect(bad)
    end

    assert {:error, :invalid} = Rail.put(me, "nope")
  end

  test "a folder without an id gets one, and two with the same id are told apart", %{
    me: me,
    a: a,
    b: b,
    c: c
  } do
    stranger_free = insert_user("Dani")
    d = server(stranger_free, "Delta")
    {:ok, _} = Servers.add_member(d, me)

    {:ok, [%{"folder" => made}, %{"folder" => "kept"}]} =
      Rail.put(me, [
        %{"servers" => [a.id, b.id]},
        %{"folder" => "kept", "servers" => [c.id, d.id]}
      ])

    assert is_binary(made) and made != "kept"

    {:ok, [%{"folder" => "same"}, %{"folder" => other}]} =
      Rail.put(me, [
        %{"folder" => "same", "servers" => [a.id, b.id]},
        %{"folder" => "same", "servers" => [c.id, d.id]}
      ])

    assert other != "same"
  end

  test "a change reaches the person's other devices", %{me: me, a: a, b: b, c: c} do
    DissonanceWeb.Endpoint.subscribe("user:#{me.id}")
    {:ok, items} = Rail.put(me, [%{"server" => b.id}, %{"server" => a.id}, %{"server" => c.id}])

    assert_receive %Phoenix.Socket.Broadcast{event: "rail_updated", payload: %{items: ^items}}
  end

  defp leave(server, user) do
    {:ok, _} = Servers.remove_member(server, user)
    :ok
  end
end
