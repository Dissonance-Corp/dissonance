defmodule DissonanceWeb.BlockController do
  @moduledoc """
  Blocking (rules in `Dissonance.Blocks`):

    GET    /api/me/blocks          [{userId, displayName, username, avatarUrl, blockedAt}]
    POST   /api/users/:id/block    block (ends the friendship or request)
    DELETE /api/users/:id/block    unblock

  The blocker's other devices hear `blocks_changed` on their user topic; when a friendship
  or request ended, both people hear the usual `friend_removed` / `friend_request_declined`.
  """
  use DissonanceWeb, :controller

  alias Dissonance.Blocks
  alias Dissonance.Friendships.Friendship

  def index(conn, _params) do
    data =
      Blocks.list(conn.assigns.current_user)
      |> Enum.map(fn %{user: u, blocked_at: at} ->
        %{
          userId: u.id,
          displayName: u.display_name,
          username: u.username,
          avatarUrl: u.avatar_url,
          blockedAt: at
        }
      end)

    json(conn, %{data: data})
  end

  def create(conn, %{"id" => id}) do
    me = conn.assigns.current_user

    with {:ok, _} <- Ecto.UUID.cast(id),
         {:ok, ended} <- Blocks.block(me, id) do
      tell_friendship_ended(ended)

      DissonanceWeb.Endpoint.broadcast("user:#{me.id}", "blocks_changed", %{
        userId: id,
        blocked: true
      })

      json(conn, %{data: %{userId: id, blocked: true}})
    else
      {:error, :self} ->
        conn |> put_status(:unprocessable_entity) |> json(%{error: "you cannot block yourself"})

      _ ->
        conn |> put_status(:not_found) |> json(%{error: "User not found"})
    end
  end

  def delete(conn, %{"id" => id}) do
    me = conn.assigns.current_user

    case Ecto.UUID.cast(id) do
      {:ok, _} ->
        Blocks.unblock(me, id)

        DissonanceWeb.Endpoint.broadcast("user:#{me.id}", "blocks_changed", %{
          userId: id,
          blocked: false
        })

        json(conn, %{data: %{userId: id, blocked: false}})

      :error ->
        conn |> put_status(:not_found) |> json(%{error: "User not found"})
    end
  end

  # The same events the friends screens already handle.
  defp tell_friendship_ended(%Friendship{status: status} = f) do
    event = if status == "accepted", do: "friend_removed", else: "friend_request_declined"

    for user_id <- [f.requester_id, f.addressee_id] do
      DissonanceWeb.Endpoint.broadcast("user:#{user_id}", event, %{id: f.id})
    end
  end

  defp tell_friendship_ended(_), do: :ok
end
