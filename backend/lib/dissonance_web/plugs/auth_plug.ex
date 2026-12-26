defmodule DissonanceWeb.AuthPlug do
  @moduledoc """
  Reads the session cookie and loads the current user into `conn.assigns.current_user`.

  Place this plug in any pipeline that needs to know the current user.
  It does NOT halt unauthenticated requests — use `RequireAuthPlug` for that.
  """

  import Plug.Conn
  alias Dissonance.Accounts

  @behaviour Plug

  @impl Plug
  def init(opts), do: opts

  @impl Plug
  def call(conn, _opts) do
    case resolve_token(conn) do
      {:ok, token, user} ->
        conn
        |> assign(:auth_token, token)
        |> assign(:current_user, user)

      :error ->
        assign(conn, :current_user, nil)
    end
  end

  # Session cookie (web frontend) or `Authorization: Bearer <token>` (native
  # desktop client). Both carry the same opaque session token.
  # A guest of another instance (docs/federation.md 7.4) never signs in through a cookie: their
  # session is only accepted in the `Authorization` header.
  # A page of another site (another instance's web app, docs/federation.md 7.4) is signed in by
  # its `Authorization` header only, never by this instance's cookie.
  defp resolve_token(conn) do
    cookie = if DissonanceWeb.OriginCheck.foreign?(conn), do: nil, else: get_session(conn, :token)

    case cookie do
      token when is_binary(token) -> token |> verify() |> no_guest()
      _ -> bearer_token(conn)
    end
  end

  defp no_guest({:ok, _token, user} = ok),
    do: if(Dissonance.Accounts.User.guest?(user), do: :error, else: ok)

  defp no_guest(other), do: other

  defp bearer_token(conn) do
    case get_req_header(conn, "authorization") do
      ["Bearer " <> token] when is_binary(token) and token != "" -> verify(String.trim(token))
      _ -> :error
    end
  end

  defp verify(token) do
    case Accounts.get_user_by_session_token(token) do
      {:ok, user} -> {:ok, token, user}
      _ -> :error
    end
  end
end
