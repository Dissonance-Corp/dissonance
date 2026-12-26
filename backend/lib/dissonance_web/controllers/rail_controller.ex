defmodule DissonanceWeb.RailController do
  @moduledoc """
  The person's server rail: order and folders (`Dissonance.Rail`).

    GET /api/rail — `{items: [...]}`, merged with the servers they are in now
    PUT /api/rail — `{items: [...]}` replaces it; answers with the merged rail
  """

  use DissonanceWeb, :controller

  alias Dissonance.Rail

  def show(conn, _params) do
    json(conn, %{items: Rail.get(conn.assigns.current_user)})
  end

  def update(conn, %{"items" => items}) do
    case Rail.put(conn.assigns.current_user, items) do
      {:ok, merged} -> json(conn, %{items: merged})
      {:error, :invalid} -> invalid(conn)
    end
  end

  def update(conn, _params), do: invalid(conn)

  defp invalid(conn) do
    conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid rail"})
  end
end
