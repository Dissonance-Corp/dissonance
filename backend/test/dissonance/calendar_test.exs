defmodule Dissonance.CalendarTest do
  use Dissonance.DataCase, async: false

  alias Dissonance.Accounts.User
  alias Dissonance.{Calendar, Channels, Polls, Servers}
  alias Dissonance.Calendar.Worker

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "cal_#{n}@example.com",
      google_sub: "cal_sub_#{n}",
      display_name: name
    })
    |> Repo.insert!()
  end

  defp join(server, user) do
    %Dissonance.Servers.ServerMember{}
    |> Dissonance.Servers.ServerMember.changeset(%{
      server_id: server.id,
      user_id: user.id,
      joined_at: DateTime.utc_now() |> DateTime.truncate(:second)
    })
    |> Repo.insert!()
  end

  defp in_hours(h),
    do: DateTime.utc_now() |> DateTime.add(h * 3600, :second) |> DateTime.truncate(:second)

  # Ana creates a date poll in her server; Bruno and Carla are members.
  setup do
    ana = insert_user("Ana")
    bruno = insert_user("Bruno")
    carla = insert_user("Carla")
    {:ok, server} = Servers.create_server(ana, %{name: "Gaming Night"})
    join(server, bruno)
    join(server, carla)
    channel = hd(Channels.list_channels(server))
    sat = in_hours(72)
    sun = in_hours(96)

    {:ok, poll} =
      Polls.create_poll(ana, %{
        "scope" => "channel",
        "channel_id" => channel.id,
        "title" => "Raid",
        "options" => [
          %{"text" => "Sábado às 18:00", "starts_at" => DateTime.to_iso8601(sat)},
          %{"text" => "Domingo às 16:00", "startsAt" => DateTime.to_iso8601(sun)},
          "Não posso"
        ]
      })

    %{
      ana: ana,
      bruno: bruno,
      carla: carla,
      channel: channel,
      server: server,
      poll: poll,
      sat: sat,
      sun: sun
    }
  end

  defp option(poll, text), do: Enum.find(poll.options, &(&1.text == text))

  defp vote!(user, poll, text) do
    {:ok, poll} = Polls.toggle_vote(user, poll, option(poll, text).id)
    poll
  end

  defp close!(ana, poll) do
    {:ok, poll} = Polls.set_closed(ana, Repo.reload!(poll), true)
    poll
  end

  defp going(event),
    do: event.attendees |> Enum.reject(& &1.declined) |> Enum.map(& &1.id) |> Enum.sort()

  test "options keep their moment, and the poll says nothing is scheduled yet", %{
    poll: poll,
    sat: sat
  } do
    payload = Polls.serialize(poll)
    assert Enum.map(payload.options, & &1.startsAt) |> Enum.at(0) == sat
    assert Enum.at(payload.options, 2).startsAt == nil
    assert payload.event == nil
  end

  test "closing puts the most voted date in its voters' calendars and the author's", ctx do
    %{ana: ana, bruno: bruno, carla: carla, poll: poll, sun: sun} = ctx
    DissonanceWeb.Endpoint.subscribe("user:#{bruno.id}")
    poll = vote!(bruno, poll, "Domingo às 16:00")
    poll = vote!(carla, poll, "Domingo às 16:00")
    _poll = vote!(ana, poll, "Sábado às 18:00")

    poll = close!(ana, ctx.poll)
    assert %{event: %{startsAt: ^sun}} = Polls.serialize(poll)

    [event] = Calendar.list_for(bruno) |> Enum.map(&Calendar.serialize/1)
    assert event.title == "Raid" and event.optionText == "Domingo às 16:00"
    assert event.serverName == "Gaming Night"
    assert going(event) == Enum.sort([ana.id, bruno.id, carla.id])
    assert_receive %Phoenix.Socket.Broadcast{event: "calendar_event", payload: %{id: id}}
    assert id == event.id

    # Ana voted for Saturday but it's her poll: the event is in her calendar too.
    assert [_] = Calendar.list_for(ana)
  end

  test "a tie goes to the earliest date; a vote for a dateless option makes nothing", ctx do
    %{ana: ana, bruno: bruno, carla: carla, poll: poll, sat: sat} = ctx
    poll = vote!(bruno, poll, "Domingo às 16:00")
    _ = vote!(carla, poll, "Sábado às 18:00")
    close!(ana, ctx.poll)
    assert [%{starts_at: ^sat}] = Calendar.list_for(carla)
    # Bruno voted Sunday: Saturday isn't in his calendar.
    assert Calendar.list_for(bruno) == []
  end

  test "nothing is made when no date got a vote, or the winner already passed", ctx do
    %{ana: ana, bruno: bruno, poll: poll} = ctx
    _ = vote!(bruno, poll, "Não posso")
    poll = close!(ana, ctx.poll)
    assert Polls.serialize(poll).event == nil
    assert Calendar.list_for(ana) == []

    # The poll ends after its winning date: too late for a calendar.
    {:ok, poll} = Polls.set_closed(ana, Repo.reload!(poll), false)
    _ = vote!(bruno, poll, "Sábado às 18:00")
    assert Calendar.schedule_poll(Repo.reload!(poll), in_hours(100)) == nil
  end

  test "reopening takes the event away; closing again makes it anew", ctx do
    %{ana: ana, bruno: bruno, poll: poll} = ctx
    _ = vote!(bruno, poll, "Sábado às 18:00")
    close!(ana, poll)
    assert [_] = Calendar.list_for(bruno)
    {:ok, reopened} = Polls.set_closed(ana, Repo.reload!(poll), false)
    assert Polls.serialize(reopened).event == nil
    assert Calendar.list_for(bruno) == []
    close!(ana, poll)
    assert [_] = Calendar.list_for(bruno)
  end

  test "taking it out of my calendar tells the author; coming back too", ctx do
    %{ana: ana, bruno: bruno, poll: poll} = ctx
    _ = vote!(bruno, poll, "Sábado às 18:00")
    close!(ana, poll)
    [event] = Calendar.list_for(bruno)
    DissonanceWeb.Endpoint.subscribe("user:#{ana.id}")

    assert {:ok, _} = Calendar.decline(bruno, event.id)
    assert Calendar.list_for(bruno) == []

    assert_receive %Phoenix.Socket.Broadcast{
      event: "calendar_notice",
      payload: %{kind: "declined", by: "Bruno"}
    }

    # The author still sees it, with Bruno out.
    [mine] = Calendar.list_for(ana) |> Enum.map(&Calendar.serialize/1)
    assert going(mine) == [ana.id]
    assert {:error, :unchanged} = Calendar.decline(bruno, event.id)

    assert {:ok, _} = Calendar.attend(bruno, event.id)
    assert_receive %Phoenix.Socket.Broadcast{event: "calendar_notice", payload: %{kind: "back"}}
    assert [_] = Calendar.list_for(bruno)

    # The author cancels instead of declining.
    assert {:error, :forbidden} = Calendar.decline(ana, event.id)
  end

  test "the author cancels it for everyone; others can't", ctx do
    %{ana: ana, bruno: bruno, carla: carla, poll: poll} = ctx
    _ = vote!(bruno, poll, "Sábado às 18:00")
    close!(ana, poll)
    [event] = Calendar.list_for(bruno)
    assert {:error, :forbidden} = Calendar.cancel(bruno, event.id)
    assert {:error, :not_found} = Calendar.decline(carla, event.id)

    DissonanceWeb.Endpoint.subscribe("user:#{bruno.id}")
    assert {:ok, _} = Calendar.cancel(ana, event.id)

    assert_receive %Phoenix.Socket.Broadcast{
      event: "calendar_notice",
      payload: %{kind: "canceled"}
    }

    assert_receive %Phoenix.Socket.Broadcast{event: "calendar_event_removed"}
    assert Calendar.list_for(bruno) == [] and Calendar.list_for(ana) == []
  end

  test "deleting the poll takes its event away", ctx do
    %{ana: ana, bruno: bruno, poll: poll} = ctx
    _ = vote!(bruno, poll, "Sábado às 18:00")
    close!(ana, poll)
    {:ok, _} = Polls.delete_poll(ana, Repo.reload!(poll))
    assert Calendar.list_for(bruno) == []
  end

  test "the worker ends expired date polls once", ctx do
    %{ana: ana, bruno: bruno, poll: poll} = ctx
    _ = vote!(bruno, poll, "Sábado às 18:00")
    poll |> Ecto.Changeset.change(expires_at: in_hours(1)) |> Repo.update!()
    Worker.run(in_hours(2))
    Worker.run(in_hours(2))
    assert [_] = Calendar.list_for(bruno)
    assert [_] = Calendar.list_for(ana)
    assert Repo.aggregate(Dissonance.Calendar.Event, :count) == 1
  end

  test "reminders: a day before and #{15} minutes before, once each, not after declining", ctx do
    %{ana: ana, bruno: bruno, carla: carla, poll: poll, sat: sat} = ctx
    poll = vote!(bruno, poll, "Sábado às 18:00")
    _ = vote!(carla, poll, "Sábado às 18:00")
    close!(ana, ctx.poll)
    [event] = Calendar.list_for(carla)
    {:ok, _} = Calendar.decline(carla, event.id)

    assert Calendar.claim_reminders(DateTime.add(sat, -30 * 3600, :second)) == []

    day = Calendar.claim_reminders(DateTime.add(sat, -23 * 3600, :second))

    assert day |> Enum.map(fn {lead, _, user} -> {lead, user} end) |> Enum.sort() ==
             Enum.sort([{"day", ana.id}, {"day", bruno.id}])

    assert Calendar.claim_reminders(DateTime.add(sat, -22 * 3600, :second)) == []

    soon = Calendar.claim_reminders(DateTime.add(sat, -10 * 60, :second))
    assert Enum.map(soon, &elem(&1, 0)) |> Enum.uniq() == ["soon"]
    assert length(soon) == 2
    assert Calendar.claim_reminders(DateTime.add(sat, -5 * 60, :second)) == []
  end

  # -- Events made in the calendar ---------------------------------------------

  defp own_event(author, invitees, attrs \\ %{}) do
    Calendar.create_event(
      author,
      Map.merge(
        %{
          "title" => "Jogatina",
          "startsAt" => DateTime.to_iso8601(in_hours(48)),
          "description" => "Na Sala de voz",
          "invitees" => Enum.map(invitees, & &1.id)
        },
        attrs
      )
    )
  end

  defp attendee(event, user),
    do: Enum.find(Calendar.serialize(event).attendees, &(&1.id == user.id))

  test "an event made in the calendar invites friends and server mates, who must answer", ctx do
    %{ana: ana, bruno: bruno} = ctx
    dani = insert_user("Dani")
    befriend(dani, ana)
    DissonanceWeb.Endpoint.subscribe("user:#{bruno.id}")

    assert {:ok, event} = own_event(ana, [bruno, dani])
    payload = Calendar.serialize(event)

    assert payload.kind == "own" and payload.pollId == "" and
             payload.description == "Na Sala de voz"

    assert attendee(event, ana).pending == false
    assert attendee(event, bruno).pending and attendee(event, dani).pending

    # Bruno has it as an invite.
    assert_receive %Phoenix.Socket.Broadcast{event: "calendar_event", payload: %{kind: "own"}}
    assert [_] = Calendar.list_for(bruno)
    assert [_] = Calendar.list_for(dani)
    assert [_] = Calendar.list_for(ana)
  end

  test "only friends and people of a shared server can be invited, never across a block", ctx do
    %{ana: ana, bruno: bruno} = ctx
    stranger = insert_user("Estranho")
    assert {:error, :not_invitable} = own_event(ana, [bruno, stranger])
    assert Repo.aggregate(Dissonance.Calendar.Event, :count) == 0

    Dissonance.Blocks.block(bruno, ana.id)
    assert {:error, :not_invitable} = own_event(ana, [bruno])
    # No one invited is fine: an event of my own.
    assert {:ok, _} = own_event(ana, [])
  end

  test "an event needs a title and a moment ahead", %{ana: ana} do
    assert {:error, :invalid, :title} = own_event(ana, [], %{"title" => "  "})
    past = DateTime.to_iso8601(in_hours(-1))
    assert {:error, :invalid, :starts_at} = own_event(ana, [], %{"startsAt" => past})
    assert {:error, :invalid, :starts_at} = own_event(ana, [], %{"startsAt" => "amanhã"})
  end

  test "accepting tells the author; refusing takes it out and tells the author", ctx do
    %{ana: ana, bruno: bruno, carla: carla} = ctx
    {:ok, event} = own_event(ana, [bruno, carla])
    DissonanceWeb.Endpoint.subscribe("user:#{ana.id}")

    assert {:ok, accepted} = Calendar.accept(bruno, event.id)
    assert attendee(accepted, bruno).pending == false

    assert_receive %Phoenix.Socket.Broadcast{
      event: "calendar_notice",
      payload: %{kind: "accepted", by: "Bruno"}
    }

    assert {:error, :unchanged} = Calendar.accept(bruno, event.id)

    assert {:ok, _} = Calendar.decline(carla, event.id)

    assert_receive %Phoenix.Socket.Broadcast{
      event: "calendar_notice",
      payload: %{kind: "refused"}
    }

    assert Calendar.list_for(carla) == []
    assert {:error, :unchanged} = Calendar.accept(carla, event.id)
  end

  test "invites get no reminders until accepted", ctx do
    %{ana: ana, bruno: bruno, carla: carla} = ctx
    {:ok, event} = own_event(ana, [bruno, carla])
    {:ok, _} = Calendar.accept(bruno, event.id)

    soon = Calendar.claim_reminders(DateTime.add(event.starts_at, -10 * 60, :second))
    assert soon |> Enum.map(&elem(&1, 2)) |> Enum.sort() == Enum.sort([ana.id, bruno.id])
  end

  test "canceling an event of mine tells those invited too", ctx do
    %{ana: ana, bruno: bruno} = ctx
    {:ok, event} = own_event(ana, [bruno])
    DissonanceWeb.Endpoint.subscribe("user:#{bruno.id}")
    assert {:ok, _} = Calendar.cancel(ana, event.id)

    assert_receive %Phoenix.Socket.Broadcast{
      event: "calendar_notice",
      payload: %{kind: "canceled"}
    }

    assert Calendar.list_for(bruno) == []
  end

  test "who I can invite: friends first, then server mates, by name", ctx do
    %{ana: ana, bruno: bruno, carla: carla} = ctx
    dani = insert_user("Dani")
    befriend(ana, dani)
    _stranger = insert_user("Daniela")

    names = fn q -> Calendar.invitable_people(ana, q) |> Enum.map(& &1.displayName) end
    assert names.("") == ["Dani", "Bruno", "Carla"]
    assert names.("dan") == ["Dani"]
    assert [%{friend: true}] = Calendar.invitable_people(ana, "dani")
    assert names.("%") == []

    Dissonance.Blocks.block(carla, ana.id)
    assert names.("") == ["Dani", "Bruno"]

    assert Calendar.invitable_ids(ana.id, [bruno.id, carla.id, dani.id]) |> Enum.sort() ==
             Enum.sort([bruno.id, dani.id])
  end

  test "a platform admin inside a server hidden is no one to invite, nor in its size", ctx do
    %{ana: ana, server: server} = ctx
    admin = insert_user("Equipe")

    Repo.insert!(%Dissonance.Servers.ServerMember{
      server_id: server.id,
      user_id: admin.id,
      hidden: true,
      joined_at: DateTime.utc_now() |> DateTime.truncate(:second)
    })

    assert Calendar.invitable_people(ana, "equipe") == []
    assert Calendar.invitable_ids(ana.id, [admin.id]) == []
    assert [%{members: 3}] = Calendar.invitable_servers(ana)
  end

  test "an event set for less than a day ahead skips the day-before reminder", ctx do
    %{ana: ana, bruno: bruno, channel: channel} = ctx
    soon = in_hours(5)

    {:ok, poll} =
      Polls.create_poll(ana, %{
        "scope" => "channel",
        "channel_id" => channel.id,
        "title" => "Hoje à noite",
        "options" => [%{"text" => "Hoje", "starts_at" => DateTime.to_iso8601(soon)}, "Outro dia"]
      })

    _ = vote!(bruno, poll, "Hoje")
    close!(ana, poll)
    assert Calendar.claim_reminders(DateTime.add(soon, -4 * 3600, :second)) == []
    assert length(Calendar.claim_reminders(DateTime.add(soon, -10 * 60, :second))) == 2
  end

  # -- Inviting a whole server --------------------------------------------------

  test "inviting a server: every member has it as an invite, and answers make their row", ctx do
    %{ana: ana, bruno: bruno, carla: carla, server: server} = ctx
    DissonanceWeb.Endpoint.subscribe("user:#{carla.id}")

    assert {:ok, event} = own_event(ana, [], %{"server" => server.id})
    payload = Calendar.serialize(event)
    assert payload.invitedServer.name == "Gaming Night"
    assert payload.invitedServer.members == 3
    # Only the author has a row.
    assert Enum.map(payload.attendees, & &1.id) == [ana.id]

    assert_receive %Phoenix.Socket.Broadcast{event: "calendar_event", payload: %{id: id}}
    assert id == event.id
    assert [_] = Calendar.list_for(bruno)
    assert [_] = Calendar.list_for(carla)

    # Bruno accepts: his row, not pending; Carla refuses: out of her calendar.
    assert {:ok, accepted} = Calendar.accept(bruno, event.id)
    assert attendee(accepted, bruno).pending == false
    assert {:error, :unchanged} = Calendar.accept(bruno, event.id)
    assert {:ok, refused} = Calendar.decline(carla, event.id)
    assert attendee(refused, carla).declined
    assert Calendar.list_for(carla) == []
    assert {:ok, _} = Calendar.attend(carla, event.id)
    assert [_] = Calendar.list_for(carla)

    # Someone who joins the server later is invited too; someone who leaves isn't anymore.
    dani = insert_user("Dani")
    assert Calendar.list_for(dani) == []
    member = join(server, dani)
    assert [_] = Calendar.list_for(dani)
    Repo.delete!(member)
    assert Calendar.list_for(dani) == []
    assert {:error, :not_found} = Calendar.accept(dani, event.id)
  end

  test "who silenced a server's events has them in the calendar with no notice", ctx do
    %{ana: ana, bruno: bruno, carla: carla, server: server} = ctx
    {:ok, _} = Dissonance.FocusMode.update_server(bruno, server.id, %{"mute_events" => true})
    {:ok, _} = Dissonance.FocusMode.mute_server(carla, server.id, 60)

    for who <- [bruno, carla] do
      DissonanceWeb.Endpoint.subscribe("user:#{who.id}")
    end

    assert {:ok, _} = own_event(ana, [], %{"server" => server.id})

    for _ <- 1..2 do
      assert_receive %Phoenix.Socket.Broadcast{event: "calendar_event", payload: %{quiet: true}}
    end

    refute_receive %Phoenix.Socket.Broadcast{event: "inbox_item"}, 50
    assert [_] = Calendar.list_for(bruno)
    assert [_] = Calendar.list_for(carla)
  end

  test "only who can manage a server invites it whole", ctx do
    %{ana: ana, bruno: bruno, server: server} = ctx
    assert {:error, :not_invitable} = own_event(bruno, [], %{"server" => server.id})
    assert {:error, :not_invitable} = own_event(ana, [], %{"server" => Ecto.UUID.generate()})
    assert {:error, :not_invitable} = own_event(ana, [], %{"server" => "nope"})
    assert [%{name: "Gaming Night", members: 3}] = Calendar.invitable_servers(ana)
    assert Calendar.invitable_servers(bruno) == []
  end

  test "a server invite skips who blocked the author, and canceling tells who hadn't answered",
       ctx do
    %{ana: ana, bruno: bruno, carla: carla, server: server} = ctx
    Dissonance.Blocks.block(carla, ana.id)
    {:ok, event} = own_event(ana, [], %{"server" => server.id})
    assert Calendar.list_for(carla) == []
    assert {:error, :not_found} = Calendar.accept(carla, event.id)

    DissonanceWeb.Endpoint.subscribe("user:#{bruno.id}")
    assert {:ok, _} = Calendar.cancel(ana, event.id)

    assert_receive %Phoenix.Socket.Broadcast{
      event: "calendar_notice",
      payload: %{kind: "canceled"}
    }

    assert Calendar.list_for(bruno) == []
  end

  test "an invite for a server already past isn't listed to who never answered", ctx do
    %{ana: ana, bruno: bruno, server: server} = ctx
    {:ok, event} = own_event(ana, [], %{"server" => server.id})
    later = DateTime.add(event.starts_at, 3600, :second)
    assert Calendar.list_for(bruno, later) == []
    assert [_] = Calendar.list_for(ana, later)
  end
end
