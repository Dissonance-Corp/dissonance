defmodule Dissonance.BillingSupportersTest do
  @moduledoc """
  Supporters (docs/hosting-plans.md, section 5): members who help pay for the server they
  are in. It pays the bill and unlocks nothing. Only the owner makes a server a paid one;
  and seats that don't cover the members don't buy the paid plan.
  """

  # Not async: turns billing on and swaps the provider for the whole application.
  use DissonanceWeb.ConnCase, async: false

  import Ecto.Query, only: [from: 2]
  import Swoosh.TestAssertions

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.{Billing, Inbox, Plans, Servers}
  alias Dissonance.Billing.{FakeProvider, Lifecycle, Subscription}
  alias Dissonance.Inbox.Item
  alias Dissonance.Servers.Server

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "supporter_#{n}@example.com",
      google_sub: "supporter_sub_#{n}",
      display_name: name
    })
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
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

  defp join(server, user) do
    {:ok, invite} =
      Servers.create_invite(reload(server), Repo.get!(User, reload(server).owner_id))

    {:ok, _} = Servers.consume_invite(invite.code, user)
    user
  end

  defp reload(%Server{id: id}), do: Repo.get!(Server, id)
  defp reload(%Subscription{id: id}), do: Repo.get!(Subscription, id)

  # Buys and pays: the subscription comes back active.
  defp subscribe(
         server,
         payer,
         seats,
         paid_until \\ DateTime.add(DateTime.utc_now(), 30 * 86_400, :second)
       ) do
    {:ok, subscription} =
      Billing.start_checkout(reload(server), payer, %{cycle: "monthly", seats: seats})

    FakeProvider.pay(subscription.id, paid_until)
    {:ok, subscription} = Billing.sync(subscription)
    subscription
  end

  # Its paid period is over, and the minute's tick ran.
  defp let_end(subscription) do
    past = DateTime.utc_now() |> DateTime.add(-60, :second) |> DateTime.truncate(:second)

    Repo.update_all(from(s in Subscription, where: s.id == ^subscription.id),
      set: [paid_until: past]
    )

    Lifecycle.run_once()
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

  defp member_ids(server) do
    Repo.all(
      from(m in Dissonance.Servers.ServerMember,
        where: m.server_id == ^server.id,
        select: m.user_id
      )
    )
  end

  setup do
    start_supervised!(FakeProvider)
    put_env(Plans, billing: true)
    put_env(:billing_provider, FakeProvider)
    put_env(:public_url, "https://chat.test")

    owner = insert_user("Dona")
    {:ok, server} = Servers.create_server(owner, %{name: "Casa"})
    supporter = join(server, insert_user("Apoiadora"))
    %{owner: owner, supporter: supporter, server: server}
  end

  describe "a member buying seats" do
    test "is not for a server that is not paid yet: only its owner makes it so", %{
      owner: owner,
      supporter: supporter,
      server: server
    } do
      # A paid server's member limit is its seats: the first purchase decides how many
      # people fit, and the owner could not cancel another person's.
      for plan <- ["free", "trial"] do
        {:ok, unpaid} = Plans.set_plan(reload(server), plan)

        assert Billing.owner_starts?(unpaid, supporter)
        refute Billing.can_buy?(unpaid, supporter)
        assert Billing.can_buy?(unpaid, owner)

        assert Billing.start_checkout(unpaid, supporter, %{cycle: "monthly", seats: 2}) ==
                 {:error, :owner_starts}
      end

      assert Repo.aggregate(Subscription, :count) == 0

      subscribe(server, owner, 2)
      refute Billing.owner_starts?(reload(server), supporter)
      assert Billing.can_buy?(reload(server), supporter)
    end

    test "adds to the owner's seats, which stay as they are", %{
      owner: owner,
      supporter: supporter,
      server: server
    } do
      theirs = subscribe(server, owner, 2)
      subscribe(server, supporter, 3)

      assert %Server{plan: "paid", seats: 5} = reload(server)
      assert %Subscription{status: "active", seats: 2} = reload(theirs)
    end

    test "needs a seat for every member not covered yet, like the owner's purchase", %{
      owner: owner,
      supporter: supporter,
      server: server
    } do
      # Four members, and of the owner's seats only two are left.
      subscribe(server, owner, 2)
      ending = subscribe(server, owner, 2)
      for name <- ["Outro", "Mais um"], do: join(server, insert_user(name))
      {:ok, _} = Billing.cancel(ending, owner)
      let_end(ending)

      assert Billing.start_checkout(reload(server), supporter, %{cycle: "monthly", seats: 1}) ==
               {:error, {:invalid_seats, 2, Billing.max_seats()}}

      assert {:ok, _} =
               Billing.start_checkout(reload(server), supporter, %{cycle: "monthly", seats: 2})
    end

    test "is one seat at least on a server whose members all have one", %{
      owner: owner,
      supporter: supporter,
      server: server
    } do
      subscribe(server, owner, 2)

      assert {:ok, _} =
               Billing.start_checkout(reload(server), supporter, %{cycle: "monthly", seats: 1})
    end

    test "is not for a guest from another instance, nor for a legacy server", %{
      owner: owner,
      supporter: supporter,
      server: server
    } do
      guest =
        insert_user("Convidado")
        |> Ecto.Changeset.change(
          home_domain: "b.example",
          home_user_id: Ecto.UUID.generate(),
          username: "convidado@b.example"
        )
        |> Repo.update!()

      {:ok, _} = Servers.add_member(server, guest)
      subscribe(server, owner, 3)

      assert Billing.can_buy?(reload(server), supporter)
      refute Billing.can_buy?(reload(server), guest)

      assert Billing.start_checkout(reload(server), guest, %{cycle: "monthly", seats: 3}) ==
               {:error, :forbidden}

      {:ok, legacy} = Plans.set_plan(reload(server), "legacy")

      for payer <- [owner, supporter] do
        refute Billing.can_buy?(legacy, payer)

        assert Billing.start_checkout(legacy, payer, %{cycle: "monthly", seats: 3}) ==
                 {:error, :legacy}
      end
    end

    test "unlocks nothing for the one who pays: the limits are the server's", %{
      owner: owner,
      supporter: supporter,
      server: server
    } do
      subscribe(server, owner, 2)
      subscribe(server, supporter, 2)

      # Their other server is as free as before.
      {:ok, other} = Servers.create_server(supporter, %{name: "Outra"})
      assert reload(other).plan == "free"
      assert Plans.limit(reload(other), :members) == 10
    end
  end

  describe "a member's checkout paid when the server is no longer paid" do
    test "does not make it paid: its seats count once the owner pays again", %{
      owner: owner,
      supporter: supporter,
      server: server
    } do
      mine = subscribe(server, owner, 2)

      # Made while the server was paid, and left unpaid.
      {:ok, pending} =
        Billing.start_checkout(reload(server), supporter, %{cycle: "yearly", seats: 2})

      {:ok, _} = Billing.cancel(mine, owner)
      let_end(mine)
      assert %Server{plan: "free", seats: 0} = reload(server)
      told = notices(owner)

      # Paid now, it would have made the server a paid one with room for two, for a year.
      FakeProvider.pay(pending.id)
      assert {:ok, %Subscription{status: "active"}} = Billing.sync(pending)

      assert %Server{plan: "free"} = reload(server)
      assert Plans.limit(reload(server), :members) == 10
      assert notices(owner) == told

      # The owner buys again (one seat is enough: the other member has the supporter's).
      assert Billing.min_seats(reload(server)) == 1
      subscribe(server, owner, 1)
      assert %Server{plan: "paid", seats: 3} = reload(server)
    end
  end

  describe "seats that don't cover the members" do
    # Four members; the owner pays three seats in one subscription and one in another.
    setup %{owner: owner, server: server} do
      three = subscribe(server, owner, 3)
      one = subscribe(server, owner, 1)
      others = for name <- ["Terceira", "Quarto"], do: join(server, insert_user(name))
      %{three: three, one: one, others: others}
    end

    test "don't buy the paid plan: the server is limited as a free one, with nothing removed",
         %{owner: owner, server: server, three: three} do
      assert Plans.seats_short(reload(server)) == 0
      assert Plans.limits(reload(server)) == %{members: 10}

      # The larger subscription ends: one seat for four members.
      {:ok, _} = Billing.cancel(three, owner)
      let_end(three)

      assert %Server{plan: "paid", seats: 1} = reload(server)
      assert Plans.seats_short(reload(server)) == 3
      assert Plans.limits(reload(server)) == Plans.limits(%Server{plan: "free"})
      assert Plans.limit(reload(server), :text_channels) == 3
      refute Plans.allows?(reload(server), :clips)
      assert length(member_ids(server)) == 4
    end

    test "are the free plan's for GIF searches too", %{
      owner: owner,
      three: three,
      others: [third | _]
    } do
      assert Plans.gif_searches_per_day(third.id) == nil

      {:ok, _} = Billing.cancel(three, owner)
      let_end(three)

      assert Plans.gif_searches_per_day(third.id) == 20
    end

    test "buy it again the moment they cover everyone: more seats, or fewer members", %{
      owner: owner,
      supporter: supporter,
      server: server,
      three: three,
      others: [third, fourth]
    } do
      {:ok, _} = Billing.cancel(three, owner)
      let_end(three)
      assert Plans.seats_short(reload(server)) == 3

      # Someone leaves: two seats are missing now, and that is the least a purchase takes.
      {:ok, _} = Servers.remove_member(reload(server), fourth)
      assert Plans.seats_short(reload(server)) == 2
      assert Billing.min_seats(reload(server)) == 2

      # A supporter may be the one who covers them.
      subscribe(server, supporter, 2)
      assert %Server{plan: "paid", seats: 3} = reload(server)
      assert Plans.seats_short(reload(server)) == 0
      assert Plans.limits(reload(server)) == %{members: 10}
      assert third.id in member_ids(server)
    end

    test "is what a checkout paid after the server grew ends up with", %{owner: owner} do
      {:ok, server} = Servers.create_server(owner, %{name: "Depois"})

      # Asked for when the server had one member.
      {:ok, pending} =
        Billing.start_checkout(reload(server), owner, %{cycle: "monthly", seats: 1})

      for name <- ["Uma", "Duas"], do: join(server, insert_user(name))

      FakeProvider.pay(pending.id)
      {:ok, _} = Billing.sync(pending)

      assert %Server{plan: "paid", seats: 1} = reload(server)
      assert Plans.seats_short(reload(server)) == 2
      assert Plans.limit(reload(server), :text_channels) == 3
      # As a free server, it still takes people up to the free plan's limit.
      assert Plans.check(reload(server), :members, 3) == :ok
    end

    test "nothing of this where the instance has no plans", %{
      owner: owner,
      server: server,
      three: three
    } do
      {:ok, _} = Billing.cancel(three, owner)
      let_end(three)
      Application.put_env(:dissonance, Plans, billing: false)

      assert Plans.seats_short(reload(server)) == 0
      assert Plans.limits(reload(server)) == %{}
    end
  end

  describe "who supports a server" do
    test "is whoever pays seats that count, other than its owner", %{
      owner: owner,
      supporter: supporter,
      server: server
    } do
      assert Billing.supporter_ids(reload(server)) == MapSet.new()

      subscribe(server, owner, 2)
      assert Billing.supporter_ids(reload(server)) == MapSet.new()

      subscription = subscribe(server, supporter, 1)
      assert Billing.supporter_ids(reload(server)) == MapSet.new([supporter.id])

      # Cancelled, with paid time left: still a supporter. Over: no longer.
      {:ok, _} = Billing.cancel(subscription, supporter)
      assert Billing.supporter_ids(reload(server)) == MapSet.new([supporter.id])

      let_end(subscription)
      assert Billing.supporter_ids(reload(server)) == MapSet.new()
    end

    test "is nobody where the instance has no plans", %{
      owner: owner,
      supporter: supporter,
      server: server
    } do
      subscribe(server, owner, 2)
      subscribe(server, supporter, 2)
      Application.put_env(:dissonance, Plans, billing: false)

      assert Billing.supporter_ids(reload(server)) == MapSet.new()
    end

    test "is shown to the other members, in the server's member list", %{
      conn: conn,
      owner: owner,
      supporter: supporter,
      server: server
    } do
      subscribe(server, owner, 2)
      subscribe(server, supporter, 1)

      members =
        conn
        |> as(owner)
        |> get(~p"/api/servers/#{server.id}")
        |> json_response(200)
        |> get_in(["data", "members"])

      assert Map.new(members, &{&1["userId"], &1["supporter"]}) ==
               %{owner.id => false, supporter.id => true}
    end

    test "and in the list of who pays, where any member may buy", %{
      conn: conn,
      owner: owner,
      supporter: supporter,
      server: server
    } do
      subscribe(server, owner, 2)
      subscribe(server, supporter, 1)

      data =
        conn
        |> as(supporter)
        |> get(~p"/api/servers/#{server.id}/billing")
        |> json_response(200)
        |> Map.fetch!("data")

      assert data["canBuy"] == true
      assert data["seats"] == 3

      assert Enum.sort_by(data["subscriptions"], & &1["seats"])
             |> Enum.map(&Map.take(&1, ~w(payerName mine supporter seats))) ==
               [
                 %{"payerName" => "Apoiadora", "mine" => true, "supporter" => true, "seats" => 1},
                 %{"payerName" => "Dona", "mine" => false, "supporter" => false, "seats" => 2}
               ]
    end

    test "a member gets the page to pay on, once the server is paid", %{
      conn: conn,
      owner: owner,
      supporter: supporter,
      server: server
    } do
      assert conn
             |> as(supporter)
             |> post(~p"/api/servers/#{server.id}/billing/checkout", %{cycle: "monthly", seats: 2})
             |> json_response(403) == %{"error" => "owner_starts"}

      subscribe(server, owner, 2)

      body =
        conn
        |> as(supporter)
        |> post(~p"/api/servers/#{server.id}/billing/checkout", %{cycle: "monthly", seats: 2})
        |> json_response(201)

      assert body["data"]["url"] =~ "https://"

      assert %{"mine" => true, "supporter" => true, "status" => "pending"} =
               body["data"]["subscription"]
    end
  end

  describe "cancelling" do
    test "is for the supporter, not for the owner of the server", %{
      owner: owner,
      supporter: supporter,
      server: server
    } do
      subscribe(server, owner, 2)
      subscription = subscribe(server, supporter, 2)

      assert Billing.cancel(subscription, owner) == {:error, :forbidden}
      assert {:ok, %Subscription{status: "cancelled"}} = Billing.cancel(subscription, supporter)
      # The seats stay until the end of the period already paid.
      assert %Server{plan: "paid", seats: 4} = reload(server)
    end
  end

  describe "a supporter who is no longer in the server" do
    test "left: the renewal stops, and the seats stay until the end of the paid period", %{
      owner: owner,
      supporter: supporter,
      server: server
    } do
      subscribe(server, owner, 2)
      subscription = subscribe(server, supporter, 3)

      {:ok, _} = Servers.remove_member(reload(server), supporter)
      Lifecycle.run_once()

      assert %Subscription{status: "cancelled", cancelled_at: %DateTime{}} = reload(subscription)
      assert subscription.provider_subscription_id in FakeProvider.cancelled()
      assert %Server{plan: "paid", seats: 5} = reload(server)

      let_end(subscription)
      assert %Subscription{status: "ended"} = reload(subscription)
      assert %Server{plan: "paid", seats: 2} = reload(server)
    end

    test "kicked or banned: the same", %{owner: owner, server: server} do
      owner_member = Servers.get_membership(reload(server), owner)
      # Room for one more person than it has.
      subscribe(server, owner, 3)

      for remove <- [&Servers.kick_member/2, &Servers.ban_member/2] do
        person = join(server, insert_user("Passageira"))
        subscription = subscribe(server, person, Billing.min_seats(reload(server)))

        {:ok, _} = remove.(Servers.get_membership(reload(server), person), owner_member)
        Lifecycle.run_once()

        assert %Subscription{status: "cancelled"} = reload(subscription)
      end
    end

    test "account gone: the same", %{owner: owner, supporter: supporter, server: server} do
      subscribe(server, owner, 2)
      subscription = subscribe(server, supporter, 2)

      Repo.delete!(supporter)
      Lifecycle.run_once()

      assert %Subscription{status: "cancelled", payer_id: nil} = reload(subscription)
    end

    test "paid a checkout after leaving: it stops at the first renewal", %{
      owner: owner,
      supporter: supporter,
      server: server
    } do
      subscribe(server, owner, 2)

      {:ok, pending} =
        Billing.start_checkout(reload(server), supporter, %{cycle: "monthly", seats: 2})

      {:ok, _} = Servers.remove_member(reload(server), supporter)

      FakeProvider.pay(pending.id)
      {:ok, _} = Billing.sync(pending)
      Lifecycle.run_once()

      assert %Subscription{status: "cancelled"} = reload(pending)
      # What was paid is honoured.
      assert %Server{plan: "paid", seats: 4} = reload(server)
    end

    test "is tried again when the provider can't be told", %{
      owner: owner,
      supporter: supporter,
      server: server
    } do
      subscribe(server, owner, 2)
      subscription = subscribe(server, supporter, 2)
      {:ok, _} = Servers.remove_member(reload(server), supporter)

      FakeProvider.fail(:unreachable)
      assert Billing.cancel_departed() == 0
      assert %Subscription{status: "active"} = reload(subscription)

      FakeProvider.fail(nil)
      assert Billing.cancel_departed() == 1
      assert %Subscription{status: "cancelled"} = reload(subscription)
    end

    test "nothing stops for those who are still in it, nor twice", %{
      owner: owner,
      supporter: supporter,
      server: server
    } do
      mine = subscribe(server, owner, 2)
      theirs = subscribe(server, supporter, 1)

      assert Billing.cancel_departed() == 0
      assert %Subscription{status: "active"} = reload(mine)
      assert %Subscription{status: "active"} = reload(theirs)

      {:ok, _} = Servers.remove_member(reload(server), supporter)
      assert Billing.cancel_departed() == 1
      assert Billing.cancel_departed() == 0
      assert supporter.id not in member_ids(server)
    end
  end

  describe "when a supporter's seats end" do
    test "the owner is told, with the seats the server has now", %{
      owner: owner,
      supporter: supporter,
      server: server
    } do
      subscribe(server, owner, 2)
      subscription = subscribe(server, supporter, 3)
      {:ok, _} = Billing.cancel(subscription, supporter)
      assert notices(owner) == []

      let_end(subscription)

      assert [
               %{
                 kind: "billing",
                 data: %{
                   "notice" => "supporter_ended",
                   "serverId" => id,
                   "serverName" => "Casa",
                   "seats" => 2,
                   "name" => "Apoiadora"
                 }
               }
             ] = notices(owner)

      assert id == server.id
      assert notices(supporter) == []

      assert_email_sent(fn email ->
        assert email.to == [{"Dona", owner.email}]
        assert email.subject == "As vagas de um apoiador do seu servidor acabaram"
        assert email.text_body =~ "As vagas que Apoiadora pagava no servidor Casa acabaram."
        assert email.text_body =~ "Vagas pagas agora: 2."
      end)
    end

    test "and they were the last: the owner is told the server is free again, once", %{
      owner: owner,
      supporter: supporter,
      server: server
    } do
      # The owner's own seats ended first: the supporter's keep the server paid.
      mine = subscribe(server, owner, 2)
      subscription = subscribe(server, supporter, 2)
      {:ok, _} = Billing.cancel(mine, owner)
      let_end(mine)
      assert %Server{plan: "paid", seats: 2} = reload(server)

      {:ok, _} = Billing.cancel(subscription, supporter)
      let_end(subscription)

      assert reload(server).plan == "free"
      assert [%{data: %{"notice" => "back_to_free"}}] = notices(owner)
    end

    test "nothing is said when it is the owner's own seats that end", %{
      owner: owner,
      supporter: supporter,
      server: server
    } do
      mine = subscribe(server, owner, 2)
      subscribe(server, supporter, 2)
      {:ok, _} = Billing.cancel(mine, owner)

      let_end(mine)

      assert %Server{plan: "paid", seats: 2} = reload(server)
      assert notices(owner) == []
    end

    test "the owner's own seats ending: the supporter's never cap members below the free plan",
         %{owner: owner, supporter: supporter, server: server} do
      # 5 members, 5 seats each; the owner cancels theirs.
      for name <- ~w(C D E), do: join(server, insert_user(name))
      free_cap = Plans.limit(%Server{plan: "free"}, :members)
      assert free_cap > 5

      mine = subscribe(server, owner, 5)
      subscribe(server, supporter, 5)
      {:ok, _} = Billing.cancel(mine, owner)
      let_end(mine)

      assert %Server{plan: "paid", seats: 5} = paid = reload(server)
      assert Plans.limit(paid, :members) == free_cap
      assert Plans.check(paid, :members, 5) == :ok
    end

    test "a supporter whose account is gone has no name to give", %{
      owner: owner,
      supporter: supporter,
      server: server
    } do
      subscribe(server, owner, 2)
      subscription = subscribe(server, supporter, 1)
      Repo.delete!(supporter)
      Lifecycle.run_once()

      let_end(subscription)

      assert [%{data: %{"notice" => "supporter_ended", "name" => nil, "seats" => 2}}] =
               notices(owner)

      assert_email_sent(fn email ->
        assert email.text_body =~ "As vagas que um apoiador pagava no servidor Casa acabaram."
      end)
    end
  end

  describe "when the server passes to another person" do
    setup %{owner: owner, supporter: heir, server: server} do
      subscription = subscribe(server, owner, 2, ~U[2030-01-15 12:00:00Z])
      {:ok, _} = Servers.transfer_ownership(reload(server), heir)
      %{subscription: subscription, heir: heir}
    end

    test "every subscription goes on as it was: the former owner keeps paying, as a supporter", %{
      owner: former,
      heir: heir,
      server: server,
      subscription: subscription
    } do
      assert reload(server).owner_id == heir.id
      assert %Subscription{status: "active", payer_id: payer} = reload(subscription)
      assert payer == former.id
      assert %Server{plan: "paid", seats: 2} = reload(server)
      assert Billing.supporter_ids(reload(server)) == MapSet.new([former.id])

      # Still theirs alone to cancel.
      assert Billing.cancel(reload(subscription), heir) == {:error, :forbidden}
      assert {:ok, _} = Billing.cancel(reload(subscription), former)
    end

    test "the new owner is told whose seats those are, how many and until when", %{
      owner: former,
      heir: heir,
      server: server
    } do
      assert [
               %{
                 data: %{
                   "notice" => "seats_kept",
                   "serverId" => id,
                   "seats" => 2,
                   "name" => "Dona",
                   "endsAt" => "2030-01-15T12:00:00Z"
                 }
               }
             ] = notices(heir)

      assert id == server.id
      assert notices(former) == []

      assert_email_sent(fn email ->
        assert email.to == [{"Apoiadora", heir.email}]
        assert email.subject == "Quem paga as vagas do servidor que você recebeu"
        assert email.text_body =~ "Vagas pagas por Dona: 2, pagas até 15/01/2030 pelo menos."
      end)
    end

    test "the former owner leaving ends their seats at the end of the paid period", %{
      owner: former,
      heir: heir,
      server: server,
      subscription: subscription
    } do
      {:ok, _} = Servers.remove_member(reload(server), former)
      Lifecycle.run_once()

      assert %Subscription{status: "cancelled"} = reload(subscription)
      assert %Server{plan: "paid", seats: 2} = reload(server)

      let_end(subscription)
      assert reload(server).plan == "free"
      assert Enum.map(notices(heir), & &1.data["notice"]) == ["seats_kept", "back_to_free"]
    end
  end

  describe "when the server passes on and nobody pays" do
    test "the new owner is told nothing", %{owner: owner, supporter: heir, server: server} do
      {:ok, _} = Servers.transfer_ownership(reload(server), heir)

      assert notices(heir) == []
      assert notices(owner) == []
      assert_no_email_sent()
    end
  end

  describe "the e-mails" do
    test "exist in Portuguese and in English, with the names escaped" do
      for kind <- [:billing_supporter_ended, :billing_seats_kept], lang <- ["pt-BR", "en"] do
        email =
          Dissonance.Mail.Template.build(kind, %{
            to: {"Dona", "dona@example.com"},
            name: "Dona",
            lang: lang,
            server: "Casa",
            link: "https://chat.test/app/servers/s1",
            ends_at: ~U[2030-01-15 12:00:00Z],
            seats: 4,
            person: "Zé <b>"
          })

        assert email.subject != ""
        assert email.text_body =~ "Zé <b>"
        assert email.html_body =~ "Zé &lt;b&gt;"
        refute email.html_body =~ "Zé <b>"
        assert email.text_body =~ "4"
        refute email.text_body =~ "%{"
      end
    end
  end
end
