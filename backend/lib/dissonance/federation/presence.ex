defmodule Dissonance.Federation.Presence do
  @moduledoc """
  Status between friends on different instances (docs/federation.md section 10).

  **Out.** A person's status (online, away, do not disturb; offline otherwise, invisible
  included) goes only to the instances where they have friends, and only while they show it
  there (`users.federated_presence`). With it goes the game they play, by name, when they
  show their game activity (the presence meta has a game only then). Never queued: a change
  goes within a couple of seconds (`presence_diff` on `presence:global`, gathered for two
  seconds), and every minute each of those instances gets the whole list, which makes up for
  anything lost (`POST /api/federation/v1/presence {people, full}`).

  **In.** What another instance says about its people is shown here as one more connection
  of their card in `presence:global`, tracked by this process and marked `remote`, so the
  apps and every rule about who sees whom (`Dissonance.PresenceVisibility`) work as for
  anyone. Only for cards that are friends of someone here; never a new card. A full list
  drops whoever it no longer has, and an instance not heard from for three minutes takes its
  people offline.
  """

  use GenServer
  import Ecto.Query
  require Logger

  alias Dissonance.{PresenceStatus, Repo}
  alias Dissonance.Accounts.User
  alias Dissonance.Federation
  alias Dissonance.Federation.{Client, Peers}
  alias Dissonance.Friendships.Friendship
  alias DissonanceWeb.Presence

  @topic "presence:global"
  @shown ~w(online away dnd)

  def start_link(_opts), do: GenServer.start_link(__MODULE__, nil, name: __MODULE__)

  @doc "Someone of this instance changed what others may see of them (a setting): tell now."
  def changed(user_id), do: GenServer.cast(__MODULE__, {:dirty, [to_string(user_id)]})

  @doc false
  # POST /api/federation/v1/presence: `domain` says how its people are.
  def receive_status(domain, %{"people" => people} = body) when is_list(people),
    do: GenServer.call(__MODULE__, {:heard, domain, people, body["full"] == true})

  def receive_status(_domain, _body), do: {:error, :invalid}

  @doc false
  # Tests and the timer: every instance with friends gets the whole list now.
  def send_full, do: GenServer.call(__MODULE__, :full)

  @doc false
  # Tests: what was heard from instances quiet for longer than `ms` is forgotten now.
  def forget_quiet(ms), do: GenServer.call(__MODULE__, {:forget_quiet, ms})

  @doc false
  # Tests: forget everyone tracked (the process outlives each test).
  def reset, do: GenServer.call(__MODULE__, :reset)

  defp full_ms, do: Application.get_env(:dissonance, :federation_presence_full_ms, 60_000)
  defp flush_ms, do: Application.get_env(:dissonance, :federation_presence_flush_ms, 2_000)
  defp quiet_ms, do: 180_000

  # ---------------------------------------------------------------------------

  @impl true
  def init(nil) do
    Phoenix.PubSub.subscribe(Dissonance.PubSub, @topic)
    Process.send_after(self(), :tick, full_ms())
    # dirty: this instance's people whose status changed; tracked: card id => {domain, meta};
    # heard: domain => when it last said anything.
    {:ok, %{dirty: MapSet.new(), flush: nil, tracked: %{}, heard: %{}}}
  end

  @impl true
  def handle_info(%Phoenix.Socket.Broadcast{event: "presence_diff", payload: diff}, state) do
    keys = Map.keys(diff[:joins] || %{}) ++ Map.keys(diff[:leaves] || %{})
    {:noreply, dirty(state, keys)}
  end

  def handle_info(:flush, state) do
    if Federation.enabled?(), do: send_changes(MapSet.to_list(state.dirty))
    {:noreply, %{state | dirty: MapSet.new(), flush: nil}}
  end

  def handle_info(:tick, state) do
    Process.send_after(self(), :tick, full_ms())
    if Federation.enabled?(), do: send_lists()
    {:noreply, forget(state, quiet_ms())}
  end

  def handle_info(_msg, state), do: {:noreply, state}

  @impl true
  def handle_cast({:dirty, keys}, state), do: {:noreply, dirty(state, keys)}

  @impl true
  def handle_call({:heard, domain, people, full?}, _from, state) do
    if Federation.enabled?() and Peers.allowed?(domain),
      do: {:reply, :ok, heard(state, domain, people, full?)},
      else: {:reply, {:error, :not_allowed}, state}
  end

  def handle_call(:full, _from, state) do
    send_lists()
    {:reply, :ok, state}
  end

  def handle_call({:forget_quiet, ms}, _from, state), do: {:reply, :ok, forget(state, ms)}

  def handle_call(:reset, _from, state) do
    for {card_id, _} <- state.tracked, do: Presence.untrack(self(), @topic, card_id)
    {:reply, :ok, %{state | tracked: %{}, heard: %{}, dirty: MapSet.new()}}
  end

  defp dirty(state, []), do: state

  defp dirty(state, keys) do
    state = %{state | dirty: MapSet.union(state.dirty, MapSet.new(keys))}

    if state.flush,
      do: state,
      else: %{state | flush: Process.send_after(self(), :flush, flush_ms())}
  end

  # ---------------------------------------------------------------------------
  # Out
  # ---------------------------------------------------------------------------

  # The whole list, to every instance where someone here has friends.
  defp send_lists do
    audiences(nil)
    |> Enum.each(fn {domain, people} ->
      shown = people |> Enum.map(&entry/1) |> Enum.reject(&(&1["status"] == "offline"))
      tell(domain, %{"people" => shown, "full" => true})
    end)
  end

  # What changed for `keys` (ids), to the instances where they have friends.
  defp send_changes([]), do: :ok

  defp send_changes(keys) do
    ids = Enum.filter(keys, &match?({:ok, _}, Ecto.UUID.cast(&1)))

    audiences(ids)
    |> Enum.each(fn {domain, people} ->
      tell(domain, %{"people" => Enum.map(people, &entry/1), "full" => false})
    end)
  end

  # %{domain => [user]}: this instance's people (all, or of `ids`) with friends on `domain`.
  defp audiences(ids) do
    query =
      from f in Friendship,
        join: a in User,
        on: a.id == f.requester_id,
        join: b in User,
        on: b.id == f.addressee_id,
        where:
          f.status == "accepted" and
            ((is_nil(a.home_domain) and not is_nil(b.home_domain)) or
               (is_nil(b.home_domain) and not is_nil(a.home_domain))),
        select: {a, b}

    query =
      if ids,
        do: where(query, [f], f.requester_id in ^ids or f.addressee_id in ^ids),
        else: query

    query
    |> Repo.all()
    |> Enum.map(fn {a, b} ->
      if is_nil(a.home_domain), do: {b.home_domain, a}, else: {a.home_domain, b}
    end)
    |> Enum.filter(fn {_domain, local} -> is_nil(ids) or local.id in ids end)
    |> Enum.group_by(&elem(&1, 0), &elem(&1, 1))
    |> Map.new(fn {domain, people} -> {domain, Enum.uniq_by(people, & &1.id)} end)
  end

  # How `user` shows to friends elsewhere: offline when they turned it off.
  defp entry(%User{federated_presence: false} = user),
    do: %{"id" => user.id, "status" => "offline"}

  defp entry(%User{} = user) do
    status = PresenceStatus.shared(user.id)

    if status in @shown,
      do: %{"id" => user.id, "status" => status, "game" => game_of(user.id)},
      else: %{"id" => user.id, "status" => "offline"}
  end

  # The game a connection of theirs shows (only there when they show their game activity).
  defp game_of(user_id) do
    case Presence.get_by_key(@topic, to_string(user_id)) do
      %{metas: metas} ->
        Enum.find_value(metas, fn
          %{game: %{game: name} = game} when is_binary(name) ->
            %{"name" => name, "since" => game[:since]}

          _ ->
            nil
        end)

      _ ->
        nil
    end
  end

  # Once, off this process: a lost one is made up for by the next whole list.
  defp tell(domain, body) do
    if Peers.allowed?(domain) do
      send_it = fn -> Client.request(domain, "POST", "/api/federation/v1/presence", body) end

      if Application.get_env(:dissonance, :federation_presence_async, true),
        do: Task.Supervisor.start_child(Dissonance.TaskSupervisor, send_it),
        else: send_it.()
    end

    :ok
  end

  # ---------------------------------------------------------------------------
  # In
  # ---------------------------------------------------------------------------

  defp heard(state, domain, people, full?) do
    said =
      for %{"id" => id, "status" => status} = person <- people,
          is_binary(id) and is_binary(status),
          into: %{},
          do: {id, person}

    cards = friends_here(domain, Map.keys(said))

    state =
      Enum.reduce(cards, state, fn card, state ->
        person = said[card.home_user_id]

        if person["status"] in @shown,
          do: show(state, domain, card, person),
          else: hide(state, card.id)
      end)

    # A whole list: whoever of that instance it no longer has is offline.
    state =
      if full? do
        listed = MapSet.new(cards, & &1.id)

        state.tracked
        |> Enum.filter(fn {id, {d, _}} -> d == domain and not MapSet.member?(listed, id) end)
        |> Enum.reduce(state, fn {id, _}, state -> hide(state, id) end)
      else
        state
      end

    %{state | heard: Map.put(state.heard, domain, System.monotonic_time(:millisecond))}
  end

  # The cards of `domain` among `ids` (ids at their home) that are friends of someone here.
  defp friends_here(_domain, []), do: []

  defp friends_here(domain, ids) do
    cards = Repo.all(from u in User, where: u.home_domain == ^domain and u.home_user_id in ^ids)
    card_ids = Enum.map(cards, & &1.id)

    befriended =
      Repo.all(
        from f in Friendship,
          join: a in User,
          on: a.id == f.requester_id,
          join: b in User,
          on: b.id == f.addressee_id,
          where:
            f.status == "accepted" and
              ((f.requester_id in ^card_ids and is_nil(b.home_domain)) or
                 (f.addressee_id in ^card_ids and is_nil(a.home_domain))),
          select: [f.requester_id, f.addressee_id]
      )
      |> List.flatten()
      |> MapSet.new()

    Enum.filter(cards, &MapSet.member?(befriended, &1.id))
  end

  defp show(state, domain, %User{} = card, person) do
    game =
      case person["game"] do
        %{"name" => name} = g when is_binary(name) and byte_size(name) <= 200 ->
          %{game: name, since: if(is_integer(g["since"]), do: g["since"]), remote: true}

        _ ->
          nil
      end

    meta = %{
      user_id: card.id,
      conn_id: "remote:" <> domain,
      display_name: card.display_name,
      avatar_url: card.avatar_url,
      mobile: false,
      online_at: System.system_time(:second),
      status: person["status"],
      idle: false,
      # Said by their home: not a connection here (`DissonanceWeb.PresenceChannel`).
      remote: true,
      game: game,
      voice_channel_id: nil,
      voice_muted: false,
      voice_deafened: false,
      voice_sharing: false,
      voice_video: false,
      voice_server_muted: false,
      voice_joined_at: nil
    }

    case state.tracked[card.id] do
      nil ->
        Presence.track(self(), @topic, card.id, meta)
        put_in(state.tracked[card.id], {domain, meta})

      # The same as shown: no diff for everyone watching.
      {_, %{status: status, game: ^game}} when status == meta.status ->
        state

      {_, old} ->
        meta = %{meta | online_at: old.online_at}
        Presence.update(self(), @topic, card.id, meta)
        put_in(state.tracked[card.id], {domain, meta})
    end
  end

  defp hide(state, card_id) do
    if Map.has_key?(state.tracked, card_id) do
      Presence.untrack(self(), @topic, card_id)
      %{state | tracked: Map.delete(state.tracked, card_id)}
    else
      state
    end
  end

  # Instances quiet for longer than `ms`: their people are offline here.
  defp forget(state, ms) do
    now = System.monotonic_time(:millisecond)
    quiet = for {domain, at} <- state.heard, now - at >= ms, do: domain

    state =
      state.tracked
      |> Enum.filter(fn {_, {domain, _}} -> domain in quiet end)
      |> Enum.reduce(state, fn {id, _}, state -> hide(state, id) end)

    %{state | heard: Map.drop(state.heard, quiet)}
  end
end
