defmodule DissonanceWeb.SelfhostController do
  @moduledoc """
  The outside checks of `./dissonance` (docs/setup-wizard.md, decision 4), for someone setting
  up an instance who agreed to ask this one: public, no session, limited per IP, and 404 with
  `SELFHOST_CHECKS=off`. Nothing about the caller is kept beyond the rate limit's counter.
  """

  use DissonanceWeb, :controller

  alias Dissonance.SelfhostCheck

  plug :enabled

  # GET /api/selfhost/ip: the address the request came from.
  def ip(conn, _params) do
    with :ok <- limit(conn) do
      json(conn, %{ip: DissonanceWeb.ClientIP.get(conn)})
    end
  end

  # POST /api/selfhost/reach {domain}: whether that domain, which must point at the caller,
  # answers HTTPS on 443 and LiveKit on 7881.
  def reach(conn, params) do
    with :ok <- limit(conn) do
      case SelfhostCheck.reach(params["domain"], DissonanceWeb.ClientIP.get(conn), opts()) do
        {:ok, result} -> json(conn, result)
        {:error, reason} -> conn |> put_status(422) |> json(%{error: reason})
      end
    end
  end

  defp enabled(conn, _) do
    if SelfhostCheck.enabled?(),
      do: conn,
      else: conn |> put_status(404) |> json(%{error: "not_found"}) |> halt()
  end

  defp limit(conn) do
    case Dissonance.RateLimit.check(:selfhost_check, "ip:" <> DissonanceWeb.ClientIP.get(conn)) do
      :ok ->
        :ok

      {:error, seconds} ->
        conn
        |> put_resp_header("retry-after", to_string(seconds))
        |> put_status(429)
        |> json(%{error: "rate_limited"})
    end
  end

  # Tests point the checks at their own ports.
  defp opts, do: Application.get_env(:dissonance, :selfhost_check_opts, [])
end
