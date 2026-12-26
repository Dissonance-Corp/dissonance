defmodule Dissonance.Billing do
  @moduledoc """
  Charging for hosting (docs/hosting-plans.md): the catalog of prices, who pays for how
  many seats of which server, and the payment provider behind an interface.

  **The only thing billing does to the rest of the system is set a server's plan and
  seats** (`apply_to_server/1`, through `Dissonance.Plans.set_plan/3`). A server's seats
  are the sum of its subscriptions that count.

  A payment is never believed from what a browser or a webhook says: `sync/1` asks the
  provider what state the subscription is in, and that answer is what counts.

  The life of a subscription (docs/hosting-plans.md, section 6):

    * `cancel/2`: whoever pays stops the renewal. The seats stay until the end of the
      period already paid.
    * While the provider retries a failed renewal the subscription stays active here, so
      the server stays paid: that is the grace period. When the retries run out the
      provider cancels it, and `sync/1` learns that.
    * `expire_due/0` ends the cancelled ones whose paid period is over, and the server
      falls back to the free plan when no seats are left. Nothing is deleted.
    * `reconcile_due/1` asks the provider again about the ones a webhook may have been
      missed for: a renewal that is due, a checkout paid late.
    * `refund_check/1`: a refund or a dispute ends the subscription at once.

  `Dissonance.Billing.Lifecycle` runs the two `_due` functions every minute.

  Supporters (docs/hosting-plans.md, section 5): any member may pay for seats of a server
  they are in, not only its owner, **once the server is paid**. Only the owner makes a
  free server (or one on trial) a paid one: a paid server's member limit is its seats, so
  the first purchase decides how many people fit, and the owner can't cancel what another
  person pays. A subscription belongs to whoever pays it, so it goes on as it was when the
  server passes to another person, and only its payer cancels it. `cancel_departed/1`
  stops the renewal of one whose payer is no longer in the server.

  Seats that don't cover the members don't buy the paid plan (`Plans.seats_short/1`): the
  seats asked for are checked when a checkout is made, and what is true when it is paid,
  or when another subscription ends, is what `Plans.limits/2` goes by.

  Billing sells only where `BILLING=on` and a provider has its credentials
  (`selling?/0`). Elsewhere every function here refuses, and nothing is asked of anyone.

  `BILLING=test` is a rehearsal (`test_mode?/0`): the provider's test key, payments that
  are not real. A provider sells with a test key only there, and with a live key only
  outside it, so neither a rehearsal charges real money nor a live instance gives seats
  away for payments anyone can simulate.
  """

  import Ecto.Query, warn: false

  alias Dissonance.Accounts.User
  alias Dissonance.Billing.{Notices, Price, Subscription}
  alias Dissonance.Plans
  alias Dissonance.Repo
  alias Dissonance.Servers.{Server, ServerMember}

  require Logger

  # More than this in one purchase is a typing mistake, not a server.
  @max_seats 5000

  # ---------------------------------------------------------------------------
  # The provider
  # ---------------------------------------------------------------------------

  @doc "The payment provider's module (`Dissonance.Billing.Provider`)."
  def provider,
    do:
      Application.get_env(:dissonance, :billing_provider, Dissonance.Billing.Providers.AbacatePay)

  @doc "Whether this instance can take a payment: plans are on and the provider is set up."
  def selling?, do: Plans.billing?() and provider().configured?()

  @doc "Whether payments here are a rehearsal (`BILLING=test`): the provider's test mode, no real money."
  def test_mode?, do: Application.get_env(:dissonance, __MODULE__, [])[:test_mode] == true

  @doc """
  Where this instance publishes the terms of its hosting plans (`BILLING_TERMS_URL`), for
  the apps to link to beside the button that leads to paying. Nil when not set, or when
  it is not a web address.
  """
  def terms_url do
    case Application.get_env(:dissonance, __MODULE__, [])[:terms_url] do
      url when is_binary(url) ->
        url = String.trim(url)
        if String.starts_with?(url, ["https://", "http://"]), do: url

      _ ->
        nil
    end
  end

  @doc """
  What is wrong with the way charging is set up on this instance, in words for the
  operator's log; nil when nothing is, or where hosting is not charged.
  """
  def setup_problem do
    provider = provider()

    if Plans.billing?() and Code.ensure_loaded?(provider) and
         function_exported?(provider, :problem, 0),
       do: provider.problem()
  end

  # ---------------------------------------------------------------------------
  # The catalog
  # ---------------------------------------------------------------------------

  @doc "The prices on sale: the active ones in a currency the provider charges in."
  def prices do
    if selling?() do
      currencies = provider().currencies()

      Repo.all(
        from(p in Price,
          where: p.active and p.currency in ^currencies,
          order_by: [asc: p.currency, asc: p.amount_cents]
        )
      )
    else
      []
    end
  end

  defp price_for(cycle, currency) do
    Enum.find(prices(), &(&1.cycle == cycle and &1.currency == currency))
  end

  # ---------------------------------------------------------------------------
  # A server's subscriptions
  # ---------------------------------------------------------------------------

  @doc "The server's subscriptions that were paid at some point, newest first."
  def list_subscriptions(server_id) do
    Repo.all(
      from(s in Subscription,
        where: s.server_id == ^server_id and s.status != "pending",
        order_by: [desc: s.inserted_at],
        preload: [:payer]
      )
    )
  end

  def get_subscription(id) do
    case Ecto.UUID.cast(id) do
      {:ok, uuid} -> Repo.get(Subscription, uuid)
      :error -> nil
    end
  end

  @doc "Whether a subscription's seats count now: active, or cancelled with paid time left."
  def counts?(%Subscription{status: "active"}), do: true

  def counts?(%Subscription{status: "cancelled", paid_until: %DateTime{} = until}),
    do: DateTime.compare(until, DateTime.utc_now()) == :gt

  def counts?(_), do: false

  @doc "The seats the server has paid for now."
  def seats(server_id) do
    from(s in Subscription,
      where: s.server_id == ^server_id and s.status in ["active", "cancelled"]
    )
    |> Repo.all()
    |> Enum.filter(&counts?/1)
    |> Enum.map(& &1.seats)
    |> Enum.sum()
  end

  @doc """
  The members who help pay for the server: whoever pays seats that count, other than its
  owner. Empty where the instance has no plans (and nothing is asked of the database).
  """
  def supporter_ids(%Server{id: id, owner_id: owner_id}) do
    if Plans.billing?() do
      from(s in Subscription,
        where:
          s.server_id == ^id and s.status in ["active", "cancelled"] and not is_nil(s.payer_id)
      )
      |> Repo.all()
      |> Enum.filter(&(counts?(&1) and &1.payer_id != owner_id))
      |> MapSet.new(& &1.payer_id)
    else
      MapSet.new()
    end
  end

  @doc """
  The fewest seats a new subscription may have: enough for the members the server's paid
  seats don't cover yet (every member takes a seat), and one at least.
  """
  def min_seats(%Server{id: id}), do: max(1, Plans.member_count(id) - seats(id))

  def max_seats, do: @max_seats

  # ---------------------------------------------------------------------------
  # Buying seats
  # ---------------------------------------------------------------------------

  @doc """
  Whether `user`, a member of `server`, may buy seats for it: seats are on sale here, the
  server has limits to lift, the account is this instance's own to charge (not a guest
  from another instance), and they are its owner or the server is already paid
  (`owner_starts?/2`).
  """
  def can_buy?(%Server{} = server, %User{} = user) do
    selling?() and server.plan != "legacy" and not User.guest?(user) and
      not owner_starts?(server, user)
  end

  @doc """
  Whether `user` has to wait for the owner: the server is not paid yet, and only its owner
  makes it so. Anyone else adds seats to a server that is paid, which only makes room.
  """
  def owner_starts?(%Server{} = server, %User{} = user),
    do: server.plan != "paid" and server.owner_id != user.id

  @doc """
  Starts a purchase of `seats` for `server`, charged each `cycle`: makes the subscription
  (pending) and its checkout at the provider. `{:ok, subscription}` carries the
  `checkout_url` to send the payer to.

  The payer is the owner or, on a server already paid, any other member (a supporter):
  the caller makes sure they are in the server. Refusals: `:unavailable` (nothing is sold
  here), `:forbidden` (a guest from another instance: their account is not this instance's
  to charge), `:legacy` (a legacy server has no limits to lift), `:owner_starts` (the
  server is not paid yet, and the payer is not its owner), `:no_price`,
  `{:invalid_seats, min, max}`, and the provider's own failure.
  """
  def start_checkout(%Server{} = server, %User{} = payer, %{cycle: cycle, seats: seats} = attrs) do
    currency = Map.get(attrs, :currency) || "BRL"
    min = if selling?(), do: min_seats(server), else: 1

    cond do
      not selling?() ->
        {:error, :unavailable}

      User.guest?(payer) ->
        {:error, :forbidden}

      server.plan == "legacy" ->
        {:error, :legacy}

      owner_starts?(server, payer) ->
        {:error, :owner_starts}

      not is_integer(seats) or seats < min or seats > @max_seats ->
        {:error, {:invalid_seats, min, @max_seats}}

      true ->
        checkout(server, payer, price_for(cycle, currency), seats)
    end
  end

  defp checkout(_server, _payer, nil, _seats), do: {:error, :no_price}

  defp checkout(server, payer, %Price{} = price, seats) do
    provider = provider()

    with {:ok, product_id} <- product(provider, price),
         {:ok, subscription} <-
           Subscription.new_changeset(%{
             server_id: server.id,
             payer_id: payer.id,
             price_id: price.id,
             seats: seats,
             cycle: price.cycle,
             currency: price.currency,
             amount_cents: price.amount_cents * seats,
             provider: provider.name()
           })
           |> Repo.insert(),
         {:ok, %{checkout_id: checkout_id, url: url}} <-
           provider.create_checkout(%{
             product_id: product_id,
             seats: seats,
             reference: subscription.id,
             return_url: return_url(server, nil),
             completion_url: return_url(server, subscription),
             retries: 4,
             # Four tries spread over the grace period: day 0, then three more.
             retry_every_days: max(1, div(price.grace_days, 3))
           })
           |> or_forget(subscription) do
      subscription
      |> Subscription.state_changeset(%{provider_checkout_id: checkout_id, checkout_url: url})
      |> Repo.update()
    end
  end

  # A subscription whose checkout could not be made is nothing: it is not kept.
  defp or_forget({:ok, _} = made, _subscription), do: made

  defp or_forget(error, subscription) do
    Repo.delete(subscription)
    error
  end

  # The provider's product for a price, remembered on the price once it exists there.
  defp product(provider, %Price{provider_product_id: id, provider: name} = price) do
    if is_binary(id) and name == provider.name() do
      {:ok, id}
    else
      with {:ok, id} <- provider.ensure_product(price) do
        price
        |> Ecto.Changeset.change(provider: provider.name(), provider_product_id: id)
        |> Repo.update()

        {:ok, id}
      end
    end
  end

  # Where the provider sends the payer back to: the server in the web app. With a
  # subscription, the app asks for it to be confirmed (`sync/1`) when it opens.
  defp return_url(%Server{id: server_id}, subscription) do
    base =
      Application.get_env(:dissonance, :public_url, "http://localhost:5173")
      |> String.trim_trailing("/")

    query = if subscription, do: "?billing=#{subscription.id}", else: ""
    "#{base}/app/servers/#{server_id}#{query}"
  end

  # ---------------------------------------------------------------------------
  # What the provider says
  # ---------------------------------------------------------------------------

  @doc """
  Brings a subscription up to what the provider says, and the server's plan with it.
  `{:ok, subscription}` (unchanged when there is nothing new), or the provider's failure.
  """
  def sync(%Subscription{} = subscription) do
    provider = provider()

    remote =
      case subscription.provider_subscription_id do
        # After the checkout: learn the provider's id from our reference, once.
        nil -> provider.find_subscription(subscription.id)
        id -> provider.get_subscription(id)
      end

    case remote do
      {:ok, nil} -> touch(subscription)
      {:ok, remote} -> apply_remote(subscription, remote)
      {:error, _} = error -> error
    end
  end

  # Asked, nothing new: remembered, so `reconcile_due/1` waits before asking again.
  defp touch(subscription) do
    subscription |> Subscription.state_changeset(%{synced_at: now()}) |> Repo.update()
  end

  defp apply_remote(%Subscription{} = subscription, %{
         id: id,
         status: status,
         paid_until: paid_until
       }) do
    changes =
      case {subscription.status, status} do
        # Over is over.
        {"ended", _} ->
          %{}

        # Cancelled is never active again: after our own cancel the provider's answer
        # lags for a while and still says active.
        {"cancelled", :active} ->
          %{}

        {_, :active} ->
          %{status: "active", paid_until: paid_until || subscription.paid_until}

        {_, :cancelled} ->
          %{
            status: "cancelled",
            paid_until: paid_until || subscription.paid_until,
            cancelled_at: subscription.cancelled_at || now()
          }

        {_, :pending} ->
          %{}
      end

    changes = Map.merge(changes, %{provider_subscription_id: id, synced_at: now()})

    with {:ok, updated} <-
           subscription
           |> Subscription.state_changeset(changes)
           |> Repo.update() do
      apply_to_server(updated.server_id)
      {:ok, updated}
    end
  end

  # ---------------------------------------------------------------------------
  # The life of a subscription
  # ---------------------------------------------------------------------------

  @doc """
  Whoever pays stops the renewal: the subscription is cancelled at the provider and here,
  and its seats stay until the end of the period already paid.

  `{:error, :forbidden}` for anyone else, `{:error, :not_active}` for one that is not
  running, or the provider's failure (nothing changes then).
  """
  def cancel(%Subscription{} = subscription, %User{} = by) do
    cond do
      subscription.payer_id != by.id ->
        {:error, :forbidden}

      subscription.status != "active" or is_nil(subscription.provider_subscription_id) ->
        {:error, :not_active}

      true ->
        stop_renewal(subscription)
    end
  end

  # Cancelled at the provider and here; the seats stay until the end of what was paid.
  defp stop_renewal(%Subscription{} = subscription) do
    with :ok <- provider().cancel_subscription(subscription.provider_subscription_id),
         {:ok, cancelled} <-
           subscription
           |> Subscription.state_changeset(%{status: "cancelled", cancelled_at: now()})
           |> Repo.update() do
      apply_to_server(cancelled.server_id)
      {:ok, cancelled}
    end
  end

  @doc """
  Stops the renewal of the subscriptions whose payer is no longer in the server: they
  left, were removed, or their account is gone. Nobody keeps paying for a server they
  are not in; the seats stay until the end of the period already paid. One the provider
  could not be told about is tried again at the next run. Returns how many it stopped.
  """
  def cancel_departed(limit \\ 20) do
    name = provider().name()

    gone =
      Repo.all(
        from(s in Subscription,
          left_join: m in ServerMember,
          on: m.server_id == s.server_id and m.user_id == s.payer_id,
          where:
            s.status == "active" and s.provider == ^name and not is_nil(s.server_id) and
              not is_nil(s.provider_subscription_id) and is_nil(m.id),
          order_by: [asc: s.inserted_at],
          limit: ^limit
        )
      )

    Enum.count(gone, fn subscription ->
      case stop_renewal(subscription) do
        {:ok, _} ->
          true

        {:error, reason} ->
          Logger.warning(
            "[Billing] subscription #{subscription.id} of someone who left was not cancelled at the provider: #{inspect(reason)}"
          )

          false
      end
    end)
  end

  @doc """
  The server passed to another person: every subscription goes on as it was, and the new
  owner is told about the seats the former one still pays, which stay the former owner's
  (as a supporter) until they cancel or leave.
  """
  def ownership_transferred(%Server{} = server, former_owner_id) do
    if Plans.billing?() and is_binary(former_owner_id) do
      theirs =
        from(s in Subscription,
          where:
            s.server_id == ^server.id and s.payer_id == ^former_owner_id and
              s.status in ["active", "cancelled"]
        )
        |> Repo.all()
        |> Enum.filter(&counts?/1)

      if theirs != [], do: Notices.seats_kept(server, former_owner_id, theirs)
    end

    :ok
  end

  # A supporter's seats ended and the server is still paid: its owner is told. (When it
  # went back to the free plan the owner is told that instead, by `apply_to_server/1`.)
  defp supporter_ended(%Subscription{server_id: server_id} = ended) when is_binary(server_id) do
    case Repo.get(Server, server_id) do
      %Server{plan: "paid", owner_id: owner_id} = server when owner_id != ended.payer_id ->
        Notices.supporter_ended(server, ended)

      _ ->
        :ok
    end
  end

  defp supporter_ended(_), do: :ok

  @doc """
  Ends the cancelled subscriptions whose paid period is over, and gives their servers
  back to the free plan when no seats are left. Returns how many it ended.
  """
  def expire_due do
    now = now()

    due =
      Repo.all(
        from(s in Subscription,
          where: s.status == "cancelled" and (is_nil(s.paid_until) or s.paid_until <= ^now)
        )
      )

    for subscription <- due do
      {:ok, ended} =
        subscription |> Subscription.state_changeset(%{status: "ended"}) |> Repo.update()

      apply_to_server(ended.server_id)
      supporter_ended(ended)
    end

    length(due)
  end

  @doc """
  Asks the provider again about the subscriptions a webhook may have been missed for
  (`sync/1` each), the longest unasked first:

    * active, with the paid period over or ending within a day: every hour (a renewal,
      or the retries of a failed one);
    * active otherwise: once a day;
    * a checkout not paid yet, from ten minutes to a week old: every six hours (paid
      late, or the return to the app never happened).

  Returns how many it asked about. One the provider could not be asked about is simply
  asked again at the next run.
  """
  def reconcile_due(limit \\ 20) do
    now = now()
    ago = fn seconds -> DateTime.add(now, -seconds, :second) end
    naive_ago = fn seconds -> ago.(seconds) |> DateTime.to_naive() end
    tomorrow = DateTime.add(now, 86_400, :second)
    name = provider().name()

    due =
      Repo.all(
        from(s in Subscription,
          where: s.provider == ^name and not is_nil(s.server_id),
          where:
            (s.status == "active" and (is_nil(s.synced_at) or s.synced_at <= ^ago.(86_400))) or
              (s.status == "active" and not is_nil(s.paid_until) and s.paid_until <= ^tomorrow and
                 (is_nil(s.synced_at) or s.synced_at <= ^ago.(3_600))) or
              (s.status == "pending" and s.inserted_at <= ^naive_ago.(600) and
                 s.inserted_at >= ^naive_ago.(7 * 86_400) and
                 (is_nil(s.synced_at) or s.synced_at <= ^ago.(6 * 3_600))),
          order_by: [asc_nulls_first: s.synced_at],
          limit: ^limit
        )
      )

    Enum.each(due, &sync/1)
    length(due)
  end

  @doc """
  A refund or a dispute was announced for the subscription's payment: when the provider
  confirms it, the subscription ends at once (it is stopped there too) and its seats go.
  `{:ok, subscription}` either way; the provider's failure when it could not be asked.
  """
  def refund_check(%Subscription{status: "ended"} = subscription), do: {:ok, subscription}

  def refund_check(%Subscription{} = subscription) do
    provider = provider()

    with {:ok, %{status: status}} <- provider.get_checkout(subscription.id) do
      if status in [:refunded, :disputed],
        do: end_now(provider, subscription),
        else: {:ok, subscription}
    end
  end

  defp end_now(provider, subscription) do
    stopped =
      if subscription.status == "active" and is_binary(subscription.provider_subscription_id),
        do: provider.cancel_subscription(subscription.provider_subscription_id),
        else: :ok

    with :ok <- stopped,
         {:ok, ended} <-
           subscription
           |> Subscription.state_changeset(%{
             status: "ended",
             cancelled_at: subscription.cancelled_at || now()
           })
           |> Repo.update() do
      apply_to_server(ended.server_id)
      supporter_ended(ended)
      {:ok, ended}
    end
  end

  @doc """
  Sets the server's plan from its subscriptions: paid with their seats while any counts,
  free again when none does. A legacy server is left alone, as is a server that is gone.

  A server that is not paid becomes paid only when its owner pays for seats that count:
  a checkout another member made while it was paid, and paid after it went back to the
  free plan, changes nothing until the owner buys (its seats count from then on).
  """
  def apply_to_server(nil), do: :ok

  def apply_to_server(server_id) do
    {:ok, change} =
      Repo.transaction(fn ->
        case Repo.one(from(s in Server, where: s.id == ^server_id, lock: "FOR UPDATE")) do
          nil ->
            nil

          %Server{plan: "legacy"} ->
            nil

          %Server{} = server ->
            seats = seats(server_id)
            target = if seats > 0, do: {"paid", seats}, else: {"free", 0}

            cond do
              {server.plan, server.seats} == target ->
                nil

              # Nobody pays yet, and the trial is running: it runs to its end.
              seats == 0 and server.plan == "trial" ->
                nil

              # Only its owner makes it a paid server.
              seats > 0 and server.plan != "paid" and not owner_pays?(server) ->
                nil

              true ->
                {plan, seats} = target
                {:ok, updated} = Plans.set_plan(server, plan, seats)
                {server.plan, updated}
            end
        end
      end)

    case change do
      {was, %Server{} = server} ->
        # The members' apps read the server (and its plan) again.
        Dissonance.ServerEvents.server_changed(server_id)
        # The paid seats ended: the owner is told, and that nothing was deleted.
        if was == "paid" and server.plan == "free",
          do: Dissonance.Billing.Notices.back_to_free(server)

      nil ->
        :ok
    end

    :ok
  end

  # Whether the server's owner pays for seats of it that count now.
  defp owner_pays?(%Server{id: id, owner_id: owner_id}) do
    from(s in Subscription,
      where:
        s.server_id == ^id and s.payer_id == ^owner_id and s.status in ["active", "cancelled"]
    )
    |> Repo.all()
    |> Enum.any?(&counts?/1)
  end

  @doc """
  The server is being deleted: its subscriptions stop at the provider, so nobody keeps
  paying for a server that is gone. Best effort, before the delete: a failure is logged
  and the subscription is ended here all the same.
  """
  def server_deleted(server_id) do
    subscriptions =
      Repo.all(
        from(s in Subscription,
          where: s.server_id == ^server_id and s.status in ["pending", "active", "cancelled"]
        )
      )

    for subscription <- subscriptions do
      if subscription.status == "active" and is_binary(subscription.provider_subscription_id) do
        case provider().cancel_subscription(subscription.provider_subscription_id) do
          :ok ->
            :ok

          {:error, reason} ->
            Logger.error(
              "[Billing] subscription #{subscription.id} of a deleted server was not cancelled at the provider: #{inspect(reason)}"
            )
        end
      end

      subscription
      |> Subscription.state_changeset(%{
        status: "ended",
        cancelled_at: subscription.cancelled_at || now()
      })
      |> Repo.update()
    end

    :ok
  end

  defp now, do: DateTime.utc_now() |> DateTime.truncate(:second)
end
