defmodule DissonanceWeb.ThreadController do
  @moduledoc """
  Threads (rules in `Dissonance.Threads`):

    POST   /api/channels/:channel_id/messages/:message_id/thread   {name?}  start one
    GET    /api/channels/:channel_id/threads                       the channel's threads
    GET    /api/threads/:id                                        one, with `following`
    PATCH  /api/threads/:id                                        {name?, archived?}
    DELETE /api/threads/:id
    PUT    /api/threads/:id/follow   /   DELETE /api/threads/:id/follow

  A thread is a channel: its messages go through the usual channel routes and topic
  (`/api/channels/<thread id>/messages`, `channel:<thread id>`).
  """
  use DissonanceWeb, :controller

  alias Dissonance.{Channels, Servers, Threads}

  def create(conn, %{"channel_id" => channel_id, "message_id" => message_id} = params) do
    user = conn.assigns.current_user

    with {:ok, _} <- Ecto.UUID.cast(channel_id),
         %{} = channel <- Channels.get_channel_with_server(channel_id),
         true <- Servers.member?(channel.server, user),
         {:ok, thread} <- Threads.create(user, message_id, params["name"]),
         true <- thread.parent_channel_id == channel.id do
      conn |> put_status(:created) |> json(%{data: with_following(thread, user)})
    else
      {:error, :exists} ->
        error(conn, :conflict, "this message already has a thread")

      {:error, :not_text} ->
        error(conn, :unprocessable_entity, "threads only start in text channels")

      {:error, {:timed_out, until}} ->
        timed_out(conn, until)

      {:error, :forbidden} ->
        error(conn, :forbidden, "insufficient permissions")

      {:error, %Ecto.Changeset{}} ->
        error(conn, :unprocessable_entity, "invalid name")

      false ->
        error(conn, :forbidden, "not a member")

      _ ->
        error(conn, :not_found, "not found")
    end
  end

  def index(conn, %{"channel_id" => channel_id}) do
    with {:ok, _} <- Ecto.UUID.cast(channel_id),
         %{} = channel <- Channels.get_channel_with_server(channel_id),
         true <- Servers.member?(channel.server, conn.assigns.current_user) do
      json(conn, %{data: Threads.list(channel.id)})
    else
      false -> error(conn, :forbidden, "not a member")
      _ -> error(conn, :not_found, "not found")
    end
  end

  def show(conn, %{"id" => id}) do
    user = conn.assigns.current_user

    with %{} = thread <- Threads.get(id),
         true <- Servers.member?(thread.server, user) do
      json(conn, %{data: with_following(thread, user)})
    else
      _ -> error(conn, :not_found, "not found")
    end
  end

  def update(conn, %{"id" => id} = params) do
    user = conn.assigns.current_user

    with %{} = thread <- Threads.get(id),
         true <- Servers.member?(thread.server, user),
         {:ok, updated} <- Threads.update(user, thread, params) do
      json(conn, %{data: with_following(updated, user)})
    else
      {:error, :forbidden} -> error(conn, :forbidden, "insufficient permissions")
      {:error, {:timed_out, until}} -> timed_out(conn, until)
      {:error, %Ecto.Changeset{}} -> error(conn, :unprocessable_entity, "invalid name")
      _ -> error(conn, :not_found, "not found")
    end
  end

  def delete(conn, %{"id" => id}) do
    user = conn.assigns.current_user

    with %{} = thread <- Threads.get(id),
         true <- Servers.member?(thread.server, user),
         :ok <- Threads.delete(user, thread) do
      send_resp(conn, :no_content, "")
    else
      {:error, :forbidden} -> error(conn, :forbidden, "insufficient permissions")
      _ -> error(conn, :not_found, "not found")
    end
  end

  def follow(conn, %{"id" => id}), do: set_following(conn, id, true)
  def unfollow(conn, %{"id" => id}), do: set_following(conn, id, false)

  defp set_following(conn, id, followed) do
    user = conn.assigns.current_user

    with %{} = thread <- Threads.get(id),
         :ok <- Threads.set_following(user, thread, followed) do
      json(conn, %{data: with_following(thread, user)})
    else
      _ -> error(conn, :not_found, "not found")
    end
  end

  defp with_following(thread, user),
    do: Map.put(Threads.summary(thread), :following, Threads.following?(thread.id, user.id))

  defp error(conn, status, message), do: conn |> put_status(status) |> json(%{error: message})

  # The same answer as for a message (MessagesController).
  defp timed_out(conn, until),
    do: conn |> put_status(:forbidden) |> json(%{error: "timed_out", until: until})
end
