defmodule DissonanceWeb.Throttle do
  @moduledoc """
  Per-user limits (`Dissonance.RateLimit`) at the edge of the API.

  As a plug in a controller:

      plug DissonanceWeb.Throttle, :upload when action in [:create]

  A refused request gets `429` with a `Retry-After` header and
  `{"error": "rate_limited", "retry_after": seconds}` (`"slowmode"` for slow mode).
  On a socket the reply is `{:error, %{reason: "rate_limited", retry_after: seconds}}`.
  """
  import Plug.Conn

  def init(action), do: action

  def call(conn, action) do
    case conn.assigns[:current_user] do
      %{id: user_id} ->
        case Dissonance.RateLimit.check(action, user_id) do
          :ok -> conn
          {:error, seconds} -> conn |> refuse(seconds) |> halt()
        end

      _ ->
        conn
    end
  end

  @doc "The 429 response. `reason` is `\"rate_limited\"` or `\"slowmode\"`."
  def refuse(conn, seconds, reason \\ "rate_limited") do
    conn
    |> put_resp_header("retry-after", Integer.to_string(seconds))
    |> put_status(:too_many_requests)
    |> Phoenix.Controller.json(%{error: reason, retry_after: seconds})
  end

  @doc "The socket reply payload for a refused event."
  def socket_error(seconds, reason \\ "rate_limited"),
    do: {:error, %{reason: reason, retry_after: seconds}}
end
