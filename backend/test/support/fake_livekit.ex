defmodule Dissonance.FakeLiveKit do
  @moduledoc """
  Stands in for LiveKit's server API in tests (`config/test.exs` sends every call of
  `Dissonance.LiveKit` here instead of over the network).

  A test that wants rooms calls `put_rooms/1`; from then on the calls made by that test's
  process (and by the tasks it starts) see those rooms:

      Dissonance.FakeLiveKit.put_rooms(%{channel.id => [member.id]})

    * `ListParticipants` answers who is in the room;
    * `UpdateParticipant` and `RemoveParticipant` work for someone who is in it (a removal
      takes them out) and answer 404 otherwise, as LiveKit does;
    * each of those two that worked is sent to the test as `{:livekit, method, body}`
      (`body` with string keys), so it can `assert_receive` what LiveKit was told.

  A test that never called `put_rooms/1` gets 503 for everything, which the app reads as
  "LiveKit could not be asked": what happened before, when nothing listened at its address.
  """
  @behaviour Plug

  @table __MODULE__

  @doc "Creates the table the rooms are kept in. Once, in `test_helper.exs`."
  def setup do
    :ets.new(@table, [:named_table, :public, :set])
    :ok
  end

  @doc "The rooms the calling test sees: `%{room => [identity]}` (ids as given, read as text)."
  def put_rooms(rooms) when is_map(rooms) do
    state = Map.new(rooms, fn {room, ids} -> {to_string(room), Enum.map(ids, &to_string/1)} end)
    test = self()
    :ets.insert(@table, {test, state})
    ExUnit.Callbacks.on_exit(fn -> :ets.delete(@table, test) end)
    :ok
  end

  @doc "From now on LiveKit cannot be asked, for the calling test: every call gets 503."
  def down do
    test = self()
    :ets.insert(@table, {test, :down})
    ExUnit.Callbacks.on_exit(fn -> :ets.delete(@table, test) end)
    :ok
  end

  @doc "Who is in `room` now, for the calling test."
  def participants(room) do
    case :ets.lookup(@table, self()) do
      [{_, %{} = state}] -> Map.get(state, to_string(room), [])
      _ -> []
    end
  end

  @impl true
  def init(opts), do: opts

  @impl true
  def call(conn, _opts) do
    {:ok, raw, conn} = Plug.Conn.read_body(conn)
    body = if raw == "", do: %{}, else: Jason.decode!(raw)
    method = List.last(conn.path_info)

    case owner() do
      nil -> answer(conn, 503, %{"msg" => "no rooms set up for this test"})
      {_pid, :down} -> answer(conn, 503, %{"msg" => "down"})
      {pid, state} -> handle(conn, method, body, pid, state)
    end
  end

  # The test this call belongs to: the calling process or one of the processes that started it.
  defp owner do
    Enum.find_value([self() | Process.get(:"$callers", [])], fn pid ->
      case :ets.lookup(@table, pid) do
        [{^pid, state}] -> {pid, state}
        [] -> nil
      end
    end)
  end

  defp handle(conn, "ListParticipants", %{"room" => room}, _pid, state) do
    people = for id <- Map.get(state, room, []), do: %{"identity" => id}
    answer(conn, 200, %{"participants" => people})
  end

  defp handle(conn, method, %{"room" => room, "identity" => id} = body, pid, state)
       when method in ["UpdateParticipant", "RemoveParticipant"] do
    if id in Map.get(state, room, []) do
      if method == "RemoveParticipant",
        do: :ets.insert(@table, {pid, Map.update!(state, room, &List.delete(&1, id))})

      send(pid, {:livekit, method, body})
      answer(conn, 200, %{})
    else
      answer(conn, 404, %{"code" => "not_found"})
    end
  end

  defp handle(conn, _method, _body, _pid, _state), do: answer(conn, 400, %{"code" => "bad_route"})

  defp answer(conn, status, body) do
    conn
    |> Plug.Conn.put_resp_content_type("application/json")
    |> Plug.Conn.send_resp(status, Jason.encode!(body))
  end
end
