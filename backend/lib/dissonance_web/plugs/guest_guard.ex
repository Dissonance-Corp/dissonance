defmodule DissonanceWeb.GuestGuard do
  @moduledoc """
  What a guest from another instance may not do on this one (docs/federation.md section 7.2).
  Runs after `RequireAuthPlug`; this instance's own accounts pass untouched.

  A guest has no friends, direct messages, encryption devices, two-factor or sessions screen
  here: those belong to their home instance, and the API answers `403 {"error": "guest"}`.
  They don't create servers. Their profile follows their home account, so `PATCH /api/me`
  only takes `status` (online, away, do not disturb, invisible) from them.
  """

  import Plug.Conn

  alias Dissonance.Accounts.User

  def init(opts), do: opts

  def call(%Plug.Conn{assigns: %{current_user: %User{} = user}} = conn, _opts) do
    if User.guest?(user) and refused?(conn.method, conn.path_info, conn.params),
      do:
        conn
        |> put_resp_content_type("application/json")
        |> send_resp(403, ~s({"error":"guest"}))
        |> halt(),
      else: conn
  end

  def call(conn, _opts), do: conn

  @home_only ~w(friends dm dm-calls e2ee federation)

  @doc false
  def refused?(_method, ["api", area | _], _params) when area in @home_only, do: true

  def refused?(_method, ["api", "me", area | _], _params)
      when area in ~w(2fa sessions push-token),
      do: true

  def refused?("POST", ["api", "servers"], _params), do: true

  def refused?("PATCH", ["api", "me"], params),
    do: params |> Map.drop(["status"]) |> map_size() > 0

  def refused?(_method, _path, _params), do: false
end
