defmodule Dissonance.Federation.Peers do
  @moduledoc """
  The other instances this one knows, and the keys it remembers for each
  (docs/federation.md section 5).

  * **Who may talk.** `allowed?/1` follows the mode: in `:allowlist` only the peers the team
    added; in `:open` any instance except the blocked and paused ones. A blocked or paused peer
    is refused in every mode.
  * **Remembered keys.** The first time an instance meets a peer, it reads the peer's card over
    HTTPS and remembers its keys (or checks them against the fingerprint the team pasted when
    adding it). After that a new key is accepted only if a remembered one signed it
    (`Keys.rotation_message/2`). A key that changes any other way pauses the peer
    (`paused_reason: "key_changed"`) until the team says to trust the new one: it is either a
    reinstall or an attack, and a person has to say which.
  """

  import Ecto.Query
  require Logger

  alias Dissonance.Repo
  alias Dissonance.Federation
  alias Dissonance.Federation.{Http, Keys, Peer}

  # A peer's card is read again at most this often when an unknown key shows up: short, so a
  # peer's new key is learned within seconds, and still a limit on what unknown key ids cost.
  @refetch_seconds 10

  def list, do: Repo.all(from p in Peer, order_by: [asc: p.domain])

  def get(domain), do: Repo.get_by(Peer, domain: domain)

  @doc "Whether this instance talks to `domain` now (mode, status)."
  def allowed?(domain) do
    case {Federation.mode(), get(domain)} do
      {:off, _} -> false
      {_, %Peer{status: status}} when status in ["blocked", "paused"] -> false
      {:allowlist, %Peer{status: "allowed"}} -> true
      {:allowlist, _} -> false
      {:open, _} -> domain != Federation.domain()
    end
  end

  @doc "Whether the team blocked `domain`."
  def blocked?(domain), do: match?(%Peer{status: "blocked"}, get(domain))

  @doc """
  The team adds a peer (`allowed`), optionally with the fingerprint of its key, and its card is
  read at once. A peer that was there (seen, paused, blocked) becomes allowed.
  """
  def add(domain, fingerprint, actor) do
    with {:ok, domain} <- Federation.normalize_domain(domain),
         true <- domain != Federation.domain() || {:error, :self} do
      peer = get(domain) || %Peer{domain: domain}
      pin = Keys.normalize_fingerprint(fingerprint)

      # A pin the remembered keys don't match: they are forgotten, and the card read again
      # must show the pinned key.
      keys = if pin && not Enum.any?(peer.keys || [], &pinned?(&1, pin)), do: [], else: peer.keys

      peer
      |> Peer.changeset(%{
        keys: keys || [],
        status: "allowed",
        paused_reason: nil,
        pinned_fingerprint: pin,
        added_by_id: actor && actor.id
      })
      |> Repo.insert_or_update()
      |> case do
        {:ok, peer} ->
          # Reachability is not required to add it; the result is shown to the team.
          _ = refresh(peer)
          {:ok, get(domain)}

        error ->
          error
      end
    else
      :error -> {:error, :invalid_domain}
      {:error, _} = error -> error
    end
  end

  @doc "`allowed`, `blocked` or `paused`, set by the team."
  def set_status(%Peer{} = peer, status) when status in ["allowed", "blocked", "paused"] do
    forget_web_origins()

    with {:ok, peer} <-
           peer |> Peer.changeset(%{status: status, paused_reason: nil}) |> Repo.update() do
      if status != "allowed", do: end_guest_sessions(peer.domain)
      {:ok, peer}
    end
  end

  # A peer this instance stops talking to: its people's guest sessions here end now.
  defp end_guest_sessions(domain), do: Dissonance.Accounts.delete_guest_sessions(domain)

  @doc """
  The team trusts a peer's new key after it changed without a signature (a reinstall): the
  remembered keys are forgotten and the card is read again.
  """
  def trust_new_key(%Peer{} = peer) do
    status =
      if peer.status == "paused" and peer.paused_reason == "key_changed",
        do: restored_status(),
        else: peer.status

    {:ok, peer} =
      peer
      |> Peer.changeset(%{keys: [], status: status, paused_reason: nil, pinned_fingerprint: nil})
      |> Repo.update()

    case refresh(peer) do
      {:ok, peer} -> {:ok, peer}
      {:error, reason} -> {:error, reason}
    end
  end

  defp restored_status, do: if(Federation.mode() == :allowlist, do: "allowed", else: "seen")

  def delete(%Peer{} = peer) do
    forget_web_origins()

    with {:ok, peer} <- Repo.delete(peer) do
      end_guest_sessions(peer.domain)
      {:ok, peer}
    end
  end

  @doc "The remembered public key `key_id` of `domain`, without reading its card. nil if unknown."
  def remembered_key(domain, key_id) do
    case get(domain) do
      %Peer{} = peer -> remembered(peer, key_id)
      nil -> nil
    end
  end

  @doc """
  The public key `key_id` of `domain`, for checking a request it signed. Reads the peer's card
  when the key is unknown (at most every #{@refetch_seconds} seconds), under the rules in the moduledoc.
  `{:ok, public_key}` or `{:error, reason}`.
  """
  def public_key(domain, key_id) do
    peer = get(domain)

    case peer && remembered(peer, key_id) do
      key when is_binary(key) ->
        {:ok, key}

      _ ->
        peer = peer || seen!(domain)

        if recently_fetched?(peer) do
          {:error, :unknown_key}
        else
          with {:ok, peer} <- refresh(peer),
               key when is_binary(key) <- remembered(peer, key_id) do
            {:ok, key}
          else
            {:error, _} = error -> error
            _ -> {:error, :unknown_key}
          end
        end
    end
  end

  @doc "Reads again the cards of the peers this instance talks to that are older than an hour."
  def refresh_stale(now \\ DateTime.utc_now()) do
    before = DateTime.add(now, -3600)

    # Instances that came by themselves (open mode) and never got a signed request through
    # are forgotten after a day, and not read again meanwhile.
    from(p in Peer,
      where:
        p.status == "seen" and is_nil(p.last_seen_at) and
          p.inserted_at < ^DateTime.add(now, -86_400)
    )
    |> Repo.delete_all()

    list()
    |> Enum.filter(
      &(allowed?(&1.domain) and not (&1.status == "seen" and is_nil(&1.last_seen_at)) and
          (is_nil(&1.card_fetched_at) or DateTime.compare(&1.card_fetched_at, before) == :lt))
    )
    |> Task.async_stream(&refresh/1, max_concurrency: 4, timeout: :infinity)
    |> Stream.run()
  end

  @doc """
  The web app origins of the instances this one talks to (from their cards): pages there may
  call this instance with a guest session's token (`DissonanceWeb.OriginCheck`). Kept for 30
  seconds; empty while federation is off.
  """
  def web_origins do
    if Federation.enabled?() do
      now = System.monotonic_time(:second)

      case :persistent_term.get({__MODULE__, :web_origins}, nil) do
        {at, origins} when now - at < 30 ->
          origins

        _ ->
          origins =
            list()
            |> Enum.filter(&allowed?(&1.domain))
            |> Enum.map(&(&1.card && &1.card["web"]))
            |> Enum.filter(
              &(is_binary(&1) and Regex.match?(~r{\Ahttps?://[a-z0-9.-]+(:\d+)?\z}, &1))
            )
            |> Enum.uniq()

          :persistent_term.put({__MODULE__, :web_origins}, {now, origins})
          origins
      end
    else
      []
    end
  end

  @doc """
  Where `domain`'s web app runs: the `web` of its card when it is a valid origin, else its own
  address. The web app sends people there to be a guest (docs/federation.md 7.4).
  """
  def web_of(domain) do
    web = (peer = get(domain)) && peer.card && peer.card["web"]

    if is_binary(web) and Regex.match?(~r{\Ahttps?://[a-z0-9.-]+(:\d+)?\z}, web) and
         (String.starts_with?(web, "https://") or Federation.insecure_http?()),
       do: web,
       else: Federation.url_of(domain)
  end

  @doc """
  The domain of the instance `name` stands for: `name` itself, or the peer whose web app runs
  at that host (an invite link carries the web app's host, which may differ from the domain,
  as `www.` does). nil when it is neither.
  """
  def resolve(name) do
    with {:ok, domain} <- Federation.normalize_domain(name) do
      cond do
        get(domain) -> domain
        peer = Enum.find(list(), &(web_host(&1) == domain)) -> peer.domain
        true -> domain
      end
    else
      _ -> nil
    end
  end

  defp web_host(%Peer{card: %{"web" => web}}) when is_binary(web) do
    case URI.parse(web) do
      %URI{host: host, port: port, scheme: scheme} when is_binary(host) ->
        host = String.replace_prefix(String.downcase(host), "www.", "")
        if port in [nil, URI.default_port(scheme)], do: host, else: "#{host}:#{port}"

      _ ->
        nil
    end
  end

  defp web_host(_), do: nil

  @doc "Forgets the cached web origins (after the peers change)."
  def forget_web_origins, do: :persistent_term.erase({__MODULE__, :web_origins})

  @doc "Notes that a request from `domain` was accepted."
  def seen(domain) do
    from(p in Peer, where: p.domain == ^domain)
    |> Repo.update_all(set: [last_seen_at: now(), unreachable_since: nil])
  end

  @doc "Notes that `domain` could not be reached (the outbox gives up after seven days)."
  def unreachable(domain, error) do
    from(p in Peer, where: p.domain == ^domain and is_nil(p.unreachable_since))
    |> Repo.update_all(set: [unreachable_since: now()])

    from(p in Peer, where: p.domain == ^domain) |> Repo.update_all(set: [last_error: error])
  end

  @doc """
  Reads `peer`'s card and updates what is remembered of it. `{:ok, peer}`, or `{:error, reason}`
  with the reason kept on the peer for the team.
  """
  def refresh(%Peer{} = peer) do
    result =
      with {:ok, card} <- fetch_card(peer.domain),
           {:ok, keys} <- card_keys(card, peer.domain),
           {:ok, remembered} <- accept_keys(peer, keys) do
        {:ok, card, remembered}
      end

    case result do
      {:ok, card, remembered} ->
        forget_web_origins()

        peer
        |> Peer.changeset(%{
          card: card,
          keys: remembered,
          card_fetched_at: now(),
          last_error: nil
        })
        |> Repo.update()

      {:error, :key_changed} ->
        Logger.warning(
          "[Federation] #{peer.domain} changed its key without a signature: paused until the team trusts it"
        )

        peer
        |> Peer.changeset(%{
          status: "paused",
          paused_reason: "key_changed",
          card_fetched_at: now(),
          last_error: "key_changed"
        })
        |> Repo.update!()

        end_guest_sessions(peer.domain)
        {:error, :key_changed}

      {:error, reason} ->
        peer
        |> Peer.changeset(%{card_fetched_at: now(), last_error: to_string(reason)})
        |> Repo.update!()

        {:error, reason}
    end
  end

  @doc "A peer's card: `{:ok, map}` or `{:error, reason}`."
  def fetch_card(domain) do
    case Http.request("GET", Federation.url_of(domain) <> "/api/federation/instance", []) do
      {:ok, 200, _headers, body} ->
        with {:ok, %{"protocol" => "dissonance-federation", "domain" => ^domain} = card} <-
               Jason.decode(body),
             true <-
               Enum.any?(List.wrap(card["versions"]), &(&1 in Federation.versions())) ||
                 {:error, :no_common_version} do
          {:ok,
           Map.take(card, [
             "protocol",
             "versions",
             "domain",
             "name",
             "web",
             "keys",
             "accepts",
             "software"
           ])}
        else
          {:error, :no_common_version} = error -> error
          _ -> {:error, :bad_card}
        end

      {:ok, 404, _, _} ->
        {:error, :not_federating}

      {:ok, status, _, _} ->
        {:error, :"http_#{status}"}

      {:error, reason} when is_atom(reason) ->
        {:error, reason}

      {:error, _} ->
        {:error, :unreachable}
    end
  end

  # The keys of a card: [%{"id", "publicKey" (bytes), "signedBy"}], each with a valid id.
  defp card_keys(%{"keys" => keys}, _domain)
       when is_list(keys) and keys != [] and length(keys) <= 10 do
    parsed =
      Enum.map(keys, fn key ->
        with %{"id" => id, "publicKey" => encoded} <- key,
             {:ok, public} <- Base.url_decode64(encoded, padding: false),
             32 <- byte_size(public),
             ^id <- Keys.key_id(public) do
          signed_by =
            case key["signedBy"] do
              %{"key" => by, "signature" => sig} when is_binary(by) and is_binary(sig) ->
                case Base.url_decode64(sig, padding: false) do
                  {:ok, bytes} -> {by, bytes}
                  _ -> nil
                end

              _ ->
                nil
            end

          %{id: id, public: public, signed_by: signed_by}
        else
          _ -> :bad
        end
      end)

    if Enum.any?(parsed, &(&1 == :bad)), do: {:error, :bad_card}, else: {:ok, parsed}
  end

  defp card_keys(_, _), do: {:error, :bad_card}

  # First contact: remember them (matching the pinned fingerprint if there is one). Later: keep
  # the remembered ones the card still lists, and add a new one only if a remembered key signed
  # it. A card none of whose keys can be tied to what is remembered is a changed key.
  #
  # With a pinned fingerprint, only the pinned key and the keys it signed (in a chain) are
  # remembered: another key on the same card proves nothing.
  defp accept_keys(%Peer{keys: [], pinned_fingerprint: nil}, keys),
    do: {:ok, Enum.map(keys, &stored/1)}

  defp accept_keys(%Peer{keys: [], pinned_fingerprint: pin} = peer, keys) do
    case Enum.find(keys, &(Keys.normalize_fingerprint(Keys.fingerprint(&1.public)) == pin)) do
      nil ->
        {:error, :fingerprint_mismatch}

      key ->
        accept_keys(%Peer{peer | keys: [stored(key)]}, keys)
    end
  end

  defp accept_keys(%Peer{} = peer, keys) do
    known = Map.new(peer.keys, &{&1["id"], &1["publicKey"]})
    accepted = follow_signatures(keys, known, peer.domain)

    on_card = MapSet.new(keys, & &1.id)
    kept = accepted |> Enum.filter(fn {id, _} -> MapSet.member?(on_card, id) end)

    if kept == [] do
      {:error, :key_changed}
    else
      {:ok, Enum.map(kept, fn {id, public} -> %{"id" => id, "publicKey" => public} end)}
    end
  end

  # A chain of changes (k1 signed k2, k2 signed k3) is followed in whatever order the card
  # lists the keys: repeat until a pass accepts nothing new.
  defp follow_signatures(keys, known, domain) do
    next =
      Enum.reduce(keys, known, fn key, acc ->
        if not Map.has_key?(acc, key.id) and signed_by_known?(key, acc, domain),
          do: Map.put(acc, key.id, Base.url_encode64(key.public, padding: false)),
          else: acc
      end)

    if map_size(next) == map_size(known), do: next, else: follow_signatures(keys, next, domain)
  end

  defp signed_by_known?(%{signed_by: {by, signature}, public: public}, known, domain) do
    case known[by] && Base.url_decode64(known[by], padding: false) do
      {:ok, signer} -> Keys.valid?(Keys.rotation_message(domain, public), signature, signer)
      _ -> false
    end
  end

  defp signed_by_known?(_, _, _), do: false

  defp stored(key),
    do: %{"id" => key.id, "publicKey" => Base.url_encode64(key.public, padding: false)}

  defp pinned?(%{"publicKey" => encoded}, pin) do
    case Base.url_decode64(encoded, padding: false) do
      {:ok, public} -> Keys.normalize_fingerprint(Keys.fingerprint(public)) == pin
      _ -> false
    end
  end

  defp pinned?(_, _), do: false

  defp remembered(%Peer{keys: keys}, key_id) do
    Enum.find_value(keys, fn
      %{"id" => ^key_id, "publicKey" => encoded} ->
        case Base.url_decode64(encoded, padding: false) do
          {:ok, key} -> key
          _ -> nil
        end

      _ ->
        nil
    end)
  end

  defp recently_fetched?(%Peer{card_fetched_at: nil}), do: false

  defp recently_fetched?(%Peer{card_fetched_at: at}),
    do: DateTime.diff(DateTime.utc_now(), at) < @refetch_seconds

  # An instance that came by itself (open mode) gets a row, so its keys are remembered.
  defp seen!(domain) do
    %Peer{domain: domain}
    |> Peer.changeset(%{status: "seen"})
    |> Repo.insert(on_conflict: :nothing, conflict_target: :domain)

    get(domain)
  end

  defp now, do: DateTime.utc_now() |> DateTime.truncate(:second)
end
