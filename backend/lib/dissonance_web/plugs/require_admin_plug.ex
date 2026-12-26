defmodule DissonanceWeb.RequireAdminPlug do
  @moduledoc """
  Halts the connection with 403 unless the current user is high enough on the platform
  ladder (`Dissonance.Accounts.PlatformRole`):

    * `plug RequireAdminPlug` / `plug RequireAdminPlug, :admin` – the owner or an admin;
    * `plug RequireAdminPlug, :team` – also staff (the panel's read-only side).

  Both need two-factor sign-in on (`PlatformRole.effective/1`, R9).

  Must be used after `AuthPlug` and `RequireAuthPlug` in the pipeline.
  """

  import Plug.Conn
  import Phoenix.Controller, only: [json: 2]

  alias Dissonance.Accounts.PlatformRole

  @behaviour Plug

  @impl Plug
  def init(:team), do: :team
  def init(_), do: :admin

  @impl Plug
  def call(conn, level) do
    role = PlatformRole.effective(conn.assigns[:current_user])

    allowed? =
      case level do
        :team -> PlatformRole.team?(role)
        :admin -> PlatformRole.admin?(role)
      end

    if allowed? do
      conn
    else
      conn
      |> put_status(:forbidden)
      |> json(%{error: "forbidden"})
      |> halt()
    end
  end
end
