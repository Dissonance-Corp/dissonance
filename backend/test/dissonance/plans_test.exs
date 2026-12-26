defmodule Dissonance.PlansTest do
  @moduledoc "Hosting plans and their limits (docs/hosting-plans.md, step 1)."

  # Not async: turns billing on for the whole application.
  use Dissonance.DataCase, async: false

  alias Dissonance.Accounts.User
  alias Dissonance.{Channels, Emojis, Plans, Servers, Soundboard, Stickers}
  alias Dissonance.Plans.Plan
  alias Dissonance.Servers.Server

  defp insert_user(name \\ "Pessoa") do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "plans_#{n}@example.com",
      google_sub: "plans_sub_#{n}",
      display_name: name
    })
    |> Repo.insert!()
  end

  defp billing(on?) do
    before = Application.get_env(:dissonance, Plans)
    Application.put_env(:dissonance, Plans, billing: on?)

    on_exit(fn ->
      if before,
        do: Application.put_env(:dissonance, Plans, before),
        else: Application.delete_env(:dissonance, Plans)
    end)
  end

  defp new_server(owner \\ insert_user("Dona"), name \\ "Casa") do
    {:ok, server} = Servers.create_server(owner, %{name: name})
    server
  end

  # Joins through an invite, like a person does.
  defp join(server, user \\ insert_user()) do
    {:ok, invite} = Servers.create_invite(server, Repo.get!(User, server.owner_id))
    Servers.consume_invite(invite.code, user)
  end

  defp fill_members(server, total) do
    for _ <- (Plans.member_count(server.id) + 1)..total//1, do: {:ok, _} = join(server)
  end

  defp owner_membership(server),
    do: Servers.get_membership(server, Repo.get!(User, server.owner_id))

  defp set_free_limits(changes) do
    plan = Repo.get!(Plan, "free")
    plan |> Ecto.Changeset.change(limits: Map.merge(plan.limits, changes)) |> Repo.update!()
  end

  describe "with billing off" do
    setup do
      billing(false)
    end

    test "a new server is legacy, and no plan limits anything" do
      server = new_server()
      assert server.plan == "legacy"
      assert Plans.limits(server) == %{}
      assert Plans.name(server) == nil
      assert Plans.table() == %{}
    end

    test "even a server marked free is not limited" do
      {:ok, server} = Plans.set_plan(new_server(), "free")

      fill_members(server, 21)
      assert Plans.member_count(server.id) == 21

      for n <- 1..4,
          do:
            assert(
              {:ok, _} = Channels.create_channel(server, %{name: "canal-#{n}", type: "text"})
            )

      assert Emojis.max_emojis(server) == Emojis.max_emojis()

      assert Plans.cover(%{server | banner_from: "#111111", banner_to: "#222222"}) ==
               {"#111111", "#222222"}

      assert Plans.check_clips(server, [%{"expires" => "1d"}]) == :ok
    end

    test "a person can own any number of servers" do
      owner = insert_user()
      for n <- 1..5, do: new_server(owner, "Casa #{n}")
      assert Plans.check_owner(owner.id) == :ok
    end
  end

  describe "the plans table" do
    setup do
      billing(true)
    end

    test "comes with the free plan's limits; legacy and paid limit nothing" do
      table = Plans.table()

      assert table["free"] == %{
               members: 10,
               text_channels: 3,
               voice_channels: 3,
               messages_shown: 10_000,
               emojis: 10,
               stickers: 10,
               sounds: 10,
               gif_searches_per_day: 20,
               owned_servers: 3,
               custom_cover: false,
               clips: false
             }

      assert table["legacy"] == %{}
      assert table["paid"] == %{}
    end

    test "names it doesn't know and values of the wrong kind are left out" do
      set_free_limits(%{"members" => "many", "clips" => 1, "ponies" => 3, "emojis" => -1})
      free = Plans.table()["free"]

      refute Map.has_key?(free, :members)
      refute Map.has_key?(free, :clips)
      refute Map.has_key?(free, :emojis)
      assert free.stickers == 10
    end

    test "a change to the table applies to the next request" do
      server = new_server()
      assert Plans.limit(server, :members) == 10

      set_free_limits(%{"members" => 5})
      assert Plans.limit(server, :members) == 5
    end
  end

  describe "a free server" do
    setup do
      billing(true)
      %{server: new_server()}
    end

    test "is what a new server is", %{server: server} do
      assert server.plan == "free"
      assert Plans.name(server) == "free"
    end

    test "takes 10 members and refuses the 11th", %{server: server} do
      fill_members(server, 10)
      late = insert_user("Atrasado")

      assert join(server, late) == {:error, {:plan_limit, :members, 10}}
      refute Servers.member?(server, late)
      assert Plans.member_count(server.id) == 10
    end

    test "a refused join does not spend the invite", %{server: server} do
      fill_members(server, 10)
      {:ok, invite} = Servers.create_invite(server, Repo.get!(User, server.owner_id), max_uses: 1)

      assert {:error, {:plan_limit, :members, 10}} =
               Servers.consume_invite(invite.code, insert_user())

      assert Servers.get_invite_by_code(invite.code).uses == 0
    end

    test "has room again when someone leaves", %{server: server} do
      fill_members(server, 9)
      leaving = insert_user("De saída")
      {:ok, _} = join(server, leaving)
      assert {:error, {:plan_limit, :members, 10}} = join(server)

      Servers.remove_member(server, leaving)
      assert {:ok, _} = join(server)
    end

    test "a platform admin inside hidden takes nobody's place", %{server: server} do
      fill_members(server, 9)
      hidden = insert_user("Equipe")

      %Dissonance.Servers.ServerMember{hidden: true}
      |> Dissonance.Servers.ServerMember.changeset(%{
        server_id: server.id,
        user_id: hidden.id,
        joined_at: DateTime.truncate(DateTime.utc_now(), :second)
      })
      |> Repo.insert!()

      assert Plans.member_count(server.id) == 9
      assert {:ok, _} = join(server)
    end

    test "has 3 text channels, counting the one it starts with", %{server: server} do
      assert Plans.channel_count(server.id, "text") == 1
      assert {:ok, _} = Channels.create_channel(server, %{name: "dois", type: "text"})
      assert {:ok, _} = Channels.create_channel(server, %{name: "tres", type: "text"})

      assert Channels.create_channel(server, %{name: "quatro", type: "text"}) ==
               {:error, {:plan_limit, :text_channels, 3}}

      # Without a type it is a text channel.
      assert Channels.create_channel(server, %{name: "quatro"}) ==
               {:error, {:plan_limit, :text_channels, 3}}
    end

    test "has 3 voice channels, counted apart from the text ones", %{server: server} do
      for n <- 1..2,
          do: {:ok, _} = Channels.create_channel(server, %{name: "texto-#{n}", type: "text"})

      for n <- 1..3,
          do:
            assert({:ok, _} = Channels.create_channel(server, %{name: "voz-#{n}", type: "voice"}))

      assert Channels.create_channel(server, %{name: "voz-4", type: "voice"}) ==
               {:error, {:plan_limit, :voice_channels, 3}}
    end

    test "polls channels are not counted", %{server: server} do
      for n <- 1..2,
          do: {:ok, _} = Channels.create_channel(server, %{name: "texto-#{n}", type: "text"})

      assert {:ok, _} = Channels.create_channel(server, %{name: "enquetes", type: "polls"})
    end

    test "has room for a channel again when one is deleted", %{server: server} do
      {:ok, _} = Channels.create_channel(server, %{name: "dois", type: "text"})
      {:ok, third} = Channels.create_channel(server, %{name: "tres", type: "text"})
      assert {:error, _} = Channels.create_channel(server, %{name: "quatro", type: "text"})

      {:ok, _} = Channels.delete_channel(third)
      assert {:ok, _} = Channels.create_channel(server, %{name: "quatro", type: "text"})
    end

    test "has 10 emojis, 10 stickers and 10 sounds", %{server: server} do
      owner = owner_membership(server)

      assert Emojis.max_emojis(server) == 10
      assert Emojis.max_emojis(server.id) == 10
      assert Stickers.max_stickers(server) == 10
      assert Soundboard.max_sounds(server) == 10

      for n <- 1..10 do
        assert {:ok, _} =
                 Emojis.create_emoji(server.id, owner, %{
                   "name" => "emoji_#{n}",
                   "url" => "/uploads/e#{n}.png"
                 })
      end

      assert Emojis.create_emoji(server.id, owner, %{
               "name" => "emoji_11",
               "url" => "/uploads/e11.png"
             }) ==
               {:error, :limit}

      assert Plans.usage(server).emojis == 10
    end

    test "a plan never raises the limit every server has", %{server: server} do
      set_free_limits(%{"emojis" => 500})
      assert Emojis.max_emojis(server) == Emojis.max_emojis()
    end

    test "shows the default cover and refuses a new one", %{server: server} do
      assert Servers.update_server(server, %{"banner_from" => "#111111", "banner_to" => "#222222"}) ==
               {:error, {:plan_limit, :custom_cover, nil}}

      # The rest of the profile still saves, and an empty cover is not a new one.
      assert {:ok, renamed} =
               Servers.update_server(server, %{
                 "name" => "Casa Nova",
                 "banner_from" => nil,
                 "banner_to" => nil
               })

      assert renamed.name == "Casa Nova"
    end

    test "keeps the cover it had when it was paid, without showing it", %{server: server} do
      {:ok, paid} = Plans.set_plan(server, "paid", 5)

      {:ok, paid} =
        Servers.update_server(paid, %{"banner_from" => "#111111", "banner_to" => "#222222"})

      assert Plans.cover(paid) == {"#111111", "#222222"}

      {:ok, free} = Plans.set_plan(paid, "free")
      assert Plans.cover(free) == {nil, nil}

      # The app shows the default cover and sends it back with the rest of the profile.
      {:ok, saved} =
        Servers.update_server(free, %{
          "description" => "Oi",
          "banner_from" => nil,
          "banner_to" => nil
        })

      assert {saved.banner_from, saved.banner_to} == {"#111111", "#222222"}

      {:ok, paid_again} = Plans.set_plan(saved, "paid", 5)
      assert Plans.cover(paid_again) == {"#111111", "#222222"}
    end

    test "has no clips; an ordinary file is not one", %{server: server} do
      assert Plans.check_clips(server, [%{"expires" => "1d"}]) ==
               {:error, {:plan_limit, :clips, nil}}

      assert Plans.check_clips(server.id, [%{expires: "1d"}]) ==
               {:error, {:plan_limit, :clips, nil}}

      assert Plans.check_clips(server, [%{"url" => "/uploads/a.png"}]) == :ok
      # Only "1d" makes a clip (`Attachment.changeset/2`); the rest is stored as a file.
      assert Plans.check_clips(server, [%{"expires" => "999d"}]) == :ok
      assert Plans.check_clips(server, nil) == :ok
      assert Plans.check_clips(server, "nonsense") == :ok
    end

    test "says what it uses", %{server: server} do
      {:ok, _} = join(server)
      {:ok, _} = Channels.create_channel(server, %{name: "voz", type: "voice"})

      assert Plans.usage(server) == %{
               members: 2,
               text_channels: 1,
               voice_channels: 1,
               emojis: 0,
               stickers: 0,
               sounds: 0
             }
    end
  end

  describe "a legacy server, with billing on" do
    setup do
      billing(true)
      {:ok, server} = Plans.set_plan(new_server(), "legacy")
      %{server: server}
    end

    test "has no new limits", %{server: server} do
      assert Plans.limits(server) == %{}

      fill_members(server, 22)

      for n <- 1..5,
          do:
            assert(
              {:ok, _} = Channels.create_channel(server, %{name: "canal-#{n}", type: "text"})
            )

      assert Emojis.max_emojis(server) == Emojis.max_emojis()

      assert {:ok, _} =
               Servers.update_server(server, %{
                 "banner_from" => "#111111",
                 "banner_to" => "#222222"
               })

      assert Plans.check_clips(server, [%{"expires" => "1d"}]) == :ok
    end
  end

  describe "a paid server" do
    setup do
      billing(true)
      {:ok, server} = Plans.set_plan(new_server(), "paid", 3)
      %{server: server}
    end

    test "has as many members as seats, never fewer than a free server", %{server: server} do
      # 3 seats: seats only add room, so the free plan's 10 still hold.
      assert Plans.limit(server, :members) == 10
      fill_members(server, 10)
      assert join(server) == {:error, {:plan_limit, :members, 10}}

      # 25 seats: 25 members.
      {:ok, bigger} = Plans.set_plan(server, "paid", 25)
      fill_members(bigger, 25)
      assert join(bigger) == {:error, {:plan_limit, :members, 25}}

      # A free plan without a member limit: neither has a paid one.
      free = Repo.get!(Plan, "free")
      free |> Ecto.Changeset.change(limits: Map.delete(free.limits, "members")) |> Repo.update!()
      assert Plans.limit(bigger, :members) == nil
    end

    test "has today's limits for the rest", %{server: server} do
      for n <- 1..5,
          do:
            assert(
              {:ok, _} = Channels.create_channel(server, %{name: "canal-#{n}", type: "text"})
            )

      assert Emojis.max_emojis(server) == Emojis.max_emojis()
      assert Plans.check_clips(server, [%{"expires" => "1d"}]) == :ok
    end

    test "back on the free plan keeps everyone and takes nobody new", %{server: server} do
      {:ok, paid} = Plans.set_plan(server, "paid", 25)
      fill_members(paid, 25)

      for n <- 1..5,
          do: {:ok, _} = Channels.create_channel(paid, %{name: "canal-#{n}", type: "text"})

      {:ok, free} = Plans.set_plan(paid, "free")

      assert Plans.member_count(free.id) == 25
      assert join(free) == {:error, {:plan_limit, :members, 10}}
      assert Plans.channel_count(free.id, "text") == 6

      assert {:error, {:plan_limit, :text_channels, 3}} =
               Channels.create_channel(free, %{name: "mais", type: "text"})
    end
  end

  describe "free servers per person" do
    setup do
      billing(true)
      owner = insert_user("Dona")
      %{owner: owner, servers: for(n <- 1..3, do: new_server(owner, "Casa #{n}"))}
    end

    test "a fourth is refused", %{owner: owner} do
      assert Servers.create_server(owner, %{name: "Casa 4"}) ==
               {:error, {:plan_limit, :owned_servers, 3}}

      assert Repo.aggregate(from(s in Server, where: s.owner_id == ^owner.id), :count) == 3
    end

    test "legacy and paid servers are not counted", %{owner: owner, servers: [first, second | _]} do
      {:ok, _} = Plans.set_plan(first, "paid", 10)
      assert {:ok, _} = Servers.create_server(owner, %{name: "Casa 4"})

      {:ok, _} = Plans.set_plan(second, "legacy")
      assert {:ok, _} = Servers.create_server(owner, %{name: "Casa 5"})
      assert {:error, _} = Servers.create_server(owner, %{name: "Casa 6"})
    end

    test "a free server does not pass to someone who has 3", %{owner: owner} do
      other = insert_user("Outro")
      server = new_server(other)
      {:ok, _} = join(server, owner)

      assert Servers.transfer_ownership(server, owner) ==
               {:error, {:plan_limit, :owned_servers, 3}}

      assert Repo.get!(Server, server.id).owner_id == other.id
    end

    test "a paid or legacy server does", %{owner: owner} do
      other = insert_user("Outro")

      for plan <- ["paid", "legacy"] do
        {:ok, server} = Plans.set_plan(new_server(other), plan, 5)
        {:ok, _} = join(server, owner)
        assert {:ok, %{owner_id: owner_id}} = Servers.transfer_ownership(server, owner)
        assert owner_id == owner.id
      end
    end

    test "someone with room receives a free server", %{servers: [server | _]} do
      friend = insert_user("Amiga")
      {:ok, _} = join(server, friend)
      assert {:ok, _} = Servers.transfer_ownership(server, friend)
    end
  end

  describe "a plan" do
    test "is one of the known ones, with seats that are not negative" do
      server = new_server()
      assert {:error, %Ecto.Changeset{}} = Plans.set_plan(server, "gold")
      assert {:error, %Ecto.Changeset{}} = Plans.set_plan(server, "paid", -1)
      assert {:ok, %{plan: "paid", seats: 2}} = Plans.set_plan(server, "paid", 2)
    end

    test "is not taken from what a member sends" do
      billing(true)
      server = new_server()

      {:ok, updated} =
        Servers.update_server(server, %{"name" => "Esperta", "plan" => "paid", "seats" => 999})

      assert {updated.plan, updated.seats} == {"free", 0}
    end
  end
end
