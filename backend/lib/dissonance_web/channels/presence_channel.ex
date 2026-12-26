defmodule DissonanceWeb.PresenceChannel do
  @moduledoc """
  Phoenix Channel for tracking real-time global presence (`presence:global`).

  One connection = one tracked meta. The meta is built from what this connection knows
  (`socket.assigns`: status, phone flag, the call it is in) and every change goes through
  `upsert/2`, which updates the meta when this connection is already tracked and tracks it
  otherwise. Tracking never depends on a lookup by user id, because with several connections
  of the same user (tabs, phone + computer) that lookup says "tracked" for a connection that
  is not.

  ## Status

  Three separate things (rules in `Dissonance.PresenceStatus`):

    * the **preference** the user chose by hand: stored in the database, read from it on
      every join (never taken from the client), changed only by `update_status`;
    * the **idle flag** of each connection: sent by the client's activity detector with
      `set_idle` (or in the join), kept only in the meta and never stored;
    * the **connection**: tracked in `Presence`, gone when the socket closes.

  The `status` in the meta is the *effective* status, computed here: the preference, except
  that `online` becomes `away` while every connection of the user is idle. Connections of
  the same user keep each other in step through `PresenceStatus` PubSub messages.

  ## Who sees whom

  Everyone tracks into the same topic, but each connection only passes on the users it
  may see (`Dissonance.PresenceVisibility`: themselves, friends, people who share a
  server). `presence_state` and every `presence_diff` are filtered here. When that set
  changes, the connection sends the difference as a `presence_diff` of its own.

  ## What the client may claim

  The room in `update_voice_channel` (and in the join) must be a voice channel the user
  may connect to, and "server muted" comes from the database. `update_profile` republishes
  the name and avatar stored in the database, never the ones in the message.
  """

  use Phoenix.Channel
  alias Dissonance.Accounts
  alias Dissonance.GameArt
  alias Dissonance.PresenceStatus
  alias Dissonance.PresenceVisibility
  alias Dissonance.Profiles
  alias Dissonance.Voice
  alias DissonanceWeb.Presence

  intercept ["presence_diff"]

  @topic "presence:global"

  @no_voice %{
    channel_id: nil,
    muted: false,
    deafened: false,
    sharing: false,
    video: false,
    server_muted: false,
    joined_at: nil,
    server_id: nil
  }

  # The oldest "entered the room at" a client may report (`joined_at/3`).
  @max_room_age 7 * 24 * 60 * 60

  @impl true
  def join("presence:global", payload, socket) do
    case socket.assigns[:current_user] do
      nil ->
        {:error, %{reason: "unauthenticated"}}

      user ->
        # Subscribe before reading the preference, so a change made in between is not lost.
        PresenceStatus.subscribe(user.id)
        PresenceVisibility.subscribe(user.id)
        send(self(), :after_join)
        payload = if is_map(payload), do: payload, else: %{}
        preference = fresh_preference(user)
        idle = Map.get(payload, "idle") == true

        socket =
          socket
          # Phones say so when they connect; the other users see a phone icon on the avatar.
          |> assign(:mobile, Map.get(payload, "mobile") == true)
          |> assign(:conn_id, Ecto.UUID.generate())
          |> assign(:preference, preference)
          |> assign(:idle, idle)
          # A reconnecting client says in the join itself which call it is in, so the room is
          # published together with the connection and never shows them "out of the room" in
          # between (and does not depend on a second message that could be lost).
          |> assign(:voice, parse_voice(Map.get(payload, "voice"), nil, user))
          |> assign(:visible, PresenceVisibility.visible_ids(user.id))

        socket = assign(socket, :status, effective(socket, nil))

        # The reply carries the stored preference: a client that just (re)connected learns
        # what it chose before, whatever it remembered.
        {:ok, %{status: preference}, socket}
    end
  end

  @impl true
  def handle_info(:after_join, socket) do
    if visible?(socket), do: upsert(socket, & &1)

    push(socket, "presence_state", only_visible(Presence.list(socket), socket))
    # The other connections of this user may now be "not all idle" (this one is new).
    notify_peers(socket, nil)
    {:noreply, socket}
  end

  # A connection of the same user changed (idle flag, joined, left): recompute from the
  # connections that are there now. `exclude` is a connection that is closing.
  def handle_info({:recompute_status, exclude}, socket) do
    {:noreply, refresh(socket, exclude)}
  end

  # The stored preference changed (this or another connection, or the HTTP API). Always
  # re-read from the database: the message carries no value, so a late one cannot restore
  # an old status.
  def handle_info({:status_preference_changed, _user_id}, socket) do
    preference = fresh_preference(socket.assigns.current_user)

    if preference == socket.assigns.preference do
      {:noreply, socket}
    else
      socket = socket |> assign(:preference, preference) |> refresh(nil)
      push(socket, "status_preference", %{status: preference})
      {:noreply, socket}
    end
  end

  # A friendship or a shared server came or went: send the users that appeared (joins)
  # and the ones that are no longer visible (leaves), as one diff.
  def handle_info(:presence_visibility_changed, socket) do
    old = socket.assigns.visible
    new = PresenceVisibility.visible_ids(socket.assigns.current_user.id)

    if new != old do
      online = Presence.list(socket)
      joins = Map.take(online, MapSet.to_list(MapSet.difference(new, old)))
      leaves = Map.take(online, MapSet.to_list(MapSet.difference(old, new)))

      if joins != %{} or leaves != %{} do
        push(socket, "presence_diff", %{joins: joins, leaves: leaves})
      end
    end

    {:noreply, assign(socket, :visible, new)}
  end

  # Every diff of the shared topic, cut down to the users this connection may see.
  @impl true
  def handle_out("presence_diff", %{joins: joins, leaves: leaves}, socket) do
    joins = only_visible(joins, socket)
    leaves = only_visible(leaves, socket)

    if joins != %{} or leaves != %{} do
      push(socket, "presence_diff", %{joins: joins, leaves: leaves})
    end

    {:noreply, socket}
  end

  @impl true
  def handle_in("update_status", %{"status" => status}, socket) do
    # The only way a manual choice is saved. Idle/active never goes through here.
    case Accounts.set_status_preference(socket.assigns.current_user.id, status) do
      {:ok, user} ->
        socket =
          socket
          |> assign(:preference, PresenceStatus.preference(user))
          |> refresh(nil)

        {:reply, :ok, socket}

      {:error, _reason} ->
        {:reply, {:error, %{reason: "invalid_status"}}, socket}
    end
  end

  # The client's activity detector: this connection's user stopped (or started again) using
  # the computer. Only the idle flag of this connection changes; the preference is untouched.
  @impl true
  def handle_in("set_idle", %{"idle" => idle}, socket) when is_boolean(idle) do
    if idle == socket.assigns.idle do
      {:reply, :ok, socket}
    else
      socket = socket |> assign(:idle, idle) |> refresh(nil)
      notify_peers(socket, nil)
      {:reply, :ok, socket}
    end
  end

  # The phone app tells whether it is in the foreground. In the background its socket
  # may stay open for a while, but the user must still get a push notification.
  @impl true
  def handle_in("set_active", %{"active" => active}, socket) when is_boolean(active) do
    update_if_tracked(socket, fn meta -> Map.put(meta, :active, active) end)
    {:reply, :ok, socket}
  end

  # The desktop app says which game is running and, for World of Warcraft, the character
  # (name, race, class, level, map). Everyone sees it in the voice list, so it is only
  # published while the user keeps "game activity" on (checked against the database, not the
  # copy loaded when the socket connected). A nil or invalid game clears it. `since` is when
  # this game started showing, kept while the same game keeps being reported (play time).
  @impl true
  def handle_in("update_game", payload, socket) do
    user = socket.assigns.current_user
    payload = if is_map(payload), do: payload, else: %{}

    game =
      user.id
      |> Accounts.get_user()
      |> Profiles.presence_character(Map.get(payload, "game"), Map.get(payload, "character"))
      # Its pictures: the Steam cover and the icon the app sent (see GameArt).
      |> GameArt.decorate(user.id, payload)

    now = System.system_time(:second)

    update_if_tracked(socket, fn meta ->
      Map.put(meta, :game, with_since(game, meta[:game], now))
    end)

    {:reply, :ok, socket}
  end

  # Who is in a call is the room's list for everyone outside it, so this is the one message
  # that must never be lost or ignored: it tracks the connection if it is not tracked yet
  # (e.g. an invisible user who joins a call is listed in the room anyway).
  @impl true
  def handle_in("update_voice_channel", payload, socket) do
    voice = parse_voice(payload, socket.assigns.voice, socket.assigns.current_user)
    socket = assign(socket, :voice, voice)

    if visible?(socket) do
      upsert(socket, &put_voice(&1, voice))
    else
      # Left the call while invisible: back to not being announced.
      Presence.untrack(socket, socket.assigns.current_user.id)
    end

    # A room they can't join is published as "not in a call".
    if requested_room(payload) && is_nil(voice.channel_id) do
      {:reply, {:error, %{reason: "invalid_voice_channel"}}, socket}
    else
      {:reply, :ok, socket}
    end
  end

  @impl true
  # The client says its profile changed (it saved it over the API). What gets published is
  # what is stored, so nobody can show up under someone else's name or picture.
  def handle_in("update_profile", _payload, socket) do
    user = Accounts.get_user(socket.assigns.current_user.id) || socket.assigns.current_user
    socket = assign(socket, :current_user, user)

    if visible?(socket) do
      upsert(socket, fn meta ->
        meta
        |> Map.put(:display_name, user.display_name)
        |> Map.put(:avatar_url, user.avatar_url)
      end)
    end

    {:reply, :ok, socket}
  end

  # When this connection closes, the user's other connections may all be idle now.
  @impl true
  def terminate(_reason, %{assigns: %{conn_id: conn_id, current_user: %{id: user_id}}}) do
    PresenceStatus.broadcast_peers(user_id, self(), {:recompute_status, conn_id})
    :ok
  end

  def terminate(_reason, _socket), do: :ok

  # ---------------------------------------------------------------------------
  # Tracking
  # ---------------------------------------------------------------------------

  # Applies `fun` to this connection's meta, tracking the connection first when it is not
  # tracked yet. `Presence.update/3` answers `{:error, :nopresence}` for an untracked
  # connection, even when another connection of the same user is tracked.
  defp upsert(socket, fun) do
    user = socket.assigns.current_user

    case Presence.update(socket, user.id, fun) do
      {:ok, _ref} -> :ok
      {:error, :nopresence} -> Presence.track(socket, user.id, fun.(base_meta(socket)))
    end
  end

  # Only changes a connection that is tracked; never makes an unannounced one appear.
  defp update_if_tracked(socket, fun) do
    Presence.update(socket, socket.assigns.current_user.id, fun)
  end

  defp base_meta(socket) do
    user = socket.assigns.current_user

    %{
      user_id: user.id,
      conn_id: socket.assigns.conn_id,
      display_name: user.display_name,
      avatar_url: user.avatar_url,
      mobile: socket.assigns[:mobile] == true,
      online_at: System.system_time(:second)
    }
    |> put_state(socket)
    |> put_voice(socket.assigns.voice)
  end

  # What this connection shows: the effective status and its own idle flag.
  defp put_state(meta, socket) do
    meta
    |> Map.put(:status, socket.assigns.status)
    |> Map.put(:idle, socket.assigns.idle)
  end

  # ---------------------------------------------------------------------------
  # Status
  # ---------------------------------------------------------------------------

  # The stored preference, read now. `user` (loaded when the socket opened) may be old.
  defp fresh_preference(user) do
    PresenceStatus.preference(Accounts.get_user(user.id) || user)
  end

  # The idle flags of this user's other connections, from the shared presence. `exclude` is a
  # connection that is closing and must not count.
  defp other_idle_flags(socket, exclude) do
    me = socket.assigns.conn_id

    case Presence.get_by_key(@topic, socket.assigns.current_user.id) do
      %{metas: metas} ->
        metas
        # A guest's status at their home (Dissonance.Federation.Presence) is no connection here.
        |> Enum.reject(&(&1[:conn_id] in [me, exclude] or &1[:remote] == true))
        |> Enum.map(&(&1[:idle] == true))

      _ ->
        []
    end
  end

  defp effective(socket, exclude) do
    PresenceStatus.effective(
      socket.assigns.preference,
      [socket.assigns.idle | other_idle_flags(socket, exclude)]
    )
  end

  # Recomputes the effective status and publishes it, but only when this connection's meta
  # is not already saying it (no diff for observers when nothing changed).
  defp refresh(socket, exclude) do
    socket = assign(socket, :status, effective(socket, exclude))

    cond do
      not visible?(socket) -> Presence.untrack(socket, socket.assigns.current_user.id)
      published?(socket) -> :ok
      true -> upsert(socket, &put_state(&1, socket))
    end

    socket
  end

  defp published?(socket) do
    case Presence.get_by_key(@topic, socket.assigns.current_user.id) do
      %{metas: metas} ->
        Enum.any?(metas, fn m ->
          m[:conn_id] == socket.assigns.conn_id and m[:status] == socket.assigns.status and
            m[:idle] == socket.assigns.idle
        end)

      _ ->
        false
    end
  end

  defp notify_peers(socket, exclude) do
    PresenceStatus.broadcast_peers(
      socket.assigns.current_user.id,
      self(),
      {:recompute_status, exclude}
    )
  end

  defp put_voice(meta, voice) do
    meta
    |> Map.put(:voice_channel_id, voice.channel_id)
    |> Map.put(:voice_muted, voice.muted)
    |> Map.put(:voice_deafened, voice.deafened)
    |> Map.put(:voice_sharing, voice.sharing)
    |> Map.put(:voice_video, voice.video)
    |> Map.put(:voice_server_muted, voice.server_muted)
    |> Map.put(:voice_joined_at, voice.joined_at)
  end

  # Invisible users are not announced, unless they are in a call: the room lists everyone
  # who is in it.
  defp visible?(socket) do
    socket.assigns.status not in ["invisible", "offline"] or not is_nil(socket.assigns.voice.channel_id)
  end

  # The call state sent by the client, validated. `previous` is the call state this connection
  # had, to keep "since when" across mute/deafen/share updates in the same room.
  defp parse_voice(payload, previous, user) do
    payload = if is_map(payload), do: payload, else: %{}

    case room(requested_room(payload), previous, user) do
      nil ->
        @no_voice

      {channel_id, server_id} ->
        %{
          channel_id: channel_id,
          muted: Map.get(payload, "is_muted", false) == true,
          deafened: Map.get(payload, "is_deafened", false) == true,
          # Only meaningful while the user is actually inside a voice channel and has video permission.
          sharing: Map.get(payload, "is_sharing", false) == true and Voice.can_video?(server_id, user.id),
          # The camera is on (shown in the room's list); the same permission as sharing.
          video: Map.get(payload, "is_video", false) == true and Voice.can_video?(server_id, user.id),
          # Silenced by a moderator: read from the database, never taken from the client.
          server_muted: Voice.server_muted?(server_id, user.id),
          joined_at: joined_at(previous, channel_id, payload),
          server_id: server_id
        }
    end
  end

  defp requested_room(%{"voice_channel_id" => id}) when is_binary(id) and id != "", do: id
  defp requested_room(_payload), do: nil

  # `{channel_id, server_id}` of a room the user may be in, or nil. The room they are already
  # in was checked when they entered it, so mute/deafen/share updates skip the query.
  defp room(nil, _previous, _user), do: nil

  defp room(channel_id, %{channel_id: channel_id, server_id: server_id}, _user) when not is_nil(server_id),
    do: {channel_id, server_id}

  defp room(channel_id, _previous, user) do
    case Voice.joinable_channel(channel_id, user) do
      {:ok, channel} -> {channel.id, channel.server_id}
      :error -> nil
    end
  end

  defp only_visible(entries, socket), do: Map.take(entries, MapSet.to_list(socket.assigns.visible))

  # When they entered the current voice room: kept across mute/deafen/share updates in the
  # same room. A new connection (a reconnect, a server restart) takes the time the client
  # says it entered, so the room's "since when" survives it: never in the future, never
  # more than a week back. Switching rooms or no time sent: now.
  defp joined_at(%{channel_id: channel_id, joined_at: since}, channel_id, _payload) when is_integer(since),
    do: since

  defp joined_at(_previous, _channel_id, payload) do
    now = System.system_time(:second)

    case Map.get(payload, "voice_joined_at") do
      since when is_integer(since) and since <= now and since > now - @max_room_age -> since
      _ -> now
    end
  end

  # Adds when the game started showing: kept while the same game is still reported,
  # restarted when it changes.
  defp with_since(nil, _previous, _now), do: nil

  defp with_since(game, %{game: name, since: since}, _now) when name == game.game and is_integer(since),
    do: Map.put(game, :since, since)

  defp with_since(game, _previous, now), do: Map.put(game, :since, now)
end
