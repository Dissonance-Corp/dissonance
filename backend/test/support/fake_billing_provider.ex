defmodule Dissonance.Billing.FakeProvider do
  @moduledoc """
  A payment provider for the tests (`Dissonance.Billing.Provider`): it remembers the
  checkouts it was asked for, and a test "pays" one with `pay/2`.

      start_supervised!(Dissonance.Billing.FakeProvider)
      Application.put_env(:dissonance, :billing_provider, Dissonance.Billing.FakeProvider)
  """

  @behaviour Dissonance.Billing.Provider

  use Agent

  def start_link(_opts \\ []) do
    Agent.start_link(
      fn ->
        %{
          configured: true,
          failing: nil,
          products: [],
          checkouts: [],
          subscriptions: %{},
          cancelled: []
        }
      end,
      name: __MODULE__
    )
  end

  # -- what a test does to it ---------------------------------------------------

  @doc "The checkout of `reference` (our subscription's id) is paid: its subscription exists, active."
  def pay(reference, paid_until \\ DateTime.add(DateTime.utc_now(), 30 * 86_400, :second)) do
    remote = %{
      id: "subs_" <> reference,
      status: :active,
      paid_until: DateTime.truncate(paid_until, :second)
    }

    Agent.update(__MODULE__, &put_in(&1, [:subscriptions, reference], remote))
    remote
  end

  @doc "Changes what the provider says about the subscription of `reference`."
  def set(reference, changes) do
    Agent.update(
      __MODULE__,
      &update_in(&1, [:subscriptions, reference], fn remote -> Map.merge(remote, changes) end)
    )
  end

  @doc "Every call fails with `failure` (`:unreachable`, `{:provider, message}`) until `nil`."
  def fail(failure), do: Agent.update(__MODULE__, &%{&1 | failing: failure})

  def configure(configured?), do: Agent.update(__MODULE__, &%{&1 | configured: configured?})

  def products, do: get(:products)
  def checkouts, do: get(:checkouts)
  def cancelled, do: get(:cancelled)

  # -- the provider ---------------------------------------------------------------

  @impl true
  def name, do: "fake"

  @impl true
  def configured?, do: get(:configured)

  @impl true
  def currencies, do: ["BRL"]

  @impl true
  def ensure_product(price) do
    unless_failing(fn ->
      id = "prod_#{price.cycle}_#{price.amount_cents}"
      Agent.update(__MODULE__, &%{&1 | products: [id | &1.products]})
      {:ok, id}
    end)
  end

  @impl true
  def create_checkout(checkout) do
    unless_failing(fn ->
      Agent.update(__MODULE__, &%{&1 | checkouts: [checkout | &1.checkouts]})

      {:ok,
       %{
         checkout_id: "bill_" <> checkout.reference,
         url: "https://pay.test/" <> checkout.reference
       }}
    end)
  end

  @impl true
  def find_subscription(reference) do
    unless_failing(fn -> {:ok, get(:subscriptions)[reference]} end)
  end

  @impl true
  def get_subscription(id) do
    unless_failing(fn ->
      case Enum.find(Map.values(get(:subscriptions)), &(&1.id == id)) do
        nil -> {:error, {:provider, "Subscription not found"}}
        remote -> {:ok, remote}
      end
    end)
  end

  @doc "What the provider says about the checkout of `reference` (`:paid` unless set)."
  def set_checkout(reference, status) do
    Agent.update(
      __MODULE__,
      &Map.update(&1, :checkout_states, %{reference => status}, fn states ->
        Map.put(states, reference, status)
      end)
    )
  end

  @impl true
  def get_checkout(reference) do
    unless_failing(fn ->
      states = Agent.get(__MODULE__, &Map.get(&1, :checkout_states, %{}))
      {:ok, %{status: Map.get(states, reference, :paid)}}
    end)
  end

  @impl true
  def cancel_subscription(id) do
    unless_failing(fn ->
      Agent.update(__MODULE__, fn state ->
        subscriptions =
          Map.new(state.subscriptions, fn {reference, remote} ->
            {reference, if(remote.id == id, do: %{remote | status: :cancelled}, else: remote)}
          end)

        %{state | cancelled: [id | state.cancelled], subscriptions: subscriptions}
      end)
    end)
  end

  # A webhook of the fake provider carries the secret "fake-secret" in `x-fake-secret`.
  @impl true
  def verify_webhook(_raw_body, headers, _query) do
    if headers["x-fake-secret"] == "fake-secret", do: :ok, else: {:error, :unauthorized}
  end

  @impl true
  def webhook_event(%{"id" => id, "event" => type} = params) do
    {:ok,
     %{
       id: id,
       type: type,
       reference: params["reference"],
       subscription_id: params["subscription"]
     }}
  end

  def webhook_event(_), do: {:error, :malformed}

  defp get(key), do: Agent.get(__MODULE__, &Map.fetch!(&1, key))

  defp unless_failing(fun) do
    case get(:failing) do
      nil -> fun.()
      failure -> {:error, failure}
    end
  end
end
