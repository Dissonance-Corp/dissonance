defmodule DissonanceWeb.CalendarController do
  @moduledoc """
  My calendar (`Dissonance.Calendar`):

    GET    /api/calendar                    — my events (from #{60} days ago on), invites included
    POST   /api/calendar                    — a new event of mine: title, startsAt, description,
                                              invitees (user ids), who get an invite, and
                                              server (a server id): all of it is invited
    GET    /api/calendar/people?q=          — who I can invite (friends, people of my servers)
    GET    /api/calendar/servers            — the servers I can invite whole (I manage them)
    POST   /api/calendar/:id/accept         — I accept an invite; the author is told
    POST   /api/calendar/:id/decline        — "não vou mais" (or I refuse an invite): out of my
                                              calendar, the author is told
    POST   /api/calendar/:id/attend         — back in it after declining
    DELETE /api/calendar/:id                — the author cancels it for everyone
  """

  use DissonanceWeb, :controller

  alias Dissonance.Calendar

  def index(conn, _params) do
    events = Calendar.list_for(conn.assigns.current_user)
    json(conn, %{events: Enum.map(events, &Calendar.serialize/1)})
  end

  def create(conn, params) do
    case Calendar.create_event(conn.assigns.current_user, params) do
      {:ok, event} ->
        conn |> put_status(201) |> json(%{event: Calendar.serialize(event)})

      {:error, :invalid, field} ->
        conn |> put_status(422) |> json(%{error: "invalid", field: field})

      {:error, :not_invitable} ->
        error(conn, 422, "not_invitable")
    end
  end

  def people(conn, params) do
    people = Calendar.invitable_people(conn.assigns.current_user, params["q"] || "")
    json(conn, %{people: people})
  end

  def servers(conn, _params),
    do: json(conn, %{servers: Calendar.invitable_servers(conn.assigns.current_user)})

  def accept(conn, %{"id" => id}),
    do: respond(conn, Calendar.accept(conn.assigns.current_user, id))

  def decline(conn, %{"id" => id}),
    do: respond(conn, Calendar.decline(conn.assigns.current_user, id))

  def attend(conn, %{"id" => id}),
    do: respond(conn, Calendar.attend(conn.assigns.current_user, id))

  def delete(conn, %{"id" => id}) do
    case Calendar.cancel(conn.assigns.current_user, id) do
      {:ok, _} -> send_resp(conn, 204, "")
      error -> respond(conn, error)
    end
  end

  defp respond(conn, {:ok, event}), do: json(conn, %{event: Calendar.serialize(event)})
  defp respond(conn, {:error, :not_found}), do: error(conn, 404, "not_found")
  defp respond(conn, {:error, :forbidden}), do: error(conn, 403, "forbidden")
  defp respond(conn, {:error, :unchanged}), do: error(conn, 409, "unchanged")

  defp error(conn, status, code), do: conn |> put_status(status) |> json(%{error: code})
end
