defmodule Dissonance.LiveThumbnails do
  @moduledoc """
  A still picture of each live (screen share), so people can see what someone is streaming
  before choosing to watch it.

  The app of whoever is live sends a small JPEG (or WebP) of their screen every ~30 seconds.
  It is kept in Redis for a few minutes, one per person and voice channel: a live that stops
  sending (it ended, the app closed) simply expires. Anyone in the channel's server can see it.
  """

  alias Dissonance.Repo
  alias Dissonance.Accounts.User
  alias Dissonance.Channels.Channel
  alias Dissonance.Servers.{Server, Permissions}
  alias Dissonance.Voice

  # Longer than the app's interval between pictures, so a live never shows a gap.
  @ttl_seconds 180
  @max_bytes 300_000

  @doc "The largest picture accepted, in bytes."
  def max_bytes, do: @max_bytes

  @doc """
  Stores `image` (a JPEG or WebP binary) as the current picture of `user`'s live in
  `channel_id`. Needs the "Vídeo" permission, the same one that allows going live.

  Returns `:ok` or `{:error, :not_found | :permission_denied | :invalid_image | :unavailable}`.
  """
  def put(channel_id, %User{} = user, image) when is_binary(image) do
    with {:ok, _channel} <- voice_channel(channel_id, user, :share),
         :ok <- check_image(image) do
      case Redix.command(:redix, ["SET", key(channel_id, user.id), image, "EX", Integer.to_string(@ttl_seconds)]) do
        {:ok, _} -> :ok
        {:error, _} -> {:error, :unavailable}
      end
    end
  end

  def put(_channel_id, _user, _image), do: {:error, :invalid_image}

  @doc "Removes `user`'s picture in `channel_id` (the live ended). Always `:ok`."
  def delete(channel_id, %User{} = user) do
    case Ecto.UUID.cast(channel_id) do
      {:ok, _} -> Redix.command(:redix, ["DEL", key(channel_id, user.id)])
      :error -> :ok
    end

    :ok
  end

  @doc """
  The current picture of `user_id`'s live in `channel_id`, as seen by `viewer` (who must be in
  the channel's server).

  Returns `{:ok, binary}` or `{:error, :not_found}`.
  """
  def get(channel_id, %User{} = viewer, user_id) when is_binary(user_id) do
    with {:ok, _channel} <- voice_channel(channel_id, viewer, :view),
         {:ok, _} <- Ecto.UUID.cast(user_id),
         {:ok, image} when is_binary(image) <- Redix.command(:redix, ["GET", key(channel_id, user_id)]) do
      {:ok, image}
    else
      _ -> {:error, :not_found}
    end
  end

  def get(_channel_id, _viewer, _user_id), do: {:error, :not_found}

  @doc "The picture's content type, from its first bytes."
  def content_type(<<0xFF, 0xD8, 0xFF, _::binary>>), do: "image/jpeg"
  def content_type(<<"RIFF", _size::binary-size(4), "WEBP", _::binary>>), do: "image/webp"
  def content_type(_), do: "application/octet-stream"

  defp check_image(image) do
    cond do
      byte_size(image) > @max_bytes -> {:error, :invalid_image}
      content_type(image) == "application/octet-stream" -> {:error, :invalid_image}
      true -> :ok
    end
  end

  # The voice channel, when `user` is in its server (and, to share, may go live).
  defp voice_channel(channel_id, %User{} = user, mode) do
    with {:ok, _} <- Ecto.UUID.cast(channel_id),
         %Channel{type: "voice", server: %Server{} = server} = channel <-
           Channel |> Repo.get(channel_id) |> Repo.preload(:server),
         permissions when not is_nil(permissions) <- Voice.get_user_server_permissions(server, user) do
      if mode == :share and not Permissions.has_permission?(permissions, Permissions.video()) do
        {:error, :permission_denied}
      else
        {:ok, channel}
      end
    else
      _ -> {:error, :not_found}
    end
  end

  defp key(channel_id, user_id), do: "live_thumb:#{String.downcase(channel_id)}:#{String.downcase(user_id)}"
end
