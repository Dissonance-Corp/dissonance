defmodule Dissonance.Federation.Outbox do
  @moduledoc """
  What must reach another instance (a friend request, a conversation's events) is written here,
  in the same transaction as the change that caused it, and delivered by
  `Dissonance.Federation.Outbox.Worker`:

    * in order for each peer: an item waits until the one before it to the same peer is
      delivered;
    * with growing waits (10 s, 20 s, 40 s… up to an hour) while the peer can't be reached,
      answers with an error of its own (5xx, 408, 429), or doesn't take this instance yet
      (401: it hasn't learned the key; 403: its team hasn't added this instance; 404: its
      federation is off), all of which can change;
    * for at most seven days: then the item is `expired`, the peer is marked unreachable, and the
      next item is tried;
    * an item the peer refuses for what it is (400, 422) is `rejected` and kept for the team to
      see.

  Each item has an id, sent with it: a repeated delivery changes nothing on the other side
  (`Dissonance.Federation.Inbox`). Typing and status are not queued: they are sent once.
  """

  import Ecto.Query
  require Logger

  alias Dissonance.Repo
  alias Dissonance.Federation.{Client, Peers}
  alias Dissonance.Federation.Outbox.Item

  @max_age_seconds 7 * 86_400
  @max_wait_seconds 3_600
  @batch 50

  @doc "Queues `body` of `kind` for `domain`. Use inside the transaction of the change."
  def enqueue(domain, kind, body) when is_binary(domain) and is_binary(kind) and is_map(body) do
    %Item{}
    |> Ecto.Changeset.change(
      domain: domain,
      kind: kind,
      body: body,
      status: "pending",
      next_attempt_at: DateTime.utc_now()
    )
    |> Repo.insert()
  end

  @doc "Items not delivered, newest first, for the team (at most `limit`)."
  def list(domain \\ nil, limit \\ 100) do
    from(i in Item, order_by: [desc: i.inserted_at], limit: ^limit)
    |> then(fn q -> if domain, do: where(q, [i], i.domain == ^domain), else: q end)
    |> Repo.all()
  end

  @doc "How many items wait for each peer: `%{domain => count}`."
  def pending_counts do
    from(i in Item,
      where: i.status == "pending",
      group_by: i.domain,
      select: {i.domain, count(i.id)}
    )
    |> Repo.all()
    |> Map.new()
  end

  @doc """
  Delivers what is due: for each peer, its oldest pending item, if its time has come. Returns
  how many were delivered. Called by the worker; tests call it directly.
  """
  def deliver_due(now \\ DateTime.utc_now()) do
    # Several peers at once: one slow or unreachable peer must not hold up the others.
    heads(now)
    |> Task.async_stream(&deliver(&1, now), max_concurrency: 8, timeout: :infinity)
    |> Enum.count(&(&1 == {:ok, :delivered}))
  end

  # The oldest pending item of each peer, among those whose time has come. The due ones are
  # picked before the limit: peers waiting out a long retry must not crowd out the others.
  defp heads(now) do
    first =
      from(i in Item,
        where: i.status == "pending",
        distinct: i.domain,
        order_by: [asc: i.domain, asc: i.inserted_at, asc: i.id]
      )

    from(h in subquery(first),
      where: h.next_attempt_at <= ^now,
      order_by: [asc: h.next_attempt_at],
      limit: @batch,
      select: h
    )
    |> Repo.all()
  end

  defp deliver(%Item{} = item, now) do
    cond do
      DateTime.diff(now, item.inserted_at) > @max_age_seconds ->
        Peers.unreachable(item.domain, item.last_error || "expired")
        finish(item, "expired", item.last_error)
        :expired

      not Peers.allowed?(item.domain) ->
        # Blocked, paused or federation off: wait (a paused peer may come back).
        retry(item, now, "not_allowed")

      true ->
        payload = %{id: item.id, kind: item.kind, body: item.body, at: item.inserted_at}

        case Client.request(item.domain, "POST", "/api/federation/v1/inbox", payload) do
          {:ok, status, _} when status in 200..299 ->
            Repo.delete!(item)
            Peers.seen(item.domain)
            :delivered

          {:ok, status, _} when status in [401, 403, 404, 408, 425, 429] or status >= 500 ->
            retry(item, now, "http_#{status}")

          {:ok, status, body} ->
            reason = (is_map(body) && body["error"]) || "http_#{status}"

            Logger.warning(
              "[Federation] #{item.domain} refused #{item.kind} #{item.id}: #{reason}"
            )

            finish(item, "rejected", to_string(reason))
            :rejected

          {:error, reason} ->
            retry(item, now, inspect(reason))
        end
    end
  end

  defp retry(item, now, error) do
    wait = min(10 * Integer.pow(2, min(item.attempts, 12)), @max_wait_seconds)

    item
    |> Ecto.Changeset.change(
      attempts: item.attempts + 1,
      next_attempt_at: DateTime.add(now, wait),
      last_error: String.slice(error, 0, 200)
    )
    |> Repo.update!()

    :retry
  end

  defp finish(item, status, error) do
    item
    |> Ecto.Changeset.change(status: status, last_error: error && String.slice(error, 0, 200))
    |> Repo.update!()
  end
end
