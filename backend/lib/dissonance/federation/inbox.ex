defmodule Dissonance.Federation.Inbox do
  @moduledoc """
  What other instances deliver (`POST /api/federation/v1/inbox`, signed): one item at a time,
  `{"id", "kind", "body", "at"}`, from the peer's outbox (`Dissonance.Federation.Outbox`).

  * The id is remembered per peer for eight days (one more than the sender keeps trying), so a
    repeated delivery is answered as delivered and changes nothing.
  * Each kind has a handler. The item is recorded as received in the same transaction as the
    handler's work: a handler that fails leaves it unrecorded, and the sender tries again.
  * An unknown kind is refused (`unknown_kind`): the sender stops trying it.

  Kinds: `ping` (tests reachability; does nothing), `guest.revoke` (end a guest's sessions here,
  `Dissonance.Federation.Guests`).
  """

  import Ecto.Query

  alias Dissonance.Repo

  @keep_seen_days 8

  @handlers %{
    "ping" => {__MODULE__, :ping},
    # The guest's home ended their sessions (suspended, access revoked, signed out everywhere).
    "guest.revoke" => {Dissonance.Federation.Guests, :handle_revoke},
    # Friends across instances (Dissonance.Federation.Friends).
    "friend.request" => {Dissonance.Federation.Friends, :handle_request},
    "friend.accept" => {Dissonance.Federation.Friends, :handle_accept},
    "friend.remove" => {Dissonance.Federation.Friends, :handle_remove},
    # Direct messages across instances (Dissonance.Federation.Direct).
    "dm.state" => {Dissonance.Federation.Direct, :handle_state},
    "dm.event" => {Dissonance.Federation.Direct, :handle_event},
    "dm.welcome" => {Dissonance.Federation.Direct, :handle_welcome},
    "dm.message" => {Dissonance.Federation.Direct, :handle_message},
    "dm.group" => {Dissonance.Federation.DirectGroups, :handle_group}
  }

  def kinds, do: Map.keys(@handlers)

  @doc """
  Receives `item` from `domain` (already authenticated). `:ok`, `:duplicate`, or
  `{:error, reason}` (`:invalid`, `:unknown_kind`, or the handler's).
  """
  def receive_item(domain, item) do
    with {:ok, id, kind, body} <- validate(item),
         {:ok, {module, fun}} <- handler(kind) do
      Repo.transaction(fn ->
        case mark_seen(domain, id) do
          :duplicate ->
            :duplicate

          :ok ->
            case apply(module, fun, [domain, body]) do
              :ok -> :ok
              {:error, reason} -> Repo.rollback(reason)
            end
        end
      end)
      |> case do
        {:ok, result} -> result
        {:error, reason} -> {:error, reason}
      end
    end
  end

  defp validate(%{"id" => id, "kind" => kind, "body" => body})
       when is_binary(id) and byte_size(id) in 1..64 and is_binary(kind) and
              byte_size(kind) in 1..64 and is_map(body),
       do: {:ok, id, kind, body}

  defp validate(_), do: {:error, :invalid}

  defp handler(kind) do
    case Map.fetch(@handlers, kind) do
      {:ok, handler} -> {:ok, handler}
      :error -> {:error, :unknown_kind}
    end
  end

  defp mark_seen(domain, id) do
    {count, _} =
      Repo.insert_all(
        "federation_inbox_seen",
        [%{domain: domain, item_id: id, inserted_at: now()}],
        on_conflict: :nothing,
        conflict_target: [:domain, :item_id]
      )

    if count == 1, do: :ok, else: :duplicate
  end

  @doc false
  def ping(_domain, _body), do: :ok

  @doc """
  Marks the random number of a signed request as used. `:ok` the first time, `:used` after
  (a copied request sent again).
  """
  def claim_nonce(domain, nonce) do
    {count, _} =
      Repo.insert_all("federation_nonces", [%{domain: domain, nonce: nonce, inserted_at: now()}],
        on_conflict: :nothing,
        conflict_target: [:domain, :nonce]
      )

    if count == 1, do: :ok, else: :used
  end

  @doc "Forgets received ids and nonces that can no longer come back."
  def prune(now \\ DateTime.utc_now()) do
    seen_before = DateTime.add(now, -@keep_seen_days * 86_400)
    # A nonce only matters while its signature could still be accepted.
    nonce_before = DateTime.add(now, -2 * Dissonance.Federation.Signature.max_age())

    from(s in "federation_inbox_seen", where: s.inserted_at < ^seen_before) |> Repo.delete_all()
    from(n in "federation_nonces", where: n.inserted_at < ^nonce_before) |> Repo.delete_all()
    :ok
  end

  defp now, do: DateTime.utc_now() |> DateTime.truncate(:second)
end
