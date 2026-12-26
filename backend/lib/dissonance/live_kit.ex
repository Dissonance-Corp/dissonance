defmodule Dissonance.LiveKit do
  @moduledoc """
  Calls to LiveKit's server API (RoomService over Twirp, with JSON bodies), signed with the
  same key and secret as the voice tokens. Used by moderators to silence someone in a call
  and to disconnect them from it.

  The API lives at the same address as `LIVEKIT_URL` (with `ws://`/`wss://` read as
  `http://`/`https://`); `LIVEKIT_API_URL` overrides it when the backend has to reach
  LiveKit some other way.
  """

  require Logger

  @doc """
  Changes what `identity` may publish in `room`: the microphone only with `can_speak`,
  camera and screen sharing only with `can_video`. LiveKit unpublishes at once the tracks
  that are no longer allowed.
  """
  def update_permissions(room, identity, opts) do
    sources =
      if(Keyword.get(opts, :can_speak, true), do: ["MICROPHONE"], else: []) ++
        if(Keyword.get(opts, :can_video, true), do: ["CAMERA", "SCREEN_SHARE", "SCREEN_SHARE_AUDIO"], else: [])

    call("UpdateParticipant", room, %{
      room: room,
      identity: to_string(identity),
      permission: %{
        can_subscribe: true,
        # An empty source list means "everything" to LiveKit, so publishing is switched off instead.
        can_publish: sources != [],
        can_publish_sources: sources,
        can_publish_data: true,
        # The client broadcasts its mute/deafen state through participant metadata.
        can_update_metadata: true
      }
    })
  end

  @doc "Disconnects `identity` from `room`."
  def remove_participant(room, identity) do
    call("RemoveParticipant", room, %{room: room, identity: to_string(identity)})
  end

  @doc """
  The identities (user ids) connected to `room` right now: `{:ok, [identity]}`. A room that
  does not exist is `{:ok, []}`; `{:error, :livekit}` when LiveKit could not be asked (callers
  must not read that as "nobody is there").
  """
  def list_participants(room) do
    case request("ListParticipants", room, %{room: room}) do
      {:ok, %{"participants" => participants}} when is_list(participants) ->
        {:ok, for(%{"identity" => identity} <- participants, do: identity)}

      {:ok, _} ->
        {:ok, []}

      {:error, :not_in_room} ->
        {:ok, []}

      {:error, _} = error ->
        error
    end
  end

  # :ok, {:error, :not_in_room} when the room or the person is not there (anymore),
  # {:error, :livekit} for anything else.
  defp call(method, room, body) do
    with {:ok, _} <- request(method, room, body), do: :ok
  end

  # Like `call/3`, with the answer's body.
  defp request(method, room, body) do
    url = api_url() <> "/twirp/livekit.RoomService/" <> method

    options = [json: body, auth: {:bearer, admin_token(room)}, retry: false, receive_timeout: 5_000]

    # `:livekit_req_options`: the tests answer these calls themselves (config/test.exs).
    case Req.post(url, options ++ Application.get_env(:dissonance, :livekit_req_options, [])) do
      {:ok, %{status: 200, body: resp}} ->
        {:ok, resp}

      {:ok, %{status: 404}} ->
        {:error, :not_in_room}

      {:ok, %{status: status, body: resp}} ->
        Logger.warning("[LiveKit] #{method} falhou status=#{status} body=#{inspect(resp)}")
        {:error, :livekit}

      {:error, reason} ->
        Logger.warning("[LiveKit] #{method} falhou: #{inspect(reason)}")
        {:error, :livekit}
    end
  end

  @doc false
  def api_url do
    (System.get_env("LIVEKIT_API_URL") || System.get_env("LIVEKIT_URL") || "http://localhost:7880")
    |> String.replace(~r{^wss://}, "https://")
    |> String.replace(~r{^ws://}, "http://")
    |> String.trim_trailing("/")
  end

  # Short-lived token allowed to administer one room.
  defp admin_token(room) do
    api_key = Dissonance.LiveKit.Credentials.key()
    api_secret = Dissonance.LiveKit.Credentials.secret()
    now = System.system_time(:second)

    header = %{"alg" => "HS256", "typ" => "JWT"}

    payload = %{
      "iss" => api_key,
      # Same clock margin as the voice tokens.
      "nbf" => now - 300,
      "exp" => now + 600,
      "video" => %{"room" => room, "roomAdmin" => true}
    }

    header_b64 = header |> Jason.encode!() |> Base.url_encode64(padding: false)
    payload_b64 = payload |> Jason.encode!() |> Base.url_encode64(padding: false)
    signing_input = header_b64 <> "." <> payload_b64
    signature = :crypto.mac(:hmac, :sha256, api_secret, signing_input) |> Base.url_encode64(padding: false)

    signing_input <> "." <> signature
  end
end
