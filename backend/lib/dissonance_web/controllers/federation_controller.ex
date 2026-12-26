defmodule DissonanceWeb.FederationController do
  @moduledoc """
  Routes other instances call (docs/federation.md): the public card, and the inbox where their
  outboxes deliver. Every route answers 404 while federation is off (`FederationPlug`).
  """

  use DissonanceWeb, :controller

  alias Dissonance.Federation
  alias Dissonance.Federation.Inbox

  # GET /api/federation/instance (no signature: it is how another instance learns the keys)
  def instance(conn, _params), do: json(conn, Federation.card())

  # GET /api/federation/v1/users/:username (signed): one of this instance's people, by exact
  # username, who takes requests from other instances; else 404.
  def user(conn, %{"username" => username}) do
    case Dissonance.Federation.Friends.lookup_local(username) do
      nil -> conn |> put_status(:not_found) |> json(%{error: :not_found})
      person -> json(conn, person)
    end
  end

  # POST /api/federation/v1/presence {people: [{id, status, game}], full} (signed): how the
  # peer's people with friends here are (Dissonance.Federation.Presence).
  def presence(conn, params) do
    case Dissonance.Federation.Presence.receive_status(conn.assigns.federation_domain, params) do
      :ok -> send_resp(conn, :no_content, "")
      {:error, _} -> conn |> put_status(:unprocessable_entity) |> json(%{error: :invalid})
    end
  end

  # POST /api/federation/v1/notify {person, kind, server, serverId, channelId} (signed): one of
  # our people was mentioned on the peer (Dissonance.Federation.Notify).
  def notify(conn, params) do
    case Dissonance.Federation.Notify.handle(conn.assigns.federation_domain, params) do
      :ok -> send_resp(conn, :no_content, "")
      {:error, :rate_limited} -> conn |> put_status(429) |> json(%{error: :rate_limited})
      {:error, _} -> conn |> put_status(:unprocessable_entity) |> json(%{error: :invalid})
    end
  end

  # POST /api/federation/v1/reports {report, person, messageId, reason, messages} (signed): the
  # peer's team passed on a report about one of our people (Dissonance.Federation.Reports).
  def reports(conn, params) do
    case Dissonance.Federation.Reports.receive_report(conn.assigns.federation_domain, params) do
      {:ok, report} -> conn |> put_status(:created) |> json(%{report: report.id})
      {:error, :rate_limited} -> conn |> put_status(429) |> json(%{error: :rate_limited})
      {:error, :not_found} -> conn |> put_status(:not_found) |> json(%{error: :not_found})
      {:error, _} -> conn |> put_status(:unprocessable_entity) |> json(%{error: :invalid})
    end
  end

  # POST /api/federation/v1/inbox (signed)
  def inbox(conn, params) do
    item = Map.take(params, ["id", "kind", "body", "at"])

    case Inbox.receive_item(conn.assigns.federation_domain, item) do
      result when result in [:ok, :duplicate] ->
        json(conn, %{ok: true, duplicate: result == :duplicate})

      {:error, reason} ->
        conn |> put_status(:unprocessable_entity) |> json(%{error: reason})
    end
  end
end
