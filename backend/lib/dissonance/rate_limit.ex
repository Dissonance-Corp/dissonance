defmodule Dissonance.RateLimit do
  @moduledoc """
  Per-user limits on actions that write something (messages, reactions, friend
  requests, uploads…), and the slow mode of text channels.

  Counters live in Redis (`Dissonance.RateLimit.Storage`), so restarting the backend
  doesn't reset them. The numbers are meant to be generous for a person and stop a
  script. Each one can be changed in the app config:

      config :dissonance, Dissonance.RateLimit, message: {10, 10_000}

  where the tuple is `{how many, per milliseconds}`.

  Both checks answer `:ok` or `{:error, seconds}`, the time until the next try is let
  through. The windows are fixed: trying again while refused doesn't push the end back.
  """

  @storage {Dissonance.RateLimit.Storage, Dissonance.RateLimit.Ets}

  @defaults [
    # Channel and DM messages together, over the socket or REST.
    message: {10, 10_000},
    edit: {20, 60_000},
    # Adding and removing reactions.
    reaction: {20, 10_000},
    friend_request: {20, 3_600_000},
    upload: {30, 60_000},
    server_create: {10, 3_600_000},
    invite_create: {30, 3_600_000},
    # Group DMs created.
    dm_group_create: {10, 3_600_000},
    # Key packages taken to add devices to an encrypted conversation (Dissonance.E2ee).
    # Each request can use up one-time packages of other people's devices.
    e2ee_claim: {30, 60_000},
    # Commits and proposals of encrypted conversations: devices joining, leaving, being
    # removed, keys being refreshed.
    e2ee_commit: {60, 60_000},
    # Turning encryption on in a conversation, or resetting it.
    e2ee_enable: {20, 3_600_000},
    # Writing to one's backup (a batch of records each), or wrapping its key anew. A new
    # device restoring only reads; one catching up writes a batch per page.
    e2ee_backup: {120, 60_000},
    # Messages of one server (the key is its id) assisted moderation may ask Claude about.
    automod_ai: {200, 3_600_000},
    # Signed requests from another instance (the key is "peer:<domain>"), on top of the
    # limits of the people they act for (docs/federation.md section 6).
    federation_request: {600, 60_000},
    # Signed requests whose key this instance has to fetch first (an instance it doesn't know
    # yet, or a new key), per IP (the key is "ip:<address>").
    federation_key_fetch: {30, 60_000},
    # Identity tokens a person asks for (to sign in on other instances).
    federation_identity_token: {30, 60_000},
    # Guest sign-ins with an identity token, per IP (the key is "ip:<address>").
    guest_session: {30, 60_000},
    # Key packages another instance takes from this one's devices (per instance), and from
    # each device (the key is the device's id): one instance can't empty a device's packages.
    federation_key_packages: {300, 60_000},
    federation_key_packages_device: {10, 60_000},
    # Files of conversations across instances, each way, per instance (the key is
    # "peer:<domain>"): what one instance can make this one store.
    federation_files: {300, 3_600_000},
    # Calls ringing a phone here from another instance: per instance, and per person.
    federation_ring: {30, 60_000},
    federation_ring_person: {6, 60_000},
    # Notifications another instance asks for (Dissonance.Federation.Notify): per peer, and
    # per person here.
    federation_notify: {120, 60_000},
    federation_notify_person: {10, 60_000},
    # Reports another instance's team passes on (Dissonance.Federation.Reports).
    federation_reports: {20, 3_600_000},
    # Friend requests from another instance to one person here (the key is
    # "<domain>><person id>").
    federation_friend_request: {5, 3_600_000},
    # The outside checks someone setting up an instance asks for (Dissonance.SelfhostCheck),
    # per IP (the key is "ip:<address>"): a few per setup, never a scan.
    selfhost_check: {30, 3_600_000}
  ]

  @actions Keyword.keys(@defaults)

  @doc "The storage tuple PlugAttack rules use (`DissonanceWeb.AuthRateLimit` shares it)."
  def storage, do: @storage

  def child_spec(_opts),
    do: Dissonance.RateLimit.Storage.child_spec(elem(@storage, 1))

  @doc "Counts one `action` for `user_id`. `:ok | {:error, retry_after_seconds}`."
  def check(action, user_id) when action in @actions and is_binary(user_id) do
    {limit, period} = limit(action)

    case PlugAttack.Rule.throttle({:user, action, user_id},
           limit: limit,
           period: period,
           storage: @storage
         ) do
      {:block, {:throttle, data}} ->
        # Seen in the admin's "Ataques" tab (no address here: these limits are per person).
        Dissonance.Security.record(:throttled)
        {:error, seconds_until(data[:expires_at])}

      _ ->
        :ok
    end
  end

  @doc """
  Slow mode: one message per `seconds` per person in that channel. The wait starts at
  the message that was let through. `seconds` of 0 (the default) is no slow mode.
  Who may bypass it is the caller's decision (see `slowmode_exempt?/2`).
  """
  def check_slowmode(_channel_id, _user_id, seconds) when seconds in [nil, 0], do: :ok

  def check_slowmode(channel_id, user_id, seconds) when is_integer(seconds) and seconds > 0 do
    {mod, name} = @storage
    key = {:slowmode, channel_id, user_id}
    now = System.system_time(:millisecond)

    case mod.read(name, key, now) do
      {:ok, until} when until > now ->
        {:error, seconds_until(until)}

      _ ->
        until = now + seconds * 1000
        :ok = mod.write(name, key, until, until)
        :ok
    end
  end

  @doc """
  Everything a message in a text channel goes through: the per-user message limit,
  then the channel's slow mode (read fresh, so a change applies to open sockets).
  `:ok | {:error, "rate_limited" | "slowmode", seconds}`.
  """
  def check_channel_message(user_id, channel_id, membership, server) do
    with {:limit, :ok} <- {:limit, check(:message, user_id)},
         {:slow, :ok} <- {:slow, slowmode(user_id, channel_id, membership, server)} do
      :ok
    else
      {:limit, {:error, seconds}} -> {:error, "rate_limited", seconds}
      {:slow, {:error, seconds}} -> {:error, "slowmode", seconds}
    end
  end

  defp slowmode(user_id, channel_id, membership, server) do
    if slowmode_exempt?(membership, server) do
      :ok
    else
      import Ecto.Query, only: [from: 2]

      seconds =
        Dissonance.Repo.one(
          from c in Dissonance.Channels.Channel,
            where: c.id == ^channel_id,
            select: c.slowmode_seconds
        )

      check_slowmode(channel_id, user_id, seconds)
    end
  end

  @doc "Owners and members who can manage the channel or delete messages aren't slowed."
  def slowmode_exempt?(%Dissonance.Servers.ServerMember{} = membership, server) do
    alias Dissonance.Servers
    alias Dissonance.Servers.Permissions

    server.owner_id == membership.user_id or
      Servers.has_permission?(membership, Permissions.manage_channels()) or
      Servers.has_permission?(membership, Permissions.delete_messages())
  end

  @doc "The configured `{limit, period_ms}` of `action`."
  def limit(action) do
    :dissonance
    |> Application.get_env(__MODULE__, [])
    |> Keyword.get(action, Keyword.fetch!(@defaults, action))
  end

  defp seconds_until(ms_epoch),
    do: max(1, ceil((ms_epoch - System.system_time(:millisecond)) / 1000))
end
