defmodule DissonanceWeb.ProfileController do
  @moduledoc """
  Public profiles and the opt-in game activity reported by the desktop app.
  """

  use DissonanceWeb, :controller

  alias Dissonance.{Profiles, WowArmory}

  # GET /api/users/:id/profile
  def show(conn, %{"id" => id}) do
    case Profiles.get_profile(conn.assigns.current_user, id) do
      {:ok, profile} -> json(conn, %{data: profile})
      {:error, :not_found} -> conn |> put_status(404) |> json(%{error: "Not found"})
    end
  end

  # GET /api/users/:id/wow-armory?locale=pt-BR&character=<key>
  # O personagem de WoW (Forever) lido do Armory oficial, para o botão "Mais detalhes".
  # `character` (opcional) escolhe um da lista do perfil; sem ele vale o mais recente.
  def wow_armory(conn, %{"id" => id} = params) do
    viewer = conn.assigns.current_user

    with {:ok, character} <- Profiles.wow_character(viewer, id, params["character"]),
         {:ok, data} <- WowArmory.fetch(viewer.id, character, params["locale"]) do
      json(conn, %{data: data})
    else
      {:error, :not_found} -> conn |> put_status(404) |> json(%{error: "Not found"})
      {:error, :rate_limited} -> conn |> put_status(429) |> json(%{error: "Too many requests"})
      {:error, _} -> conn |> put_status(502) |> json(%{error: "Armory unavailable"})
    end
  end

  # POST /api/me/activity  {"game": "Counter-Strike 2", "character": {...}, "characters": [...]}
  # `character` is optional (the World of Warcraft character read by the desktop app);
  # `characters` are the player's other characters the addon saved.
  def activity(conn, %{"game" => game} = params) when is_binary(game) do
    others = if is_list(params["characters"]), do: params["characters"], else: []

    case Profiles.record_activity(conn.assigns.current_user, game, params["character"], others) do
      :ignored -> json(conn, %{data: %{recorded: false}})
      {:ok, _game} -> json(conn, %{data: %{recorded: true}})
      {:error, _reason} -> conn |> put_status(422) |> json(%{error: "Invalid activity"})
    end
  end

  def activity(conn, _params), do: conn |> put_status(422) |> json(%{error: "Invalid activity"})

  # DELETE /api/me/games
  def clear_games(conn, _params) do
    count = Profiles.clear_games(conn.assigns.current_user)
    json(conn, %{data: %{removed: count}})
  end
end
