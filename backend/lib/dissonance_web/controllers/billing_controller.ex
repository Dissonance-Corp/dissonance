defmodule DissonanceWeb.BillingController do
  @moduledoc """
  Paying for a server's seats (docs/hosting-plans.md, step 3). Rules in `Dissonance.Billing`.

  Every route is under a server and for its members. Where the instance has no plans
  (`BILLING` off) there is nothing to show: `data` is null, and buying answers 404.
  """
  use DissonanceWeb, :controller

  alias Dissonance.{Billing, Plans}
  alias Dissonance.Billing.Subscription

  plug DissonanceWeb.ServerMemberPlug

  # GET /api/servers/:server_id/billing
  # What is on sale, who pays for this server's seats, and how many a purchase needs.
  def show(conn, _params) do
    server = conn.assigns.server
    me = conn.assigns.current_user

    data =
      if Plans.billing?() do
        %{
          selling: Billing.selling?(),
          # A rehearsal: payments are the provider's test ones, no real money.
          testMode: Billing.test_mode?(),
          # Where the instance publishes the terms of its hosting plans, if it does.
          termsUrl: Billing.terms_url(),
          # The owner, or any other member as a supporter once the server is paid.
          canBuy: Billing.can_buy?(server, me),
          # I can't buy yet for one reason only: the server is not paid, and its owner is
          # the one who makes it so.
          ownerStarts:
            Billing.selling?() and server.plan != "legacy" and
              not Dissonance.Accounts.User.guest?(me) and Billing.owner_starts?(server, me),
          prices: Enum.map(Billing.prices(), &price/1),
          seats: Billing.seats(server.id),
          # The seats a paid server lacks for its members: while any, it is limited as a
          # free one.
          seatsShort: Plans.seats_short(server),
          minSeats: Billing.min_seats(server),
          maxSeats: Billing.max_seats(),
          subscriptions:
            server.id
            |> Billing.list_subscriptions()
            |> Enum.map(&subscription(&1, me.id, server))
        }
      end

    json(conn, %{data: data})
  end

  # POST /api/servers/:server_id/billing/checkout  {"cycle": "monthly" | "yearly", "seats": 25}
  # Answers with the provider's page to pay on (`url`).
  def checkout(conn, params) do
    attrs = %{cycle: params["cycle"], seats: seats(params["seats"]), currency: params["currency"]}

    case Billing.start_checkout(conn.assigns.server, conn.assigns.current_user, attrs) do
      {:ok, %Subscription{} = created} ->
        conn
        |> put_status(:created)
        |> json(%{
          data: %{
            url: created.checkout_url,
            subscription: subscription(created, conn.assigns.current_user.id, conn.assigns.server)
          }
        })

      {:error, :unavailable} ->
        conn |> put_status(:not_found) |> json(%{error: "billing_unavailable"})

      {:error, :forbidden} ->
        conn |> put_status(:forbidden) |> json(%{error: "insufficient permissions"})

      {:error, :legacy} ->
        conn |> put_status(:unprocessable_entity) |> json(%{error: "legacy_server"})

      {:error, :owner_starts} ->
        conn |> put_status(:forbidden) |> json(%{error: "owner_starts"})

      {:error, :no_price} ->
        conn |> put_status(:unprocessable_entity) |> json(%{error: "no_price"})

      {:error, {:invalid_seats, min, max}} ->
        conn
        |> put_status(:unprocessable_entity)
        |> json(%{error: "invalid_seats", min: min, max: max})

      {:error, _provider_or_changeset} ->
        conn |> put_status(:bad_gateway) |> json(%{error: "payment_provider_unavailable"})
    end
  end

  # POST /api/servers/:server_id/billing/subscriptions/:id/sync
  # Asks the provider what state the subscription is in (the app calls it when the payer
  # comes back from the checkout). For whoever pays it, and for the server's owner.
  def sync(conn, %{"id" => id}) do
    server = conn.assigns.server
    me = conn.assigns.current_user

    case Billing.get_subscription(id) do
      %Subscription{server_id: server_id} = found when server_id == server.id ->
        if found.payer_id == me.id or server.owner_id == me.id do
          case Billing.sync(found) do
            {:ok, synced} ->
              json(conn, %{data: subscription(synced, me.id, server)})

            {:error, _} ->
              conn |> put_status(:bad_gateway) |> json(%{error: "payment_provider_unavailable"})
          end
        else
          conn |> put_status(:forbidden) |> json(%{error: "insufficient permissions"})
        end

      _ ->
        conn |> put_status(:not_found) |> json(%{error: "not found"})
    end
  end

  # DELETE /api/servers/:server_id/billing/subscriptions/:id
  # Whoever pays stops the renewal. The seats stay until the end of the period already paid.
  def cancel(conn, %{"id" => id}) do
    server = conn.assigns.server
    me = conn.assigns.current_user

    case Billing.get_subscription(id) do
      %Subscription{server_id: server_id} = found when server_id == server.id ->
        case Billing.cancel(found, me) do
          {:ok, cancelled} ->
            json(conn, %{data: subscription(cancelled, me.id, server)})

          {:error, :forbidden} ->
            conn |> put_status(:forbidden) |> json(%{error: "insufficient permissions"})

          {:error, :not_active} ->
            conn |> put_status(:unprocessable_entity) |> json(%{error: "subscription_not_active"})

          {:error, _} ->
            conn |> put_status(:bad_gateway) |> json(%{error: "payment_provider_unavailable"})
        end

      _ ->
        conn |> put_status(:not_found) |> json(%{error: "not found"})
    end
  end

  defp seats(n) when is_integer(n), do: n

  defp seats(n) when is_binary(n) do
    case Integer.parse(n) do
      {seats, ""} -> seats
      _ -> nil
    end
  end

  defp seats(_), do: nil

  defp price(p), do: %{cycle: p.cycle, currency: p.currency, amountCents: p.amount_cents}

  defp subscription(%Subscription{} = s, viewer_id, server) do
    %{
      id: s.id,
      payerId: s.payer_id,
      # Loaded for the list; the payer's own answer needs no name.
      payerName: if(Ecto.assoc_loaded?(s.payer) and s.payer, do: s.payer.display_name),
      mine: s.payer_id == viewer_id,
      # Paid by someone other than the server's owner (docs/hosting-plans.md, section 5).
      supporter: s.payer_id != server.owner_id,
      seats: s.seats,
      cycle: s.cycle,
      currency: s.currency,
      amountCents: s.amount_cents,
      status: s.status,
      # Whether its seats count for the server now.
      counts: Billing.counts?(s),
      paidUntil: s.paid_until,
      cancelledAt: s.cancelled_at
    }
  end
end
