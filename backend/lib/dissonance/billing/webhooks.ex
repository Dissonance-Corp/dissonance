defmodule Dissonance.Billing.Webhooks do
  @moduledoc """
  The payment provider's events (docs/hosting-plans.md, section 7).

    * `receive/3` checks that the event is the provider's (its module knows how) before
      anything else, and records it once: a repeated event is answered and not processed
      again.
    * `process_due/1` handles what waits. **An event never changes a plan by what it
      says:** it points at a subscription, `Dissonance.Billing.sync/1` reads that
      subscription at the provider, and the provider's answer is what counts. So events
      out of order need no care, and a forged one could at most make us read the truth.
    * The provider's API can lag behind its own events: on 2026-11-21, AbacatePay's
      "get subscription" kept answering "active" for about two minutes after a cancel. So
      an event is settled only when the subscription read at the provider agrees with what
      the event announces (`settled?/2`); until then it is asked again later. The event's
      type decides when to ask again, never what the state is.
    * An event that is not settled, or that the provider could not be asked about, is
      tried again with longer waits, and given up on after `@max_attempts`.

  The endpoint answers as soon as the event is recorded; `Webhooks.Worker` does the rest.
  """

  import Ecto.Query, warn: false

  alias Dissonance.Billing
  alias Dissonance.Billing.{Event, Subscription}
  alias Dissonance.Repo

  require Logger

  @max_attempts 10
  # "Refunds and disputes end the subscription at once" (docs/hosting-plans.md, section 6).
  @refund_events ["checkout.refunded", "checkout.disputed", "checkout.lost"]

  @doc """
  An event arrived: `raw_body` as sent, its parsed `params`, and the request's `headers`
  (lowercase names) and `query`.

  `{:ok, :recorded}`, `{:ok, :duplicate}`, or `{:error, :not_configured | :unauthorized |
  :malformed}`.
  """
  def receive(raw_body, params, %{headers: headers, query: query}) do
    provider = Billing.provider()

    with :ok <- provider.verify_webhook(raw_body, headers, query),
         {:ok, event} <- provider.webhook_event(params) do
      record(provider.name(), event)
    end
  end

  defp record(provider, %{id: id, type: type} = event) do
    now = now()

    {count, _} =
      Repo.insert_all(
        Event,
        [
          %{
            id: Ecto.UUID.generate(),
            provider: provider,
            provider_event_id: id,
            type: type,
            reference: event[:reference],
            provider_subscription_id: event[:subscription_id],
            attempts: 0,
            next_attempt_at: now,
            inserted_at: NaiveDateTime.utc_now() |> NaiveDateTime.truncate(:second),
            updated_at: NaiveDateTime.utc_now() |> NaiveDateTime.truncate(:second)
          }
        ],
        on_conflict: :nothing,
        conflict_target: [:provider, :provider_event_id]
      )

    {:ok, if(count == 1, do: :recorded, else: :duplicate)}
  end

  @doc "Processes the events that wait and are due, oldest first. Returns how many it handled."
  def process_due(limit \\ 25) do
    now = now()

    events =
      Repo.all(
        from(e in Event,
          where: is_nil(e.processed_at) and e.next_attempt_at <= ^now,
          order_by: [asc: e.inserted_at],
          limit: ^limit
        )
      )

    Enum.each(events, &process/1)
    length(events)
  end

  @doc "Handles one event (see the module's doc). Returns the event as it is afterwards."
  def process(%Event{} = event) do
    case subscription_of(event) do
      nil ->
        # Not about a subscription of ours (another product of the same account, say).
        finish(event, "ignored", nil)

      %Subscription{} = subscription ->
        # A refund or a dispute is about the payment, not the subscription's state.
        answer =
          if event.type in @refund_events,
            do: Billing.refund_check(subscription),
            else: Billing.sync(subscription)

        case answer do
          {:ok, synced} ->
            if settled?(event.type, synced) do
              # A failed charge: whoever pays is told, at each attempt (each is an event).
              if event.type == "subscription.payment_failed", do: Billing.Notices.payment_failed(synced)
              finish(event, "synced", subscription.id)
            else
              retry(event, subscription.id, :not_settled)
            end

          {:error, reason} ->
            retry(event, subscription.id, reason)
        end
    end
  end

  @doc """
  Whether a subscription, as just read at the provider, agrees with what an event of
  `type` announces. A payment: it is active (or already past that). A cancel: it no longer
  renews. A renewal: it is paid well ahead (a stale answer still ends on the renewal's own
  day). Other events announce nothing to wait for.
  """
  def settled?(type, %Subscription{status: status}) when type in ["subscription.completed", "subscription.trial_started"],
    do: status != "pending"

  def settled?("subscription.cancelled", %Subscription{status: status}), do: status in ["cancelled", "ended"]

  def settled?("subscription.renewed", %Subscription{status: "active", paid_until: %DateTime{} = until}),
    do: DateTime.diff(until, DateTime.utc_now()) > 2 * 86_400

  def settled?("subscription.renewed", %Subscription{status: "active"}), do: false

  # A refund the provider's API does not show yet is asked about again.
  def settled?(type, %Subscription{status: status}) when type in @refund_events, do: status == "ended"
  def settled?(_type, _subscription), do: true

  # By the provider's id when we already know it, else by our reference (our own id).
  defp subscription_of(%Event{provider: provider} = event) do
    by_provider_id =
      if is_binary(event.provider_subscription_id),
        do: Repo.get_by(Subscription, provider: provider, provider_subscription_id: event.provider_subscription_id)

    by_provider_id ||
      case event.reference && Billing.get_subscription(event.reference) do
        %Subscription{provider: ^provider} = subscription -> subscription
        _ -> nil
      end
  end

  defp finish(event, outcome, subscription_id) do
    event
    |> Ecto.Changeset.change(outcome: outcome, processed_at: now(), subscription_id: subscription_id)
    |> Repo.update!()
  end

  defp retry(event, subscription_id, reason) do
    attempts = event.attempts + 1

    if attempts >= @max_attempts do
      Logger.error("[Billing] event #{event.provider_event_id} (#{event.type}) given up on after #{attempts} tries: #{inspect(reason)}")
      # "unconfirmed": the provider answered every time and never agreed with the event.
      outcome = if reason == :not_settled, do: "unconfirmed", else: "failed"

      event
      |> Ecto.Changeset.change(attempts: attempts, outcome: outcome, processed_at: now(), subscription_id: subscription_id)
      |> Repo.update!()
    else
      # 30 s, 1 min, 2 min… up to an hour between tries.
      wait = min(30 * Integer.pow(2, attempts - 1), 3600)

      event
      |> Ecto.Changeset.change(attempts: attempts, next_attempt_at: DateTime.add(now(), wait, :second), subscription_id: subscription_id)
      |> Repo.update!()
    end
  end

  defp now, do: DateTime.utc_now() |> DateTime.truncate(:second)
end
