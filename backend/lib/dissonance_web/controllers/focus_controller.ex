defmodule DissonanceWeb.FocusController do
  @moduledoc """
  Focus mode (silenced channels and servers) and what each notifies of.

    GET    /api/focus/muted                        — silenced channels, levels and server settings
    PUT    /api/servers/:server_id/mute            — silence a whole server (optional "minutes")
    DELETE /api/servers/:server_id/mute            — re-enable it
    PUT    /api/servers/:server_id/notifications   — "level", "suppressEveryone", "muteEvents", "mobilePush"
    PUT    /api/channels/:channel_id/mute          — silence a channel (optional "minutes")
    DELETE /api/channels/:channel_id/mute          — re-enable a channel
    PUT    /api/channels/:channel_id/notifications — "all", "mentions" or "none"
    GET    /api/channels/:channel_id/focus-summary — what was missed while silenced
  """

  use DissonanceWeb, :controller

  alias Dissonance.FocusMode

  # Longest timed silence: 30 days (longer is "until turned back on").
  @max_minutes 30 * 24 * 60

  def index(conn, _params) do
    user = conn.assigns.current_user
    muted = FocusMode.list_muted(user)
    levels = FocusMode.list_levels(user)

    json(conn, %{
      muted: Enum.map(muted, &%{channelId: &1.channel_id, mutedAt: &1.muted_at, mutedUntil: &1.muted_until}),
      levels: Enum.map(levels, &%{channelId: &1.channel_id, level: &1.level}),
      servers: user |> FocusMode.list_servers() |> Enum.map(&FocusMode.serialize_server/1)
    })
  end

  def mute(conn, %{"channel_id" => channel_id} = params) do
    case FocusMode.mute(conn.assigns.current_user, channel_id, parse_minutes(params["minutes"])) do
      {:ok, %{muted_at: muted_at, muted_until: muted_until}} ->
        json(conn, %{channelId: channel_id, mutedAt: muted_at, mutedUntil: muted_until})

      {:ok, nil} ->
        not_found(conn)

      {:error, :not_found} ->
        not_found(conn)
    end
  end

  def unmute(conn, %{"channel_id" => channel_id}) do
    :ok = FocusMode.unmute(conn.assigns.current_user, channel_id)
    send_resp(conn, 204, "")
  end

  def notifications(conn, %{"channel_id" => channel_id} = params) do
    case FocusMode.set_level(conn.assigns.current_user, channel_id, params["level"]) do
      {:ok, level} -> json(conn, %{channelId: channel_id, level: level})
      {:error, :not_found} -> not_found(conn)
      {:error, :invalid} -> conn |> put_status(422) |> json(%{error: "invalid level"})
    end
  end

  def mute_server(conn, %{"server_id" => server_id} = params) do
    conn.assigns.current_user
    |> FocusMode.mute_server(server_id, parse_minutes(params["minutes"]))
    |> server_reply(conn)
  end

  def unmute_server(conn, %{"server_id" => server_id}) do
    conn.assigns.current_user |> FocusMode.unmute_server(server_id) |> server_reply(conn)
  end

  def server_notifications(conn, %{"server_id" => server_id} = params) do
    attrs =
      for {from, to} <- [
            {"level", "level"},
            {"suppressEveryone", "suppress_everyone"},
            {"muteEvents", "mute_events"},
            {"mobilePush", "mobile_push"}
          ],
          Map.has_key?(params, from),
          into: %{},
          do: {to, params[from]}

    conn.assigns.current_user |> FocusMode.update_server(server_id, attrs) |> server_reply(conn)
  end

  defp server_reply({:ok, setting}, conn), do: json(conn, FocusMode.serialize_server(setting))

  defp server_reply({:error, :not_found}, conn),
    do: conn |> put_status(404) |> json(%{error: "server not found"})

  defp server_reply({:error, :invalid}, conn),
    do: conn |> put_status(422) |> json(%{error: "invalid settings"})

  def summary(conn, %{"channel_id" => channel_id}) do
    case FocusMode.summary(conn.assigns.current_user, channel_id) do
      {:ok, summary} -> json(conn, %{summary: summary})
      {:error, :not_found} -> not_found(conn)
    end
  end

  # Minutes as a positive integer up to the maximum; anything else means "until turned back on".
  defp parse_minutes(minutes) when is_integer(minutes) and minutes > 0, do: min(minutes, @max_minutes)

  defp parse_minutes(minutes) when is_binary(minutes) do
    case Integer.parse(minutes) do
      {value, ""} -> parse_minutes(value)
      _ -> nil
    end
  end

  defp parse_minutes(_), do: nil

  defp not_found(conn), do: conn |> put_status(404) |> json(%{error: "channel not found"})
end
