defmodule Dissonance.Billing.Notices do
  @moduledoc """
  What a person is told about the hosting plan of a server (docs/hosting-plans.md,
  section 6), in the app (an inbox item of kind `billing`) and by e-mail:

    * `payment_failed/1`: a renewal's charge failed. To whoever pays, at each attempt.
    * `trial_ending/1`: the trial ends within a day. To the owner, once.
    * `back_to_free/1`: the server is on the free plan again, because the trial or the
      paid seats ended. To the owner. Nothing was deleted, and the notice says so.
    * `supporter_ended/2`: the seats a supporter paid for ended, and the server is still
      paid. To the owner, with the seats the server has now.
    * `seats_kept/3`: the server passed to another person, and the former owner still pays
      seats of it. To the new owner: those seats are not theirs.

  The inbox item's `data` is `%{notice, serverId, serverName}`, with `endsAt` for the
  trial and for the seats kept, and `seats` and `name` (who pays or paid) for the last
  two. A notice never fails what caused it: whatever goes wrong here is logged.
  """

  alias Dissonance.Accounts.User
  alias Dissonance.Billing.Subscription
  alias Dissonance.Repo
  alias Dissonance.Servers.Server

  require Logger

  @doc "A renewal's charge failed: tells whoever pays the subscription."
  def payment_failed(%Subscription{payer_id: payer_id, server_id: server_id})
      when is_binary(payer_id) and is_binary(server_id) do
    with %Server{} = server <- Repo.get(Server, server_id) do
      tell(payer_id, "payment_failed", :billing_payment_failed, server, %{})
    end

    :ok
  end

  def payment_failed(_), do: :ok

  @doc "The trial ends within a day: tells the owner."
  def trial_ending(%Server{} = server) do
    tell(server.owner_id, "trial_ending", :billing_trial_ending, server, %{
      endsAt: server.trial_ends_at
    })
  end

  @doc "The server is on the free plan again: tells the owner."
  def back_to_free(%Server{} = server) do
    tell(server.owner_id, "back_to_free", :billing_back_to_free, server, %{})
  end

  @doc """
  The seats a supporter paid for ended (`ended`), and the server is still paid: tells
  the owner, with the seats the server has now.
  """
  def supporter_ended(%Server{} = server, %Subscription{} = ended) do
    tell(server.owner_id, "supporter_ended", :billing_supporter_ended, server, %{
      seats: server.seats || 0,
      name: person_name(ended.payer_id)
    })
  end

  @doc """
  The server passed to `server.owner_id`, and the former owner still pays `subscriptions`
  of it: tells the new owner whose seats those are, how many, and until when at least.
  """
  def seats_kept(%Server{} = server, former_owner_id, subscriptions) do
    until =
      subscriptions
      |> Enum.map(& &1.paid_until)
      |> Enum.reject(&is_nil/1)
      |> Enum.min(DateTime, fn -> nil end)

    tell(server.owner_id, "seats_kept", :billing_seats_kept, server, %{
      seats: subscriptions |> Enum.map(& &1.seats) |> Enum.sum(),
      name: person_name(former_owner_id),
      endsAt: until
    })
  end

  # Who pays, by name; nil for someone whose account is gone.
  defp person_name(nil), do: nil

  defp person_name(user_id) do
    case Repo.get(User, user_id) do
      %User{} = user -> user.display_name || user.username
      nil -> nil
    end
  end

  defp tell(nil, _notice, _mail, _server, _extra), do: :ok

  defp tell(user_id, notice, mail, %Server{} = server, extra) do
    data = Map.merge(%{notice: notice, serverId: server.id, serverName: server.name}, extra)
    Dissonance.Inbox.push([user_id], "billing", data)
    in_background(fn -> mail(user_id, mail, server, extra) end)
    :ok
  rescue
    error ->
      Logger.warning("[Billing] notice #{notice} not delivered: #{Exception.message(error)}")
      :ok
  end

  defp mail(user_id, kind, server, extra) do
    case Repo.get(User, user_id) do
      %User{email: email} = user when is_binary(email) and email != "" ->
        name = user.display_name || user.username || ""

        Dissonance.Mail.deliver(
          kind,
          %{
            to: {name, email},
            name: name,
            server: server.name,
            link: server_url(server),
            ends_at: extra[:endsAt],
            seats: extra[:seats],
            person: extra[:name]
          },
          user_id: user.id
        )

      _ ->
        :ok
    end
  end

  defp server_url(%Server{id: id}) do
    base =
      Application.get_env(:dissonance, :public_url, "http://localhost:5173")
      |> String.trim_trailing("/")

    "#{base}/app/servers/#{id}"
  end

  # E-mail takes a moment and can fail: never in the way of what caused the notice.
  defp in_background(fun) do
    if Application.get_env(:dissonance, :mail_async, true) do
      {:ok, _} = Task.Supervisor.start_child(Dissonance.TaskSupervisor, fun)
    else
      # Tests: inline, so nothing runs after the test (and its DB sandbox) is gone.
      fun.()
    end
  end
end
