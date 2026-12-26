defmodule DissonanceWeb.InboxController do
  @moduledoc """
  The inbox (`Dissonance.Inbox`).

    GET    /api/inbox            — a page, newest first (`before`, `limit`, `kinds`), and how
                                   many are unread: `%{items, unread}`
    POST   /api/inbox/read       — `%{ids: [...]}` or `%{all: true}`: marks them read
    DELETE /api/inbox/:id        — removes one
  """

  use DissonanceWeb, :controller

  alias Dissonance.Inbox

  def index(conn, params) do
    user = conn.assigns.current_user
    items = user |> Inbox.list(params) |> Enum.map(&Inbox.serialize/1)
    json(conn, %{items: items, unread: Inbox.unread_count(user)})
  end

  def read(conn, %{"all" => true}) do
    :ok = Inbox.mark_read(conn.assigns.current_user, :all)
    send_resp(conn, 204, "")
  end

  def read(conn, %{"ids" => ids}) when is_list(ids) do
    :ok = Inbox.mark_read(conn.assigns.current_user, Enum.filter(ids, &is_binary/1))
    send_resp(conn, 204, "")
  end

  def read(conn, _params), do: conn |> put_status(422) |> json(%{error: "ids or all required"})

  def delete(conn, %{"id" => id}) do
    case Inbox.remove(conn.assigns.current_user, id) do
      :ok -> send_resp(conn, 204, "")
      {:error, :not_found} -> conn |> put_status(404) |> json(%{error: "item not found"})
    end
  end
end
