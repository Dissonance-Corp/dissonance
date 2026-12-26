defmodule Dissonance.Analytics.VoiceSessions do
  @moduledoc """
  Who was in which voice room, and for how long: LiveKit's webhooks open and close
  `voice_sessions`, the BI adds them up per day (`Dissonance.Analytics.Rollup`).

  LiveKit, not the app, tells when someone leaves, so a closed laptop or a dropped connection
  still ends the stay (LiveKit notices the participant gone and sends `participant_left`).

  - `participant_joined`: opens a stay (once per LiveKit participant id).
  - `participant_left`: closes it.
  - `room_finished`: closes every stay still open in that room.

  Rooms are voice channels (the room name is the channel id) and identities are user ids. Anything
  else (the TV of a screen Cast, `cast:<user id>`, or an unknown room) is ignored.

  A stay with no "left" (a webhook lost while the backend was down) counts for at most
  `max_open_hours/0` and is then closed by `close_stale/0`.
  """

  import Ecto.Query, warn: false

  require Logger

  alias Dissonance.Channels.Channel
  alias Dissonance.Repo

  @max_open_hours 12
  # LiveKit signs with a short-lived token; a little clock skew is fine.
  @leeway_seconds 60

  def max_open_hours, do: @max_open_hours

  # ---------------------------------------------------------------------------
  # Signature
  # ---------------------------------------------------------------------------

  @doc """
  Checks a webhook: `authorization` is the JWT LiveKit sends, signed (HS256) with the API secret
  of the key in `iss`, whose `sha256` claim is the hash of the exact body.
  """
  def verify(raw_body, authorization) when is_binary(raw_body) do
    api_key = Dissonance.LiveKit.Credentials.key()
    api_secret = Dissonance.LiveKit.Credentials.secret()

    with token when is_binary(token) <- authorization || {:error, :missing},
         [h, p, s] <- String.split(String.replace_prefix(token, "Bearer ", ""), ".") |> ok_parts(),
         {:ok, signature} <- Base.url_decode64(s, padding: false),
         true <- Plug.Crypto.secure_compare(signature, :crypto.mac(:hmac, :sha256, api_secret, h <> "." <> p)) || {:error, :bad_signature},
         {:ok, json} <- Base.url_decode64(p, padding: false),
         {:ok, claims} <- Jason.decode(json),
         true <- claims["iss"] == api_key || {:error, :wrong_key},
         :ok <- check_time(claims),
         true <- body_hash_matches?(claims["sha256"], raw_body) || {:error, :body_mismatch} do
      :ok
    else
      {:error, reason} -> {:error, reason}
      _ -> {:error, :malformed}
    end
  end

  defp ok_parts([_, _, _] = parts), do: parts
  defp ok_parts(_), do: {:error, :malformed}

  defp check_time(claims) do
    now = System.system_time(:second)

    cond do
      is_integer(claims["exp"]) and claims["exp"] + @leeway_seconds < now -> {:error, :expired}
      is_integer(claims["nbf"]) and claims["nbf"] - @leeway_seconds > now -> {:error, :not_yet}
      true -> :ok
    end
  end

  # LiveKit puts the standard base64 of the SHA-256 of the body in `sha256`.
  defp body_hash_matches?(claim, body) when is_binary(claim) do
    digest = :crypto.hash(:sha256, body)
    Plug.Crypto.secure_compare(claim, Base.encode64(digest)) or Plug.Crypto.secure_compare(claim, Base.encode64(digest, padding: false))
  end

  defp body_hash_matches?(_, _), do: false

  # ---------------------------------------------------------------------------
  # Events
  # ---------------------------------------------------------------------------

  @doc "Applies one webhook event (already verified). Unknown events and rooms are `:ignored`."
  def apply_event(%{"event" => "participant_joined", "room" => %{"name" => room}, "participant" => p} = event) do
    with {:ok, channel_id, server_id} <- voice_room(room),
         {:ok, user_id} <- user_identity(p["identity"]),
         sid when is_binary(sid) and sid != "" <- p["sid"] do
      joined = event_time(p["joinedAt"]) || event_time(event["createdAt"]) || now()

      Repo.insert_all(
        "voice_sessions",
        [
          %{
            id: Ecto.UUID.dump!(Ecto.UUID.generate()),
            user_id: Ecto.UUID.dump!(user_id),
            channel_id: Ecto.UUID.dump!(channel_id),
            server_id: Ecto.UUID.dump!(server_id),
            participant_sid: sid,
            joined_at: joined
          }
        ],
        on_conflict: :nothing,
        conflict_target: [:participant_sid]
      )

      :ok
    else
      _ -> :ignored
    end
  end

  def apply_event(%{"event" => "participant_left", "participant" => %{"sid" => sid}} = event) when is_binary(sid) do
    left = event_time(event["createdAt"]) || now()

    {count, _} =
      from(v in "voice_sessions", where: v.participant_sid == ^sid and is_nil(v.left_at))
      |> Repo.update_all(set: [left_at: left])

    if count > 0, do: :ok, else: :ignored
  end

  def apply_event(%{"event" => "room_finished", "room" => %{"name" => room}} = event) do
    case Ecto.UUID.cast(room) do
      {:ok, channel_id} ->
        left = event_time(event["createdAt"]) || now()

        from(v in "voice_sessions", where: v.channel_id == type(^channel_id, Ecto.UUID) and is_nil(v.left_at))
        |> Repo.update_all(set: [left_at: left])

        :ok

      :error ->
        :ignored
    end
  end

  def apply_event(_), do: :ignored

  @doc "Closes stays left open longer than `max_open_hours/0` (their \"left\" never came)."
  def close_stale do
    cutoff = NaiveDateTime.add(NaiveDateTime.utc_now(), -@max_open_hours * 3600, :second) |> NaiveDateTime.truncate(:second)

    %{num_rows: count} =
      Repo.query!(
        """
        UPDATE voice_sessions SET left_at = joined_at + make_interval(hours => $2)
        WHERE left_at IS NULL AND joined_at < $1
        """,
        [cutoff, @max_open_hours]
      )

    if count > 0, do: Logger.info("closed #{count} voice stays with no \"left\" webhook")
    count
  end

  # The room of a voice channel that still exists: its id and its server's.
  defp voice_room(room) do
    with {:ok, id} <- Ecto.UUID.cast(room),
         %{server_id: server_id} when not is_nil(server_id) <-
           Repo.one(from c in Channel, where: c.id == ^id and c.type == "voice", select: %{server_id: c.server_id}) do
      {:ok, id, server_id}
    else
      _ -> :error
    end
  end

  # A person (their user id); the Cast TV and anything else are not.
  defp user_identity(identity) when is_binary(identity) do
    case Ecto.UUID.cast(identity) do
      {:ok, id} -> {:ok, id}
      :error -> :error
    end
  end

  defp user_identity(_), do: :error

  # LiveKit sends Unix seconds, as a number or a string.
  defp event_time(value) when is_integer(value) and value > 0, do: DateTime.from_unix!(value) |> DateTime.to_naive()

  defp event_time(value) when is_binary(value) do
    case Integer.parse(value) do
      {n, ""} -> event_time(n)
      _ -> nil
    end
  end

  defp event_time(_), do: nil

  defp now, do: NaiveDateTime.utc_now() |> NaiveDateTime.truncate(:second)
end
