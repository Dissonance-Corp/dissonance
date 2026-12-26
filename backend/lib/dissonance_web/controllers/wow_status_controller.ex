defmodule DissonanceWeb.WowStatusController do
  use DissonanceWeb, :controller

  alias Dissonance.WowForeverStatus

  # GET /api/wow/forever-status
  def show(conn, _params) do
    case WowForeverStatus.fetch() do
      {:ok, data} -> json(conn, %{data: data})
      {:error, _} -> conn |> put_status(502) |> json(%{error: "Status unavailable"})
    end
  end
end
