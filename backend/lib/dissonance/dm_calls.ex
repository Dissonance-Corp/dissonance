defmodule Dissonance.DmCalls do
  @moduledoc """
  Calls between two friends, from their direct conversation: voice or video, in a LiveKit room
  of their own (`"dm:<conversation id>"`), the same as a voice channel's but only for the two.

  A call goes through:

    * `ringing`: one called (`start/3`); the other's apps ring (and get a push). It stops after
      `ring_ms` (missed), when the caller gives up (`leave/2`) or the other says no (`decline/2`).
      The other calling back meanwhile answers it.
    * `active`: the other answered (`accept/2`). It lasts while someone is in it: it ends when both
      left (`leave/2`), or when LiveKit says the room has been empty for a while (an app that
      closed without saying goodbye).
    * then it is gone, and the conversation gets a line about it: a missed call, or how long it
      lasted (`DirectMessaging.call_line/3`).

  Every change goes to both people's own topics (`user:<id>`) as `dm_call` with `view/1`, so all
  their apps (several windows, the phone) agree: answering on one stops the ringing on the others.

  The state lives in this process (one backend node, like `Dissonance.Accounts.NativeAuth`): a
  restart forgets the calls, and the apps, which are still in the LiveKit room, simply carry on.

  **With someone of another instance** the call is hosted by the conversation's hub, here when
  it is hosted here (`Dissonance.Federation.DirectCalls`): their card is the other person, in the
  room under their id at home (which their app knows as its own), and every change also goes to
  their instance.
  """

  use GenServer

  require Logger

  alias Dissonance.Accounts.User
  alias Dissonance.DirectMessaging

  @doc "The LiveKit room of a conversation's call."
  def room(conversation_id), do: "dm:" <> conversation_id

  @doc "The conversation of a call's LiveKit room, or nil for any other room."
  def conversation_of_room("dm:" <> conversation_id), do: conversation_id
  def conversation_of_room(_), do: nil

  def start_link(_opts), do: GenServer.start_link(__MODULE__, :ok, name: __MODULE__)

  @doc """
  `user` calls the other person of the direct conversation. `{:ok, view}` (and `user` may join the
  room now), or `{:error, reason}`: `:not_found`, `:not_direct` (a group), `:not_friends`.
  Calling while the other is calling us answers their call; calling into a call already going on
  joins it.
  """
  def start(conversation_id, %User{} = user, video?) do
    with {:ok, other_id} <- other_person(conversation_id, user) do
      # Who is who in the room (LiveKit's identities): see `identity/1`.
      identities = %{
        identity(user) => user.id,
        identity(Dissonance.Repo.get!(User, other_id)) => other_id
      }

      case GenServer.call(
             __MODULE__,
             {:start, conversation_id, user, other_id, video? == true, identities}
           ) do
        # A new call: the other's phone rings too (from here, not from the call's process).
        {:ok, view, :rings} ->
          Dissonance.Push.notify_call(other_id, conversation_id, user.display_name, view.video)
          {:ok, view}

        reply ->
          reply
      end
    end
  end

  @doc "`user` answers the call ringing for them. `{:ok, view}` or `{:error, :no_call}`."
  def accept(conversation_id, %User{id: user_id}),
    do: GenServer.call(__MODULE__, {:accept, conversation_id, user_id})

  @doc "`user` says no to the call ringing for them. `:ok` or `{:error, :no_call}`."
  def decline(conversation_id, %User{id: user_id}),
    do: GenServer.call(__MODULE__, {:decline, conversation_id, user_id})

  @doc """
  `user` left the call (or gave up calling). Always `:ok`: leaving a call that is already over
  is nothing.
  """
  def leave(conversation_id, %User{id: user_id}),
    do: GenServer.call(__MODULE__, {:leave, conversation_id, user_id})

  @doc """
  `user` may (re)join the room of the conversation's call: it is going on (or they are the one
  calling). For reconnecting after a reload or a dropped network. `{:ok, view}` or `{:error, :no_call}`.
  """
  def rejoin(conversation_id, %User{id: user_id}),
    do: GenServer.call(__MODULE__, {:rejoin, conversation_id, user_id})

  @doc """
  Who `user` is in a call's room: their account id, or, for someone of another instance (a
  card), their id at home, which their own app compares with its own.
  """
  def identity(%User{home_domain: domain, home_user_id: id}) when is_binary(domain), do: id
  def identity(%User{id: id}), do: id

  @doc "The conversation's call as `view/1`, or nil."
  def current(conversation_id), do: GenServer.call(__MODULE__, {:current, conversation_id})

  @doc "The calls `user` is part of right now (ringing or going on), as `view/1`."
  def list_for(%User{id: user_id}), do: GenServer.call(__MODULE__, {:list, user_id})

  @doc "LiveKit says `identity` left the room of a call (webhook)."
  def participant_left(room, identity) do
    case conversation_of_room(room) do
      nil -> :ok
      conversation_id -> GenServer.cast(__MODULE__, {:gone, conversation_id, identity})
    end
  end

  @doc "LiveKit says `identity` joined the room of a call (webhook)."
  def participant_joined(room, identity) do
    case conversation_of_room(room) do
      nil -> :ok
      conversation_id -> GenServer.cast(__MODULE__, {:joined, conversation_id, identity})
    end
  end

  @doc false
  # Tests: forget every call (the process outlives each test).
  def reset, do: GenServer.call(__MODULE__, :reset)

  @doc "What the apps get about a call."
  def view(call) do
    %{
      conversationId: call.conversation_id,
      state: Atom.to_string(call.state),
      callerId: call.caller_id,
      callerName: call.caller_name,
      callerAvatar: call.caller_avatar,
      calleeId: call.callee_id,
      video: call.video,
      startedAt: call.started_at,
      answeredAt: call.answered_at,
      # Who is in the room (the apps say when they join and leave; LiveKit confirms).
      participants: call.in_room |> MapSet.to_list() |> Enum.sort(),
      # When the call is over: "missed", "declined", "ended".
      reason: call[:reason]
    }
  end

  # ---------------------------------------------------------------------------

  defp other_person(conversation_id, %User{id: user_id}) do
    cond do
      DirectMessaging.kind(conversation_id) == nil ->
        {:error, :not_found}

      not DirectMessaging.member?(conversation_id, user_id) ->
        {:error, :not_found}

      DirectMessaging.kind(conversation_id) != "direct" ->
        {:error, :not_direct}

      not DirectMessaging.can_send?(conversation_id, user_id) ->
        {:error, :not_friends}

      true ->
        {:ok, conversation_id |> DirectMessaging.list_member_ids() |> Enum.find(&(&1 != user_id))}
    end
  end

  defp ring_ms, do: Application.get_env(:dissonance, :dm_call_ring_ms, 30_000)
  # How often the calls going on are checked against LiveKit (an app gone without a word).
  defp check_ms, do: Application.get_env(:dissonance, :dm_call_check_ms, 20_000)
  # How long a call may sit with nobody in the room before it ends.
  defp empty_ms, do: Application.get_env(:dissonance, :dm_call_empty_ms, 45_000)

  @impl true
  def init(:ok) do
    schedule_check()
    {:ok, %{}}
  end

  @impl true
  def handle_call({:start, id, caller, other_id, video, identities}, _from, calls) do
    case calls[id] do
      # They were calling us: this is the answer.
      %{state: :ringing, caller_id: ^other_id} = call ->
        call = answer(call, caller.id)
        {:reply, {:ok, view(call)}, Map.put(calls, id, call)}

      # Already going on (or we are calling already): join it.
      %{} = call ->
        call = %{call | in_room: MapSet.put(call.in_room, caller.id)}
        publish(call)
        {:reply, {:ok, view(call)}, Map.put(calls, id, call)}

      nil ->
        call = %{
          conversation_id: id,
          state: :ringing,
          caller_id: caller.id,
          caller_name: caller.display_name,
          caller_avatar: caller.avatar_url,
          callee_id: other_id,
          video: video,
          started_at: DateTime.utc_now(),
          answered_at: nil,
          in_room: MapSet.new([caller.id]),
          identities: identities,
          empty_since: nil,
          timer: Process.send_after(self(), {:ring_timeout, id}, ring_ms())
        }

        publish(call)
        {:reply, {:ok, view(call), :rings}, Map.put(calls, id, call)}
    end
  end

  def handle_call({:accept, id, user_id}, _from, calls) do
    case calls[id] do
      %{state: :ringing, callee_id: ^user_id} = call ->
        call = answer(call, user_id)
        {:reply, {:ok, view(call)}, Map.put(calls, id, call)}

      # Answered on another of their apps a moment ago: this one joins too.
      %{state: :active} = call when user_id in [call.caller_id, call.callee_id] ->
        call = %{call | in_room: MapSet.put(call.in_room, user_id)}
        publish(call)
        {:reply, {:ok, view(call)}, Map.put(calls, id, call)}

      _ ->
        {:reply, {:error, :no_call}, calls}
    end
  end

  def handle_call({:decline, id, user_id}, _from, calls) do
    case calls[id] do
      %{state: :ringing, callee_id: ^user_id} = call ->
        {:reply, :ok, finish(calls, call, :declined)}

      _ ->
        {:reply, {:error, :no_call}, calls}
    end
  end

  def handle_call({:leave, id, user_id}, _from, calls),
    do: {:reply, :ok, left(calls, id, user_id)}

  def handle_call({:rejoin, id, user_id}, _from, calls) do
    case calls[id] do
      %{state: :active} = call when user_id in [call.caller_id, call.callee_id] ->
        call = %{call | in_room: MapSet.put(call.in_room, user_id), empty_since: nil}
        publish(call)
        {:reply, {:ok, view(call)}, Map.put(calls, id, call)}

      %{state: :ringing, caller_id: ^user_id} = call ->
        {:reply, {:ok, view(call)}, calls}

      _ ->
        {:reply, {:error, :no_call}, calls}
    end
  end

  def handle_call({:current, id}, _from, calls),
    do: {:reply, calls[id] && view(calls[id]), calls}

  def handle_call({:list, user_id}, _from, calls) do
    mine =
      calls
      |> Map.values()
      |> Enum.filter(&(user_id in [&1.caller_id, &1.callee_id]))
      |> Enum.map(&view/1)

    {:reply, mine, calls}
  end

  def handle_call(:reset, _from, calls) do
    Enum.each(calls, fn {_, call} -> cancel_timer(call) end)
    {:reply, :ok, %{}}
  end

  @impl true
  # LiveKit names people by their identity in the room: back to their account here.
  def handle_cast({:gone, id, identity}, calls),
    do: {:noreply, left(calls, id, account(calls[id], identity))}

  def handle_cast({:joined, id, identity}, calls) do
    user_id = account(calls[id], identity)

    case calls[id] do
      %{} = call when user_id in [call.caller_id, call.callee_id] ->
        if MapSet.member?(call.in_room, user_id) do
          {:noreply, calls}
        else
          call = %{call | in_room: MapSet.put(call.in_room, user_id), empty_since: nil}
          publish(call)
          {:noreply, Map.put(calls, id, call)}
        end

      _ ->
        {:noreply, calls}
    end
  end

  @impl true
  def handle_info({:ring_timeout, id}, calls) do
    case calls[id] do
      %{state: :ringing} = call -> {:noreply, finish(calls, call, :missed)}
      _ -> {:noreply, calls}
    end
  end

  # The calls going on, against who LiveKit says is in their room: an app that closed or lost
  # the network never says it left.
  def handle_info(:check, calls) do
    schedule_check()
    now = System.monotonic_time(:millisecond)

    calls =
      Enum.reduce(calls, calls, fn
        {id, %{state: :active} = call}, acc ->
          case Dissonance.LiveKit.list_participants(room(id)) do
            {:ok, []} ->
              cond do
                is_nil(call.empty_since) -> Map.put(acc, id, %{call | empty_since: now})
                now - call.empty_since >= empty_ms() -> finish(acc, call, :ended)
                true -> acc
              end

            {:ok, _} ->
              Map.put(acc, id, %{call | empty_since: nil})

            # LiveKit could not be asked: that is not "nobody is there".
            {:error, _} ->
              acc
          end

        _, acc ->
          acc
      end)

    {:noreply, calls}
  end

  def handle_info(_msg, calls), do: {:noreply, calls}

  defp account(%{identities: identities}, identity), do: Map.get(identities, identity, identity)
  defp account(_call, identity), do: identity

  defp schedule_check do
    case check_ms() do
      ms when is_integer(ms) and ms > 0 -> Process.send_after(self(), :check, ms)
      _ -> :ok
    end
  end

  defp left(calls, id, user_id) do
    case calls[id] do
      # The caller gave up before an answer.
      %{state: :ringing, caller_id: ^user_id} = call ->
        finish(calls, call, :missed)

      # Only someone in the call leaves it: anyone else changes nothing (before, a stranger
      # with the conversation id could end a call while both had dropped for a moment).
      %{state: :active} = call when user_id in [call.caller_id, call.callee_id] ->
        call = %{call | in_room: MapSet.delete(call.in_room, user_id)}

        if MapSet.size(call.in_room) == 0 do
          finish(calls, call, :ended)
        else
          publish(call)
          Map.put(calls, id, call)
        end

      _ ->
        calls
    end
  end

  defp answer(call, user_id) do
    cancel_timer(call)

    call = %{
      call
      | state: :active,
        answered_at: DateTime.utc_now(),
        timer: nil,
        in_room: MapSet.put(call.in_room, user_id)
    }

    publish(call)
    call
  end

  # The call is over: everyone's apps hear it, and the conversation gets its line.
  defp finish(calls, call, reason) do
    cancel_timer(call)
    call = call |> Map.put(:state, :ended) |> Map.put(:reason, Atom.to_string(reason))
    line = write_line(call, reason)
    publish(call, line)
    Map.delete(calls, call.conversation_id)
  end

  defp write_line(call, reason) do
    meta =
      case reason do
        :ended ->
          seconds = DateTime.diff(DateTime.utc_now(), call.answered_at || call.started_at)
          %{"video" => call.video, "missed" => false, "seconds" => max(seconds, 0)}

        _ ->
          %{
            "video" => call.video,
            "missed" => true,
            "declined" => reason == :declined,
            "seconds" => 0
          }
      end

    case DirectMessaging.call_line(call.conversation_id, call.caller_id, meta) do
      {:ok, line} ->
        DissonanceWeb.DmEvents.call_line(call.conversation_id, line)
        line

      _ ->
        nil
    end
  rescue
    e ->
      Logger.warning("[DmCalls] the call's line was not written: #{Exception.message(e)}")
      nil
  end

  # `line`: the call's line, when it is over.
  defp publish(call, line \\ nil) do
    payload = view(call)

    for id <- [call.caller_id, call.callee_id] do
      DissonanceWeb.Endpoint.broadcast("user:#{id}", "dm_call", payload)
    end

    # Someone of another instance in it: their instance hears it too.
    Dissonance.Federation.DirectCalls.relay(payload, line)
    :ok
  end

  defp cancel_timer(%{timer: ref}) when is_reference(ref), do: Process.cancel_timer(ref)
  defp cancel_timer(_), do: :ok
end
