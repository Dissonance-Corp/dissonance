defmodule Dissonance.Voice do
  @moduledoc """
  The Voice context.

  Handles permission verification and LiveKit JWT access token issuance for voice channels.
  """

  import Ecto.Query, warn: false


  alias Dissonance.Repo
  alias Dissonance.Accounts.User
  alias Dissonance.Channels.Channel
  alias Dissonance.ServerEvents
  alias Dissonance.Servers
  alias Dissonance.Servers.{Server, ServerMember, Permissions}

  @doc """
  Issues a LiveKit access token for `user` to join voice channel `channel_id`.
  Verifies that:
  - Channel exists and is of type `"voice"`
  - User is a member of the channel's server
  - User has `connect_voice` permission
  """
  def issue_token(channel_id, %User{} = user) do
    case Repo.get(Channel, channel_id) |> Repo.preload(:server) do
      nil ->
        {:error, :channel_not_found}

      %Channel{type: type} when type != "voice" ->
        {:error, :not_a_voice_channel}

      %Channel{server: %Server{} = server} = channel ->
        permissions = get_user_server_permissions(server, user)

        if is_nil(permissions) do
          {:error, :not_a_member}
        else
          cond do
            not Permissions.has_permission?(permissions, Permissions.connect_voice()) ->
              {:error, :permission_denied}

            # A moderator timed them out in this server.
            Servers.timed_out_until(server.id, user.id) ->
              {:error, :timed_out}

            true ->
              # A moderator may have silenced them in this server's calls.
              server_muted = server_muted?(server.id, user.id)

              can_speak =
                Permissions.has_permission?(permissions, Permissions.speak_voice()) and not server_muted

              can_video = Permissions.has_permission?(permissions, Permissions.video())

              token = generate_livekit_token(channel.id, user, can_speak: can_speak, can_video: can_video)
              livekit_url = System.get_env("LIVEKIT_URL", "http://localhost:7880")

              {:ok,
               %{
                 token: token,
                 url: livekit_url,
                 room: channel.id,
                 canSpeak: can_speak,
                 canVideo: can_video,
                 # The app shows it to everyone with its own icon.
                 serverMuted: server_muted
               }}
          end
        end
    end
  end

  @doc """
  Issues a read-only, hidden LiveKit token so a TV (Chromecast) can watch the call's shared
  screen. Same access checks as `joinable_channel/2`. The viewer cannot publish, is not listed
  to the other participants and has its own identity (`cast:<user_id>`).

  Only while `user` is in that call themselves (`in_call?/2`): the TV is a second screen of
  someone the others can see, never a way to listen to a call without being in it. The viewer
  leaves with its person (`participant_left/2`) and is taken out wherever they are
  (`remove_from_server_calls/2`).

  `url` is `LIVEKIT_CAST_URL` when set (the TV must reach it from outside the app's machine),
  otherwise `LIVEKIT_URL`. `{:error, :not_allowed | :not_in_call}`.
  """
  def issue_cast_token(channel_id, %User{} = user) do
    with {:ok, channel} <- joinable_channel(channel_id, user) |> ok_or(:not_allowed),
         true <- in_call?(channel.id, user.id) || {:error, :not_in_call} do
      url = System.get_env("LIVEKIT_CAST_URL") || System.get_env("LIVEKIT_URL", "http://localhost:7880")

      {:ok,
       %{
         token: generate_cast_viewer_token(channel.id, user),
         url: url,
         room: channel.id,
         # Who is watching: the TV must not play this person's own microphone back (echo).
         identity: to_string(user.id)
       }}
    end
  end

  defp ok_or({:ok, _} = ok, _reason), do: ok
  defp ok_or(_, reason), do: {:error, reason}

  @doc """
  Whether `user_id` is connected to `room` right now, as LiveKit says (never presence, which
  the app reports itself). False too when LiveKit could not be asked: what depends on this
  (a Cast viewer) is refused rather than given on a guess.
  """
  def in_call?(room, user_id) do
    match?({:ok, true}, in_room(room, to_string(user_id)))
  end

  # `{:ok, boolean}`, or `{:error, :livekit}` when LiveKit could not be asked.
  defp in_room(room, identity) do
    with {:ok, identities} <- Dissonance.LiveKit.list_participants(room), do: {:ok, identity in identities}
  end

  # A person's Cast viewer in a room (`generate_cast_viewer_token/2`).
  defp cast_identity(user_id), do: "cast:" <> to_string(user_id)

  # Takes a person out of `room`, and their Cast viewer with them. The answer is the person's.
  defp remove_person(room, user_id) do
    Dissonance.LiveKit.remove_participant(room, cast_identity(user_id))
    Dissonance.LiveKit.remove_participant(room, user_id)
  end

  # ---------------------------------------------------------------------------
  # Moderation in calls
  #
  # Like kick and ban, both need a role strictly above the target's (the owner can
  # never be targeted, nobody targets themselves), each with its own permission.
  # ---------------------------------------------------------------------------

  @doc """
  Silences `member` in the server's calls for everyone (`muted: true`), or lets them speak
  again. Needs "mute members". Kept on the membership, so it lasts until a moderator lifts
  it, even across calls; when they are in one of the server's calls right now, LiveKit
  takes their microphone at once (and their app shows them as silenced).
  """
  def set_server_mute(%ServerMember{} = member, %ServerMember{} = actor, muted) when is_boolean(muted) do
    with :ok <- Servers.require_can_moderate(member, actor, Permissions.mute_members()),
         {:ok, member} <- member |> Ecto.Changeset.change(voice_muted: muted) |> Repo.update() do
      sync_member_voice_permissions(member.server_id, member.user_id)
      ServerEvents.permissions_updated(member.server_id, member.user_id, Servers.member_permissions(member))
      ServerEvents.server_changed(member.server_id)
      {:ok, member}
    end
  end

  @doc """
  Syncs a member's effective voice permissions (can_speak, can_video) with LiveKit in
  whichever of the server's calls they are in. Someone who may no longer be in a call (lost
  "Connect") is taken out of it instead, their Cast viewer with them.

  Every voice room of the server is told, and LiveKit answers "not there" for the ones they
  are not in. Where they are is never read from presence: the app reports that itself, and
  someone who joined a room without saying so would keep what a moderator took away.
  """
  def sync_member_voice_permissions(server_id, user_id) do
    case Repo.get_by(ServerMember, server_id: server_id, user_id: user_id) do
      nil ->
        :ok

      member ->
        # Saved either way: if LiveKit is unreachable it applies the next time they join.
        apply_now =
          if may_be_in_call?(member),
            do: &Dissonance.LiveKit.update_permissions(&1, member.user_id, allowed_now(member)),
            else: &remove_person(&1, member.user_id)

        server_id
        |> voice_rooms()
        |> ask_rooms(apply_now)

        :ok
    end
  end

  @doc """
  Syncs everyone who is in one of the server's calls right now with LiveKit (a role changed).
  Who is there is asked of LiveKit, room by room. Whoever may no longer be in a call (lost
  "Connect") is taken out, their Cast viewer with them.
  """
  def sync_server_voice_permissions(server_id) do
    members =
      from(sm in ServerMember, where: sm.server_id == ^server_id)
      |> Repo.all()
      |> Map.new(&{to_string(&1.user_id), &1})

    server_id
    |> voice_rooms()
    |> ask_rooms(&Dissonance.LiveKit.list_participants/1)
    |> Enum.each(fn
      {room, {:ok, identities}} ->
        for identity <- identities, member = members[identity] do
          if may_be_in_call?(member),
            do: Dissonance.LiveKit.update_permissions(room, identity, allowed_now(member)),
            else: remove_person(room, identity)
        end

      {_room, _error} ->
        :ok
    end)
  end

  # What `member` may publish now: the microphone unless silenced or without "Speak", camera
  # and screen with "Video".
  defp allowed_now(%ServerMember{} = member) do
    permissions = Servers.member_permissions(member)

    [
      can_speak:
        member.voice_muted != true and Permissions.has_permission?(permissions, Permissions.speak_voice()),
      can_video: Permissions.has_permission?(permissions, Permissions.video())
    ]
  end

  @doc """
  Disconnects `member` from the server's call they are in. Needs "move members".
  `{:error, :not_in_voice}` when they are not in any of this server's calls.
  """
  def disconnect_member(%ServerMember{} = member, %ServerMember{} = actor) do
    with :ok <- Servers.require_can_moderate(member, actor, Permissions.move_members()) do
      # Each of the server's rooms is asked to let them go: LiveKit knows where they are.
      results =
        member.server_id
        |> voice_rooms()
        |> ask_rooms(&remove_person(&1, member.user_id))
        |> Enum.map(&elem(&1, 1))

      cond do
        :ok in results -> {:ok, member}
        {:error, :livekit} in results -> {:error, :livekit}
        true -> {:error, :not_in_voice}
      end
    end
  end

  @doc """
  Drops `member` from the server's calls, without a permission check (the caller decided: a
  timeout). Like a kick, every room of the server is asked of LiveKit. Always `:ok`.
  """
  def drop_from_call(%ServerMember{} = member) do
    remove_from_server_calls(member.server_id, member.user_id)
  end

  @doc """
  Moves `member` from the server's call they are in to the voice channel `channel_id` of the
  same server. Needs "move members" (and the same rank rules as disconnecting), and the member
  must be allowed to connect to voice. Their apps get `voice_move` on `user:<id>` and join
  the new channel themselves (so their sounds, presence and call screen follow).

  `{:error, :not_in_voice}` when they are not in any of this server's calls,
  `{:error, :channel_not_found}` for a channel that is not one of the server's voice channels,
  `{:error, :cannot_connect}` when the member may not join voice. Moving someone to the
  channel they are already in does nothing.
  """
  def move_member(%ServerMember{} = member, %ServerMember{} = actor, channel_id) do
    with :ok <- Servers.require_can_moderate(member, actor, Permissions.move_members()),
         {:ok, %Channel{} = channel} <- server_voice_channel(member.server_id, channel_id),
         {:ok, from} <- in_voice(member),
         :ok <- can_connect(member) do
      if from != channel.id do
        # The Dissonance team shows as "Equipe Dissonance" (byTeam), never by name.
        team? = Servers.team_actor?(actor)
        mover = if not team?, do: Repo.get(User, actor.user_id)

        DissonanceWeb.Endpoint.broadcast("user:#{member.user_id}", "voice_move", %{
          serverId: member.server_id,
          channelId: channel.id,
          channelName: channel.name,
          fromChannelId: from,
          by: mover && mover.display_name,
          byTeam: team?
        })
      end

      {:ok, member}
    end
  end

  # One of the server's voice channels, by id.
  defp server_voice_channel(server_id, channel_id) do
    with {:ok, _} <- Ecto.UUID.cast(channel_id),
         %Channel{type: "voice", server_id: ^server_id} = channel <- Repo.get(Channel, channel_id) do
      {:ok, channel}
    else
      _ -> {:error, :channel_not_found}
    end
  end

  # The server's room `member` is in, as LiveKit says: `{:ok, room}`, `{:error, :not_in_voice}`,
  # or `{:error, :livekit}` when they were not found and some room could not be asked.
  defp in_voice(member) do
    identity = to_string(member.user_id)
    answers = member.server_id |> voice_rooms() |> ask_rooms(&Dissonance.LiveKit.list_participants/1)

    there? = fn
      {_room, {:ok, identities}} -> identity in identities
      {_room, _error} -> false
    end

    case Enum.find(answers, there?) do
      {room, _} ->
        {:ok, room}

      nil ->
        if Enum.any?(answers, &match?({_room, {:error, _}}, &1)),
          do: {:error, :livekit},
          else: {:error, :not_in_voice}
    end
  end

  # The server's voice rooms (a room's name is its channel's id).
  defp voice_rooms(server_id) do
    Repo.all(from c in Channel, where: c.server_id == ^server_id and c.type == "voice", select: c.id)
  end

  # Asks LiveKit about each room at once (one HTTP call each): `[{room, answer}]`, in order.
  # A call that did not come back in time counts as LiveKit not answering.
  defp ask_rooms(rooms, fun) do
    rooms
    |> Task.async_stream(fun, max_concurrency: 8, timeout: 10_000, on_timeout: :kill_task)
    |> Enum.zip_with(rooms, fn
      {:ok, answer}, room -> {room, answer}
      {:exit, _}, room -> {room, {:error, :livekit}}
    end)
  end

  # The voice token would refuse them in the new channel: do not send them there.
  defp can_connect(member) do
    if Permissions.has_permission?(Servers.member_permissions(member), Permissions.connect_voice()),
      do: :ok,
      else: {:error, :cannot_connect}
  end

  @doc """
  `{:ok, channel}` when `channel_id` is a voice channel `user` may connect to (the checks
  of `issue_token/2`), `:error` otherwise. Presence uses it so nobody shows up in a room
  they couldn't join.
  """
  def joinable_channel(channel_id, %User{} = user) do
    with {:ok, _} <- Ecto.UUID.cast(channel_id),
         %Channel{type: "voice", server: %Server{} = server} = channel <-
           Channel |> Repo.get(channel_id) |> Repo.preload(:server),
         permissions when not is_nil(permissions) <- get_user_server_permissions(server, user),
         true <- Permissions.has_permission?(permissions, Permissions.connect_voice()),
         nil <- Servers.timed_out_until(server.id, user.id) do
      {:ok, channel}
    else
      _ -> :error
    end
  end

  @doc "Whether a moderator silenced the user in this server's calls."
  def server_muted?(server_id, user_id) do
    Repo.exists?(
      from sm in ServerMember,
        where: sm.server_id == ^server_id and sm.user_id == ^user_id and sm.voice_muted == true
    )
  end

  @doc "Whether the user has permission to share video / screen in this server."
  def can_video?(server_id, user_id) do
    case Repo.get_by(ServerMember, server_id: server_id, user_id: user_id) do
      nil -> false
      member ->
        permissions = Servers.member_permissions(member)
        Permissions.has_permission?(permissions, Permissions.video())
    end
  end

  @doc """
  LiveKit says `identity` joined `room` (its webhook, which is authenticated). A voice token
  cannot be taken back: one issued up to ten minutes before a kick, a ban, a timeout or a
  silencing still opens the room, with what it allowed then. So whoever arrives is checked
  again:

    * someone who may not be there (not a member, without "Connect", timed out, suspended)
      is taken out;
    * someone restricted now (silenced, without "Speak" or "Video") gets today's permissions
      in place of the token's.

  A Cast viewer (`cast:<user id>`) is checked as its person: it stays only while they may be
  in the call and are in that room themselves (a viewer token lasts five minutes, and could
  be used after they left).

  Only the servers' voice channels: a direct call's room is not looked at here. LiveKit is
  called in the background; always `:ok`.
  """
  def participant_joined(room, "cast:" <> owner = viewer) when is_binary(room) do
    with {:ok, _} <- Ecto.UUID.cast(room),
         {:ok, user_id} <- Ecto.UUID.cast(owner),
         %Channel{type: "voice", server_id: server_id} <- Repo.get(Channel, room) do
      allowed? = may_be_in_call?(Repo.get_by(ServerMember, server_id: server_id, user_id: user_id))

      background(fn ->
        # When LiveKit cannot say who is there, the viewer is left: taking it out would fail too.
        if not allowed? or in_room(room, user_id) == {:ok, false},
          do: Dissonance.LiveKit.remove_participant(room, viewer)
      end)
    else
      _ -> :ok
    end
  end

  def participant_joined(room, identity) when is_binary(room) and is_binary(identity) do
    with {:ok, _} <- Ecto.UUID.cast(room),
         {:ok, user_id} <- Ecto.UUID.cast(identity),
         %Channel{type: "voice", server_id: server_id} <- Repo.get(Channel, room) do
      member = Repo.get_by(ServerMember, server_id: server_id, user_id: user_id)

      cond do
        not may_be_in_call?(member) ->
          background(fn -> remove_person(room, user_id) end)

        (allowed = allowed_now(member)) != [can_speak: true, can_video: true] ->
          background(fn -> Dissonance.LiveKit.update_permissions(room, user_id, allowed) end)

        true ->
          :ok
      end
    else
      _ -> :ok
    end
  end

  def participant_joined(_room, _identity), do: :ok

  @doc """
  LiveKit says `identity` left `room` (its webhook). When it is a person leaving one of the
  servers' voice channels, their Cast viewer leaves with them: a TV must not go on playing a
  call its person is no longer in.

  Asked again after a moment (`:cast_leave_grace_ms`), so a connection that dropped and came
  back does not turn the TV off. In the background; always `:ok`.
  """
  def participant_left(room, identity) when is_binary(room) and is_binary(identity) do
    with {:ok, _} <- Ecto.UUID.cast(room),
         {:ok, user_id} <- Ecto.UUID.cast(identity),
         %Channel{type: "voice"} <- Repo.get(Channel, room) do
      grace = Application.get_env(:dissonance, :cast_leave_grace_ms, 15_000)

      background(fn ->
        if grace > 0, do: Process.sleep(grace)

        if in_room(room, user_id) == {:ok, false},
          do: Dissonance.LiveKit.remove_participant(room, cast_identity(user_id))
      end)
    else
      _ -> :ok
    end
  end

  def participant_left(_room, _identity), do: :ok

  # The checks of `issue_token/2`, for someone already holding a token.
  defp may_be_in_call?(nil), do: false

  defp may_be_in_call?(%ServerMember{} = member) do
    Permissions.has_permission?(Servers.member_permissions(member), Permissions.connect_voice()) and
      is_nil(Servers.timed_out_until(member.server_id, member.user_id)) and
      not match?(%User{suspended_at: %DateTime{}}, Repo.get(User, member.user_id))
  end

  defp background(fun) do
    if Application.get_env(:dissonance, :voice_async, true) do
      Task.start(fun)
    else
      # Tests: inline, so the LiveKit calls are done before the test looks for them.
      fun.()
    end

    :ok
  end

  @doc "Returns the permission integer for a user on a given server, or nil if not a member."
  def get_user_server_permissions(%Server{owner_id: owner_id}, %User{id: user_id})
      when owner_id == user_id do
    Permissions.all_permissions()
  end

  def get_user_server_permissions(%Server{id: server_id}, %User{id: user_id}) do
    case Repo.get_by(ServerMember, server_id: server_id, user_id: user_id) do
      nil -> nil
      %ServerMember{} = member -> Dissonance.Servers.member_permissions(member)
    end
  end

  @doc """
  Takes `user_id` out of every call of `server_id` (kicked, banned or left), and their Cast
  viewer too (a TV watching a call for them, wherever they are themselves). Each of the
  server's voice rooms is asked of LiveKit: presence is reported by the app itself, so it
  can't be trusted to say where they are. Runs in the background; "not in that room" is the
  usual answer and is ignored.
  """
  def remove_from_server_calls(server_id, user_id) do
    rooms = Repo.all(from c in Channel, where: c.server_id == ^server_id and c.type == "voice", select: c.id)
    background(fn -> Enum.each(rooms, &remove_person(&1, user_id)) end)
  end

  @doc """
  Takes `user_id` out of the calls of every server they belong to (their account was
  suspended). Like `remove_from_server_calls/2`: asks LiveKit, in the background.
  """
  def remove_from_all_calls(user_id) do
    rooms =
      Repo.all(
        from c in Channel,
          join: m in ServerMember,
          on: m.server_id == c.server_id,
          where: m.user_id == ^user_id and c.type == "voice",
          select: c.id
      )

    background(fn -> Enum.each(rooms, &remove_person(&1, user_id)) end)
  end

  # How long a voice token lets someone into the call. Short on purpose: a token can't be
  # revoked, and whoever was kicked, banned or silenced could reuse one issued before (they
  # are checked again when LiveKit says they joined, `participant_joined/2`; the short life
  # is what is left where its webhook is not set up). Calls last longer than this without
  # trouble: LiveKit sends the connected app fresh tokens (with the permissions it has now),
  # and the apps ask for a new one whenever they rejoin.
  @token_ttl_seconds 10 * 60

  # A Cast viewer token only matters when the TV connects; keep it as short as the voice one.
  @cast_token_ttl_seconds 5 * 60

  @doc "Generates a signed LiveKit JWT access token."
  def generate_livekit_token(room_name, %User{} = user, opts \\ []) do
    api_key = Dissonance.LiveKit.Credentials.key()
    api_secret = Dissonance.LiveKit.Credentials.secret()

    now = System.system_time(:second)
    exp = now + Keyword.get(opts, :ttl, @token_ttl_seconds)

    # LiveKit rejects tokens whose "nbf" is in its future. Clocks on dev machines
    # are often a minute or more ahead of the server, so allow a generous margin.
    nbf = now - 300

    can_speak = Keyword.get(opts, :can_speak, true)
    can_video = Keyword.get(opts, :can_video, true)

    # "Falar" allows the microphone; "Vídeo" allows the camera and screen sharing (with its audio).
    # LiveKit treats an empty source list as "everything", so publishing is switched off instead.
    sources =
      if(can_speak, do: ["microphone"], else: []) ++
        if(can_video, do: ["camera", "screen_share", "screen_share_audio"], else: [])

    header = %{
      "alg" => "HS256",
      "typ" => "JWT"
    }

    payload = %{
      "iss" => api_key,
      # Who they are in the room: their account id, or `:identity` (someone of another
      # instance in a call hosted here goes by their id at home, which their app knows).
      "sub" => to_string(Keyword.get(opts, :identity, user.id)),
      "name" => user.display_name,
      "nbf" => nbf,
      "exp" => exp,
      "video" => %{
        "room" => room_name,
        "roomJoin" => true,
        "canPublish" => sources != [],
        "canPublishSources" => sources,
        "canSubscribe" => true,
        "canPublishData" => true,
        # The client broadcasts its mute/deafen state through participant metadata.
        "canUpdateOwnMetadata" => true
      }
    }

    encode_jwt(header, payload, api_secret)
  end

  # Viewer-only token for a Cast Receiver: subscribe only, hidden, short-lived.
  defp generate_cast_viewer_token(room_name, %User{} = user) do
    api_key = Dissonance.LiveKit.Credentials.key()
    api_secret = Dissonance.LiveKit.Credentials.secret()
    now = System.system_time(:second)

    payload = %{
      "iss" => api_key,
      "sub" => "cast:" <> to_string(user.id),
      "name" => "Cast",
      "nbf" => now - 300,
      "exp" => now + @cast_token_ttl_seconds,
      "video" => %{
        "room" => room_name,
        "roomJoin" => true,
        "hidden" => true,
        "canPublish" => false,
        "canPublishData" => false,
        "canSubscribe" => true
      }
    }

    encode_jwt(%{"alg" => "HS256", "typ" => "JWT"}, payload, api_secret)
  end

  defp encode_jwt(header, payload, secret) do
    header_b64 = header |> Jason.encode!() |> Base.url_encode64(padding: false)
    payload_b64 = payload |> Jason.encode!() |> Base.url_encode64(padding: false)
    signing_input = header_b64 <> "." <> payload_b64
    signature = :crypto.mac(:hmac, :sha256, secret, signing_input) |> Base.url_encode64(padding: false)

    signing_input <> "." <> signature
  end
end
