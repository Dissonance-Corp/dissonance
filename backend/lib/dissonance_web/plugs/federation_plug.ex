defmodule DissonanceWeb.FederationPlug do
  @moduledoc """
  The federation routes (`/api/federation/…`, docs/federation.md).

    * `plug FederationPlug, :enabled` -- 404 while `FEDERATION` is off: no federation route
      answers, as if it didn't exist.
    * `plug FederationPlug, :signed` -- the request must be signed by an instance this one
      talks to (`Dissonance.Federation.Signature`): its key known or fetched from its card, the
      signature valid and recent, the nonce never seen, and the instance within its limits.
      Sets `conn.assigns.federation_domain`.

  Errors are JSON `{"error": reason}`: 401 for a signature that doesn't hold, 403 for an
  instance this one doesn't talk to, 429 over the limit. The reasons are short and never
  include what was received.
  """

  import Plug.Conn

  alias Dissonance.Federation
  alias Dissonance.Federation.{Inbox, Peers, Signature}

  def init(mode) when mode in [:enabled, :signed], do: mode

  def call(conn, :enabled) do
    if Federation.enabled?(), do: conn, else: refuse(conn, 404, "not_found")
  end

  def call(conn, :signed) do
    headers = Map.new(conn.req_headers)

    # The peer's limit is counted only once the signature holds: anyone could otherwise use it
    # up in a real peer's name. A key that has to be fetched first (an unknown instance, or a
    # new key) is limited per address instead, and why it failed is not said.
    with {:ok, parsed} <- Signature.parse(headers),
         {:ok, domain} <- own_domain(parsed.domain),
         true <- Peers.allowed?(domain) || {:forbidden, :not_allowed},
         {:ok, public_key} <- key(conn, domain, parsed.key_id),
         :ok <-
           Signature.verify(
             parsed,
             conn.method,
             target_uri(conn),
             conn.assigns[:raw_body] || "",
             public_key
           ),
         :ok <- Inbox.claim_nonce(domain, parsed.nonce),
         :ok <- limit(domain) do
      Peers.seen(domain)
      assign(conn, :federation_domain, domain)
    else
      {:forbidden, reason} ->
        refuse(conn, 403, reason)

      {:limited, seconds} ->
        conn |> put_resp_header("retry-after", to_string(seconds)) |> refuse(429, :rate_limited)

      :used ->
        refuse(conn, 401, :replayed)

      {:error, reason} ->
        refuse(conn, 401, reason)
    end
  end

  # The domain in `keyid` is who signs; it must be a well-formed one, and not this instance.
  defp own_domain(domain) do
    case Federation.normalize_domain(domain) do
      {:ok, ^domain} ->
        if domain == Federation.domain(), do: {:forbidden, :self}, else: {:ok, domain}

      _ ->
        {:error, :bad_key_id}
    end
  end

  defp key(conn, domain, key_id) do
    case Peers.remembered_key(domain, key_id) do
      key when is_binary(key) ->
        {:ok, key}

      nil ->
        ip = DissonanceWeb.ClientIP.get(conn)

        with :ok <- limit_fetch(ip) do
          case Peers.public_key(domain, key_id) do
            {:ok, key} -> {:ok, key}
            # The peer row keeps the reason for the team; the caller isn't told.
            {:error, _} -> {:error, :unknown_key}
          end
        end
    end
  end

  defp limit_fetch(ip) do
    case Dissonance.RateLimit.check(:federation_key_fetch, "ip:" <> to_string(ip)) do
      :ok -> :ok
      {:error, seconds} -> {:limited, seconds}
    end
  end

  defp limit(domain) do
    case Dissonance.RateLimit.check(:federation_request, "peer:" <> domain) do
      :ok -> :ok
      {:error, seconds} -> {:limited, seconds}
    end
  end

  # What the signer signed: this instance's public address, never the request's Host header.
  defp target_uri(conn) do
    Federation.base_url() <>
      conn.request_path <> if(conn.query_string != "", do: "?" <> conn.query_string, else: "")
  end

  defp refuse(conn, status, reason) do
    conn
    |> put_resp_content_type("application/json")
    |> send_resp(status, Jason.encode!(%{error: reason}))
    |> halt()
  end
end
