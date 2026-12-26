defmodule DissonanceWeb.ReleaseTokenPlug do
  @moduledoc """
  Lets the release workflow publish desktop builds: the request must carry
  `X-Release-Token` equal to `DESKTOP_RELEASE_TOKEN`, or come from the signed-in
  platform owner or an admin (with two-factor on). With no token configured only they can
  publish.

  A header of its own, not `Authorization`: `AuthPlug` reads bearer session
  tokens there.
  """
  import Plug.Conn
  import Phoenix.Controller, only: [json: 2]

  @behaviour Plug

  @impl Plug
  def init(opts), do: opts

  @impl Plug
  def call(conn, _opts) do
    cond do
      Dissonance.Accounts.PlatformRole.admin_now?(conn.assigns[:current_user]) -> conn
      token_ok?(conn) -> conn
      true -> conn |> put_status(:forbidden) |> json(%{error: "forbidden"}) |> halt()
    end
  end

  defp token_ok?(conn) do
    expected = System.get_env("DESKTOP_RELEASE_TOKEN")

    case get_req_header(conn, "x-release-token") do
      [given] when is_binary(expected) and expected != "" and byte_size(given) > 0 ->
        Plug.Crypto.secure_compare(given, expected)

      _ ->
        false
    end
  end
end
