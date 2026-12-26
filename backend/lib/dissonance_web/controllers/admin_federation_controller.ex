defmodule DissonanceWeb.AdminFederationController do
  @moduledoc """
  The team's side of federation (docs/federation.md section 5): this instance's mode, domain and
  key, and the peers (add, block, pause, trust a changed key, remove). The owner and admins only.
  Every change goes into the admin log.

  The mode itself is `FEDERATION` in the environment, not a setting here: turning federation on
  is a decision about the whole installation.
  """

  use DissonanceWeb, :controller

  alias Dissonance.Accounts
  alias Dissonance.Federation
  alias Dissonance.Federation.{Client, Keys, Outbox, Peers}

  # GET /api/admin/federation
  def show(conn, _params) do
    pending = if Federation.enabled?(), do: Outbox.pending_counts(), else: %{}

    json(conn, %{
      mode: Federation.mode(),
      domain: Federation.domain(),
      key: if(Federation.enabled?(), do: key_view()),
      peers: Enum.map(Peers.list(), &peer_view(&1, pending))
    })
  end

  # POST /api/admin/federation/peers {domain, fingerprint?}
  def add_peer(conn, %{"domain" => domain} = params) do
    with :ok <- enabled(),
         {:ok, peer} <- Peers.add(domain, params["fingerprint"], conn.assigns.current_user) do
      log(conn, "federation.peer_add", peer, %{fingerprint: peer.pinned_fingerprint})
      conn |> put_status(:created) |> json(%{peer: peer_view(peer, Outbox.pending_counts())})
    else
      {:error, :off} -> error(conn, 409, "federation_off")
      {:error, :invalid_domain} -> error(conn, 422, "invalid_domain")
      {:error, :self} -> error(conn, 422, "self")
      {:error, %Ecto.Changeset{}} -> error(conn, 422, "invalid")
    end
  end

  def add_peer(conn, _params), do: error(conn, 422, "invalid_domain")

  # PATCH /api/admin/federation/peers/:domain {status} or {trustNewKey: true}
  def update_peer(conn, %{"domain" => domain} = params) do
    with %{} = peer <- Peers.get(domain) || {:error, :not_found} do
      cond do
        params["trustNewKey"] == true ->
          result = Peers.trust_new_key(peer)
          log(conn, "federation.peer_trust_key", peer, %{})

          case result do
            {:ok, peer} ->
              json(conn, %{peer: peer_view(peer, Outbox.pending_counts())})

            # Trusted, but the card couldn't be read now: shown with its error.
            {:error, _} ->
              json(conn, %{peer: peer_view(Peers.get(domain), Outbox.pending_counts())})
          end

        params["status"] in ["allowed", "blocked", "paused"] ->
          {:ok, updated} = Peers.set_status(peer, params["status"])
          log(conn, "federation.peer_" <> params["status"], updated, %{from: peer.status})
          json(conn, %{peer: peer_view(updated, Outbox.pending_counts())})

        true ->
          error(conn, 422, "invalid")
      end
    else
      {:error, :not_found} -> error(conn, 404, "not_found")
    end
  end

  # POST /api/admin/federation/peers/:domain/ping
  # Tests the connection both ways at once: this instance signs a request, and the peer only
  # accepts it after checking the signature with the key it remembers of this one. Not
  # queued: the answer, or why there is none, comes back now.
  def ping_peer(conn, %{"domain" => domain}) do
    with :ok <- enabled(),
         %{} <- Peers.get(domain) || {:error, :not_found} do
      item = %{id: Ecto.UUID.generate(), kind: "ping", body: %{}, at: DateTime.utc_now()}

      result =
        case Client.request(domain, "POST", "/api/federation/v1/inbox", item) do
          {:ok, status, _} when status in 200..299 ->
            %{ok: true, status: status}

          {:ok, status, body} ->
            %{ok: false, status: status, error: is_map(body) && body["error"]}

          {:error, reason} ->
            %{ok: false, error: inspect(reason)}
        end

      json(conn, result)
    else
      {:error, :off} -> error(conn, 409, "federation_off")
      {:error, :not_found} -> error(conn, 404, "not_found")
    end
  end

  # DELETE /api/admin/federation/peers/:domain
  def delete_peer(conn, %{"domain" => domain}) do
    case Peers.get(domain) do
      nil ->
        error(conn, 404, "not_found")

      peer ->
        {:ok, _} = Peers.delete(peer)
        log(conn, "federation.peer_remove", peer, %{status: peer.status})
        send_resp(conn, :no_content, "")
    end
  end

  # POST /api/admin/federation/key/rotate
  def rotate_key(conn, _params) do
    with :ok <- enabled(), {:ok, key} <- Keys.rotate() do
      Accounts.log_admin_action(conn.assigns.current_user, "federation.key_rotate", nil, nil, %{
        key: key.key_id,
        ip: DissonanceWeb.ClientIP.get(conn)
      })

      json(conn, %{key: key_view()})
    else
      {:error, :off} -> error(conn, 409, "federation_off")
    end
  end

  defp enabled, do: if(Federation.enabled?(), do: :ok, else: {:error, :off})

  defp key_view do
    key = Keys.current()
    %{id: key.key_id, fingerprint: Keys.fingerprint(key.public_key), createdAt: key.inserted_at}
  end

  defp peer_view(peer, pending) do
    %{
      domain: peer.domain,
      status: peer.status,
      pausedReason: peer.paused_reason,
      name: peer.card && peer.card["name"],
      software: peer.card && peer.card["software"],
      fingerprints:
        Enum.flat_map(peer.keys, fn %{"publicKey" => encoded} ->
          case Base.url_decode64(encoded, padding: false) do
            {:ok, key} -> [Keys.fingerprint(key)]
            _ -> []
          end
        end),
      pinnedFingerprint: peer.pinned_fingerprint,
      lastSeenAt: peer.last_seen_at,
      cardFetchedAt: peer.card_fetched_at,
      unreachableSince: peer.unreachable_since,
      lastError: peer.last_error,
      pending: Map.get(pending, peer.domain, 0),
      addedAt: peer.inserted_at
    }
  end

  defp log(conn, action, peer, metadata) do
    metadata =
      metadata |> Map.put(:domain, peer.domain) |> Map.put(:ip, DissonanceWeb.ClientIP.get(conn))

    Accounts.log_admin_action(
      conn.assigns.current_user,
      action,
      "federation_peer",
      peer.id,
      metadata
    )
  end

  defp error(conn, status, reason), do: conn |> put_status(status) |> json(%{error: reason})
end
