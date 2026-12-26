defmodule DissonanceWeb.AnalyticsController do
  @moduledoc """
  GET /api/admin/analytics?days=30 — business intelligence for administrators.
  Protected by the admin pipeline in the router.
  """

  use DissonanceWeb, :controller

  alias Dissonance.Analytics
  alias DissonanceWeb.Presence

  def index(conn, params) do
    days =
      case Integer.parse(to_string(params["days"] || "")) do
        {n, ""} -> n
        _ -> nil
      end

    opts = if days, do: [days: days], else: []
    json(conn, %{data: Analytics.report(online_users(), opts)})
  end

  # GET /api/admin/analytics/v2?from=2026-10-01&to=2026-10-31&server=<id>
  # Dates are local days (inclusive); without them, the last 30 days. Without `server`, the whole
  # platform.
  def report(conn, params) do
    with {:ok, from} <- date_param(params["from"]),
         {:ok, to} <- date_param(params["to"]) do
      server = if params["server"] in [nil, ""], do: nil, else: params["server"]

      case Dissonance.Analytics.Report.build(online_users(), from: from, to: to, server_id: server) do
        {:ok, report} -> json(conn, %{data: report})
        {:error, :not_found} -> conn |> put_status(:not_found) |> json(%{error: "server_not_found"})
      end
    else
      :error -> conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid_date"})
    end
  end

  # GET /api/admin/analytics/servers?q=gam — for the server filter.
  def servers(conn, params) do
    query = params["q"] |> to_string() |> String.slice(0, 100)
    json(conn, %{data: Dissonance.Analytics.Report.search_servers(query)})
  end

  defp date_param(nil), do: {:ok, nil}
  defp date_param(""), do: {:ok, nil}

  defp date_param(value) do
    case Date.from_iso8601(to_string(value)) do
      {:ok, date} -> {:ok, date}
      _ -> :error
    end
  end

  # One entry per connected user. Invisible users are not tracked by presence,
  # so they are not counted here either.
  defp online_users do
    Presence.list_online_users()
    |> Enum.flat_map(fn {user_id, %{metas: metas}} ->
      case metas do
        [meta | _] ->
          [
            %{
              id: user_id,
              display_name: meta[:display_name],
              avatar_url: meta[:avatar_url],
              status: to_string(meta[:status] || "online"),
              in_voice: Enum.any?(metas, &(not is_nil(&1[:voice_channel_id])))
            }
          ]

        _ ->
          []
      end
    end)
  end
end
