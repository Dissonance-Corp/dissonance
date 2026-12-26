defmodule Dissonance.BillingNoticesTest do
  @moduledoc """
  What people are told about a server's hosting plan (docs/hosting-plans.md, section 6):
  in the inbox and by e-mail.
  """

  # Not async: turns billing on and swaps the provider for the whole application.
  use DissonanceWeb.ConnCase, async: false

  import Ecto.Query, only: [from: 2]
  import Swoosh.TestAssertions

  alias Dissonance.Accounts.User
  alias Dissonance.{Billing, Inbox, Plans, Servers}
  alias Dissonance.Billing.{FakeProvider, Lifecycle, Webhooks}
  alias Dissonance.Inbox.Item
  alias Dissonance.Servers.Server

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "notice_#{n}@example.com",
      google_sub: "notice_sub_#{n}",
      display_name: name
    })
    |> Repo.insert!()
  end

  defp put_env(key, value) do
    before = Application.get_env(:dissonance, key)
    Application.put_env(:dissonance, key, value)

    on_exit(fn ->
      if before == nil,
        do: Application.delete_env(:dissonance, key),
        else: Application.put_env(:dissonance, key, before)
    end)
  end

  defp reload(%Server{id: id}), do: Repo.get!(Server, id)

  defp trial_ends_in(server, seconds) do
    at = DateTime.utc_now() |> DateTime.add(seconds, :second) |> DateTime.truncate(:second)
    Repo.update_all(from(s in Server, where: s.id == ^server.id), set: [trial_ends_at: at])
    reload(server)
  end

  # The person's billing notices, oldest first, as their apps receive them.
  defp notices(user) do
    Repo.all(
      from(i in Item,
        where: i.user_id == ^user.id and i.kind == "billing",
        order_by: i.inserted_at
      )
    )
    |> Enum.map(&Inbox.serialize/1)
  end

  defp subscribe(server, owner, seats) do
    {:ok, subscription} =
      Billing.start_checkout(reload(server), owner, %{cycle: "monthly", seats: seats})

    FakeProvider.pay(subscription.id)
    {:ok, subscription} = Billing.sync(subscription)
    subscription
  end

  defp hook(conn, body) do
    conn
    |> put_req_header("content-type", "application/json")
    |> put_req_header("x-fake-secret", "fake-secret")
    |> post("/api/webhooks/abacatepay", Jason.encode!(body))
  end

  setup do
    start_supervised!(FakeProvider)
    put_env(Plans, billing: true)
    put_env(:billing_provider, FakeProvider)
    put_env(:public_url, "https://chat.test")

    %{owner: insert_user("Dona")}
  end

  describe "the day before a trial ends" do
    setup %{owner: owner} do
      {:ok, server} = Servers.create_server(owner, %{name: "Casa"}, trial: true)
      %{server: server}
    end

    test "the owner is told, in the inbox and by e-mail", %{owner: owner, server: server} do
      server = trial_ends_in(server, 12 * 3_600)
      Lifecycle.run_once()

      assert [notice] = notices(owner)
      assert notice.kind == "billing"

      assert %{
               "notice" => "trial_ending",
               "serverId" => id,
               "serverName" => "Casa",
               "endsAt" => ends
             } = notice.data

      assert id == server.id
      assert ends == DateTime.to_iso8601(server.trial_ends_at)

      assert_email_sent(fn email ->
        assert email.to == [{"Dona", owner.email}]
        assert email.subject == "O teste do seu servidor acaba amanhã"

        assert email.text_body =~
                 "O teste do servidor Casa acaba em #{Calendar.strftime(server.trial_ends_at, "%d/%m/%Y")}."

        assert email.text_body =~ "https://chat.test/app/servers/#{server.id}"
      end)
    end

    test "is told once", %{owner: owner, server: server} do
      trial_ends_in(server, 12 * 3_600)
      Lifecycle.run_once()
      Lifecycle.run_once()

      assert length(notices(owner)) == 1
      assert reload(server).trial_warned_at
    end

    test "not earlier than that", %{owner: owner, server: server} do
      trial_ends_in(server, 2 * 86_400)
      Lifecycle.run_once()

      assert notices(owner) == []
      assert_no_email_sent()
    end

    test "not for a server that already pays", %{owner: owner, server: server} do
      subscribe(server, owner, 5)
      trial_ends_in(server, 12 * 3_600)
      Lifecycle.run_once()

      assert notices(owner) == []
    end
  end

  describe "when a server goes back to the free plan" do
    test "because its trial ended: the owner is told nothing was deleted", %{owner: owner} do
      {:ok, server} = Servers.create_server(owner, %{name: "Casa"}, trial: true)
      trial_ends_in(server, -60)
      Lifecycle.run_once()

      assert reload(server).plan == "free"
      assert [%{data: %{"notice" => "back_to_free", "serverName" => "Casa"}}] = notices(owner)

      assert_email_sent(fn email ->
        assert email.subject == "Seu servidor voltou ao plano gratuito"
        assert email.text_body =~ "Nada foi apagado e ninguém foi removido."
      end)
    end

    test "because its paid seats ended", %{owner: owner} do
      {:ok, server} = Servers.create_server(owner, %{name: "Casa"})
      subscription = subscribe(server, owner, 5)
      {:ok, _} = Billing.cancel(subscription, owner)
      assert notices(owner) == []

      past = DateTime.utc_now() |> DateTime.add(-60, :second) |> DateTime.truncate(:second)

      Repo.update_all(from(s in Billing.Subscription, where: s.id == ^subscription.id),
        set: [paid_until: past]
      )

      Lifecycle.run_once()

      assert reload(server).plan == "free"
      assert [%{data: %{"notice" => "back_to_free"}}] = notices(owner)
    end

    test "is told to the owner of now, not to whoever paid", %{owner: owner} do
      {:ok, server} = Servers.create_server(owner, %{name: "Casa"})
      subscription = subscribe(server, owner, 5)

      heir = insert_user("Herdeira")
      {:ok, invite} = Servers.create_invite(reload(server), owner)
      {:ok, _} = Servers.consume_invite(invite.code, heir)
      {:ok, _} = Servers.transfer_ownership(reload(server), heir)

      FakeProvider.set(subscription.id, %{
        status: :cancelled,
        paid_until: ~U[2020-01-01 00:00:00Z]
      })

      {:ok, _} = Billing.sync(subscription)

      # Told first that the seats stayed with whoever paid them, then that they ended.
      assert Enum.map(notices(heir), & &1.data["notice"]) == ["seats_kept", "back_to_free"]
      assert notices(owner) == []
    end

    test "nothing is said when a server becomes paid, or stays as it is", %{owner: owner} do
      {:ok, server} = Servers.create_server(owner, %{name: "Casa"})
      subscribe(server, owner, 5)
      Billing.apply_to_server(server.id)
      Lifecycle.run_once()

      assert notices(owner) == []
      assert_no_email_sent()
    end
  end

  describe "when a renewal's charge fails" do
    setup %{owner: owner} do
      {:ok, server} = Servers.create_server(owner, %{name: "Casa"})
      %{server: server, subscription: subscribe(server, owner, 5)}
    end

    test "whoever pays is told, at each attempt", %{
      conn: conn,
      owner: owner,
      server: server,
      subscription: subscription
    } do
      for n <- 1..2 do
        assert conn
               |> hook(%{
                 id: "log_fail_#{n}",
                 event: "subscription.payment_failed",
                 subscription: subscription.provider_subscription_id
               })
               |> response(200)
      end

      assert Webhooks.process_due() == 2

      assert [
               %{data: %{"notice" => "payment_failed", "serverId" => id}},
               %{data: %{"notice" => "payment_failed"}}
             ] = notices(owner)

      assert id == server.id

      assert_email_sent(fn email ->
        assert email.subject == "O pagamento das vagas do seu servidor falhou"
        assert email.text_body =~ "no servidor Casa não passou"
      end)

      # Still paid: the provider is trying again.
      assert reload(server).plan == "paid"
    end

    test "an attempt's event sent twice is one notice", %{
      conn: conn,
      owner: owner,
      subscription: subscription
    } do
      event = %{
        id: "log_fail",
        event: "subscription.payment_failed",
        subscription: subscription.provider_subscription_id
      }

      assert conn |> hook(event) |> response(200)
      assert Webhooks.process_due() == 1
      assert conn |> hook(event) |> response(200)
      assert Webhooks.process_due() == 0

      assert length(notices(owner)) == 1
    end

    test "other events tell nobody anything", %{
      conn: conn,
      owner: owner,
      subscription: subscription
    } do
      FakeProvider.set(subscription.id, %{
        paid_until:
          DateTime.add(DateTime.utc_now(), 40 * 86_400, :second) |> DateTime.truncate(:second)
      })

      assert conn
             |> hook(%{
               id: "log_ok",
               event: "subscription.renewed",
               subscription: subscription.provider_subscription_id
             })
             |> response(200)

      assert Webhooks.process_due() == 1

      assert notices(owner) == []
      assert_no_email_sent()
    end
  end

  describe "the e-mails" do
    test "exist in Portuguese and in English, with the server's name and a button to it" do
      for kind <- [:billing_payment_failed, :billing_trial_ending, :billing_back_to_free],
          lang <- ["pt-BR", "en"] do
        email =
          Dissonance.Mail.Template.build(kind, %{
            to: {"Dona", "dona@example.com"},
            name: "Dona",
            lang: lang,
            server: "Casa <b>",
            link: "https://chat.test/app/servers/s1",
            ends_at: ~U[2026-11-24 22:00:00Z]
          })

        assert email.subject != ""
        assert email.text_body =~ "Casa <b>"
        # The name is the owner's to choose: it is escaped in the HTML.
        assert email.html_body =~ "Casa &lt;b&gt;"
        refute email.html_body =~ "Casa <b>"
        assert email.html_body =~ "https://chat.test/app/servers/s1"
        refute email.text_body =~ "%{"
      end
    end
  end
end
