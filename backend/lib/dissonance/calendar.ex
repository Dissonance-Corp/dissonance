defmodule Dissonance.Calendar do
  @moduledoc """
  The calendar: events that come from polls, and events people make in it.

  **From a poll.** A poll option can carry a moment (`starts_at`). When such a poll ends (its author closes it,
  or its `expires_at` passes: `Dissonance.Calendar.Worker`), the dated option with the most
  votes becomes an event (a tie goes to the earliest), in the calendar of everyone who voted
  for it and of the poll's author. Nothing is made when no dated option got a vote, or when
  the winner's moment already passed.

  **Made in the calendar** (`create_event/2`): a title, a moment, an optional description, and
  the people invited, who must be friends of the author or share a server with them (and not
  have blocked them, or been blocked). The author has it in their calendar at once; each
  invitee gets it as an invite (`pending`) with a notice, and accepts it (`accept/2`: the author
  is told) or refuses it (`decline/2`: out of their calendar, the author is told). Invites get
  no reminders until accepted.

  A whole server can be invited too (`"server"`, by its owner or someone who can manage it):
  the event keeps it (`invited_server_id`) instead of a row per member. Each member, and
  whoever joins later, has it as an invite until they answer, which makes their row.

  Then:
  - someone takes it out of their calendar (`decline/2`): the poll's author is told they won't
    make it (and again if they change their mind, `attend/2`);
  - the author cancels it (`cancel/2`): everyone is told;
  - the poll is reopened or deleted: the event goes away quietly, closing again makes it anew;
  - a day before (when it was set more than a day ahead) and #{15} minutes before, each person
    still going is reminded (`claim_reminders/1`).

  Everyone involved hears it on `user:<id>`: `calendar_event` (made or changed; an invite is
  one with my attendee `pending`), `calendar_event_removed` (`%{id}`), `calendar_notice` (a word
  for that person: someone declined, came back, accepted or refused an invite; it was canceled)
  and `calendar_reminder`; with a push on the phone for what matters while the app is closed.
  """

  import Ecto.Query, warn: false

  alias Dissonance.{ChatAccess, Push, Repo}
  alias Dissonance.Accounts.User
  alias Dissonance.Calendar.{Attendee, Event}
  alias Dissonance.Friendships.Friendship
  alias Dissonance.Polls.{Option, Poll, Vote}
  alias Dissonance.Servers
  alias Dissonance.Servers.{Permissions, ServerMember}

  @soon_minutes 15
  @day_seconds 24 * 60 * 60
  # Past events stay in the calendar this long (to look back on), then they are no longer listed.
  @past_days 60
  @max_title 100
  @max_description 1000
  @max_invitees 50
  # How far ahead an event can be made.
  @max_ahead_days 2 * 366

  @preloads [:author, :invited_server, attendees: :user]

  # ---------------------------------------------------------------------------
  # From a poll
  # ---------------------------------------------------------------------------

  @doc """
  The poll ended: the most voted dated option goes into its voters' calendars (and the
  author's). Runs once per poll (`polls.scheduled_at`), so a close racing the expiry check
  makes one event. Returns the event, or nil when there is none to make.
  """
  def schedule_poll(%Poll{} = poll, now \\ DateTime.utc_now()) do
    now = DateTime.truncate(now, :second)

    {claimed, _} =
      Repo.update_all(
        from(p in Poll, where: p.id == ^poll.id and is_nil(p.scheduled_at)),
        set: [scheduled_at: now]
      )

    with 1 <- claimed,
         {%Option{} = option, voters} <- winner(poll.id),
         :gt <- DateTime.compare(option.starts_at, now) do
      poll = Repo.preload(poll, [:author], force: true)
      event = insert_event!(poll, option, Enum.uniq([poll.author_id | voters]))
      Enum.each(going_ids(event), &push_event(&1, event))
      notify_scheduled(event)
      Dissonance.Inbox.calendar(going_ids(event) -- [event.author_id], "added", serialize(event))
      event
    else
      _ -> nil
    end
  end

  # The dated option with the most votes (ties: the earliest); nil when none got a vote.
  defp winner(poll_id) do
    from(o in Option,
      join: v in Vote,
      on: v.option_id == o.id,
      where: o.poll_id == ^poll_id and not is_nil(o.starts_at),
      group_by: o.id,
      order_by: [desc: count(v.id), asc: o.starts_at, asc: o.position],
      limit: 1,
      select: o
    )
    |> Repo.one()
    |> case do
      nil ->
        nil

      option ->
        voters = Repo.all(from v in Vote, where: v.option_id == ^option.id, select: v.user_id)
        {option, voters}
    end
  end

  defp insert_event!(poll, option, user_ids) do
    Repo.transaction(fn ->
      event =
        Repo.insert!(%Event{
          poll_id: poll.id,
          option_id: option.id,
          author_id: poll.author_id,
          title: poll.title,
          option_text: option.text,
          starts_at: option.starts_at,
          scope: poll.scope,
          channel_id: poll.channel_id
        })

      now = DateTime.utc_now() |> DateTime.truncate(:second)

      rows =
        Enum.map(user_ids, fn user_id ->
          %{
            id: Ecto.UUID.generate(),
            event_id: event.id,
            user_id: user_id,
            inserted_at: now,
            updated_at: now
          }
        end)

      Repo.insert_all(Attendee, rows, on_conflict: :nothing)
      load(event)
    end)
    |> elem(1)
  end

  @doc "The poll was reopened (or is about to be deleted): its event goes away, quietly."
  def unschedule_poll(%Poll{} = poll) do
    Repo.update_all(from(p in Poll, where: p.id == ^poll.id), set: [scheduled_at: nil])

    case Repo.get_by(Event, poll_id: poll.id) do
      nil ->
        :ok

      event ->
        event = load(event)
        Repo.delete!(event)
        Enum.each(involved_ids(event), &push_removed(&1, event.id))
        :ok
    end
  end

  # ---------------------------------------------------------------------------
  # Made in the calendar
  # ---------------------------------------------------------------------------

  @doc """
  A new event of `author`'s: `"title"`, `"startsAt"` (ISO 8601, ahead of now), an optional
  `"description"` and `"invitees"` (user ids). Everyone invited must be someone the author can
  invite (`invitable_ids/2`), or nothing is made. Returns `{:ok, event}`, or
  `{:error, :invalid, field}` / `{:error, :not_invitable}`.
  """
  def create_event(%User{} = author, attrs, now \\ DateTime.utc_now()) when is_map(attrs) do
    now = DateTime.truncate(now, :second)
    title = attrs |> Map.get("title") |> blank_to_nil()
    description = attrs |> Map.get("description") |> blank_to_nil()

    invitees =
      attrs
      |> Map.get("invitees", [])
      |> List.wrap()
      |> Enum.filter(&ChatAccess.valid_uuid?/1)
      |> Enum.uniq()
      |> List.delete(author.id)

    server_id = attrs |> Map.get("server") |> blank_to_nil()

    with {:title, true} <- {:title, is_binary(title) and String.length(title) <= @max_title},
         {:description, true} <-
           {:description, is_nil(description) or String.length(description) <= @max_description},
         {:starts_at, {:ok, starts_at}} <- {:starts_at, future(attrs["startsAt"], now)},
         {:invitees, true} <- {:invitees, length(invitees) <= @max_invitees},
         {:invitable, true} <-
           {:invitable, MapSet.new(invitable_ids(author.id, invitees)) == MapSet.new(invitees)},
         {:invitable, true} <-
           {:invitable, is_nil(server_id) or can_invite_server?(author.id, server_id)} do
      {:ok, event} =
        Repo.transaction(fn ->
          event =
            Repo.insert!(%Event{
              author_id: author.id,
              title: title,
              description: description,
              starts_at: starts_at,
              scope: "personal",
              invited_server_id: server_id
            })

          rows =
            Enum.map([{author.id, false} | Enum.map(invitees, &{&1, true})], fn {user_id, pending} ->
              %{
                id: Ecto.UUID.generate(),
                event_id: event.id,
                user_id: user_id,
                pending: pending,
                inserted_at: now,
                updated_at: now
              }
            end)

          Repo.insert_all(Attendee, rows)
          load(event)
        end)

      Enum.each(involved_ids(event), &push_event(&1, event))

      Push.notify_calendar(
        invitees,
        event,
        "#{author.display_name} te convidou: #{event.title}",
        subtitle(event)
      )

      Dissonance.Inbox.calendar(invitees, "invited", serialize(event), author)

      if server_id, do: invite_server(event, author, invitees)

      {:ok, event}
    else
      {:invitable, false} -> {:error, :not_invitable}
      {field, _} -> {:error, :invalid, field}
    end
  end

  # Each member of the invited server hears of it (those already invited one by one did). A
  # big server is many messages and pushes, so they go out after the reply.
  defp invite_server(event, author, already) do
    tell = fn ->
      ids =
        (server_member_ids(event.invited_server_id) -- [author.id | already])
        |> Enum.reject(&Dissonance.Blocks.between?(author.id, &1))

      # Those who silenced the server or its events have it in their calendar with no notice.
      told = Dissonance.FocusMode.reject_events_muted(ids, event.invited_server_id)
      Enum.each(told, &push_event(&1, event))
      Enum.each(ids -- told, &push_event(&1, event, true))

      Push.notify_calendar(
        told,
        event,
        "#{author.display_name} convidou #{event.invited_server.name}: #{event.title}",
        subtitle(event)
      )

      Dissonance.Inbox.calendar(told, "invited", serialize(event), author)
    end

    if Application.get_env(:dissonance, :calendar_async, true) do
      {:ok, _} = Task.Supervisor.start_child(Dissonance.TaskSupervisor, tell)
    else
      # Tests: inline, so nothing runs after the test (and its DB sandbox) is gone.
      tell.()
    end
  end

  @doc """
  Whether `user_id` can invite all of a server to an event: they are in it and can manage it
  (its owner, or a role with "Gerenciar servidor").
  """
  def can_invite_server?(user_id, server_id) do
    with true <- ChatAccess.valid_uuid?(server_id),
         %ServerMember{} = member <-
           Repo.get_by(ServerMember, server_id: server_id, user_id: user_id) do
      Servers.has_permission?(member, Permissions.manage_server())
    else
      _ -> false
    end
  end

  @doc "The servers `user` can invite whole (`can_invite_server?/2`), by name, with their size."
  def invitable_servers(%User{id: user_id}) do
    from(m in ServerMember,
      join: s in assoc(m, :server),
      where: m.user_id == ^user_id,
      order_by: [asc: s.name],
      preload: [server: s]
    )
    |> Repo.all()
    |> Enum.filter(&Servers.has_permission?(&1, Permissions.manage_server()))
    |> Enum.map(fn m ->
      %{
        id: m.server.id,
        name: m.server.name,
        iconUrl: m.server.icon_url,
        members: member_count(m.server.id)
      }
    end)
  end

  defp server_member_ids(server_id),
    do: Repo.all(from m in ServerMember, where: m.server_id == ^server_id, select: m.user_id)

  defp member_count(server_id), do: Dissonance.Plans.member_count(server_id)

  # In the invited server, and neither of us blocked the other: invited without a row.
  defp server_invited?(%Event{invited_server_id: nil}, _user_id), do: false

  defp server_invited?(%Event{} = event, user_id) do
    Repo.exists?(
      from m in ServerMember,
        where: m.server_id == ^event.invited_server_id and m.user_id == ^user_id
    ) and not Dissonance.Blocks.between?(event.author_id, user_id)
  end

  # My row, or (invited with the server, not answered yet) one that isn't saved.
  defp my_row(event, user_id) do
    Enum.find(event.attendees, &(&1.user_id == user_id)) ||
      %Attendee{id: nil, event_id: event.id, user_id: user_id, pending: true}
  end

  # Saves my answer: on my row, or on a new one when I was invited with the server.
  defp answer(%Attendee{id: nil} = me, fields) do
    now = DateTime.utc_now() |> DateTime.truncate(:second)

    Repo.insert_all(
      Attendee,
      [
        Map.merge(
          %{
            id: Ecto.UUID.generate(),
            event_id: me.event_id,
            user_id: me.user_id,
            inserted_at: now,
            updated_at: now
          },
          Map.new(fields)
        )
      ],
      on_conflict: {:replace, Keyword.keys(fields)},
      conflict_target: [:event_id, :user_id]
    )
  end

  defp answer(%Attendee{id: id}, fields),
    do: Repo.update_all(from(a in Attendee, where: a.id == ^id), set: fields)

  defp blank_to_nil(value) when is_binary(value) do
    case String.trim(value) do
      "" -> nil
      text -> text
    end
  end

  defp blank_to_nil(_value), do: nil

  # A moment ahead of now (and not absurdly far), from the app's ISO 8601.
  defp future(value, now) when is_binary(value) do
    with {:ok, at, _offset} <- DateTime.from_iso8601(value),
         at = DateTime.truncate(at, :second),
         :gt <- DateTime.compare(at, now),
         :lt <- DateTime.compare(at, DateTime.add(now, @max_ahead_days * @day_seconds, :second)) do
      {:ok, at}
    else
      _ -> :error
    end
  end

  defp future(_value, _now), do: :error

  @doc """
  Of `user_ids`, the ones `author_id` can invite: friends, or people in a server with them;
  never someone either of them blocked.
  """
  def invitable_ids(_author_id, []), do: []

  def invitable_ids(author_id, user_ids) do
    friends = MapSet.intersection(friend_ids(author_id), MapSet.new(user_ids))

    mates =
      from(mine in ServerMember,
        join: other in ServerMember,
        on: other.server_id == mine.server_id,
        # A platform admin inside hidden is no one's server mate.
        where: mine.user_id == ^author_id and other.user_id in ^user_ids and not other.hidden,
        distinct: true,
        select: other.user_id
      )
      |> Repo.all()

    friends
    |> MapSet.union(MapSet.new(mates))
    |> Enum.reject(&Dissonance.Blocks.between?(author_id, &1))
  end

  defp friend_ids(user_id) do
    from(f in Friendship,
      where:
        f.status == "accepted" and (f.requester_id == ^user_id or f.addressee_id == ^user_id),
      select: {f.requester_id, f.addressee_id}
    )
    |> Repo.all()
    |> MapSet.new(fn {a, b} -> if a == user_id, do: b, else: a end)
  end

  @doc """
  Who I can invite whose name (or username) has `query` in it: my friends first, then people
  from my servers; at most 20, each with whether they are a friend.
  """
  def invitable_people(%User{id: me}, query) do
    like = "%" <> (query |> to_string() |> String.trim() |> escape_like()) <> "%"
    friends = friend_ids(me)
    friend_list = MapSet.to_list(friends)

    mates =
      from(mine in ServerMember,
        join: other in ServerMember,
        on: other.server_id == mine.server_id,
        where: mine.user_id == ^me and not other.hidden,
        select: other.user_id
      )

    from(u in User,
      where: u.id != ^me and (u.id in ^friend_list or u.id in subquery(mates)),
      where: ilike(u.display_name, ^like) or ilike(u.username, ^like),
      order_by: [asc: u.display_name],
      limit: 60,
      select: %{
        id: u.id,
        displayName: u.display_name,
        username: u.username,
        avatarUrl: u.avatar_url
      }
    )
    |> Repo.all()
    |> Enum.reject(&Dissonance.Blocks.between?(me, &1.id))
    |> Enum.map(&Map.put(&1, :friend, MapSet.member?(friends, &1.id)))
    |> Enum.sort_by(&{not &1.friend, String.downcase(&1.displayName || "")})
    |> Enum.take(20)
  end

  defp escape_like(text), do: String.replace(text, ~r/([\\%_])/, "\\\\\\1")

  @doc "I accept an invite: it's in my calendar for good, with its reminders; the author is told."
  def accept(%User{} = user, event_id) do
    with {:ok, event} <- get_for(user, event_id),
         %Attendee{} = me <- my_row(event, user.id),
         {:pending, true} <- {:pending, me.pending and is_nil(me.declined_at)} do
      answer(me, pending: false)
      event = load(event)
      push_event(user.id, event)
      if event.author_id, do: push_event(event.author_id, event)
      notify_author(event, user, "accepted")
      {:ok, event}
    else
      {:pending, false} -> {:error, :unchanged}
      {:error, reason} -> {:error, reason}
      _ -> {:error, :not_found}
    end
  end

  # ---------------------------------------------------------------------------
  # A person's calendar
  # ---------------------------------------------------------------------------

  @doc """
  My events: the ones still in my calendar, from #{@past_days} days ago on, soonest first; and
  the ones ahead that invite a server of mine, while I haven't answered.
  """
  def list_for(%User{id: user_id}, now \\ DateTime.utc_now()) do
    since = DateTime.add(now, -@past_days * @day_seconds, :second)
    my_servers = from(m in ServerMember, where: m.user_id == ^user_id, select: m.server_id)

    from(e in Event,
      left_join: a in Attendee,
      on: a.event_id == e.id and a.user_id == ^user_id,
      where: e.starts_at >= ^since,
      where:
        (not is_nil(a.id) and is_nil(a.declined_at)) or
          (is_nil(a.id) and e.starts_at > ^now and e.invited_server_id in subquery(my_servers)),
      order_by: [asc: e.starts_at, asc: e.id],
      select: {e, is_nil(a.id)}
    )
    |> Repo.all()
    |> Enum.reject(fn {e, by_server} ->
      by_server and Dissonance.Blocks.between?(e.author_id, user_id)
    end)
    |> Enum.map(&elem(&1, 0))
    |> Repo.preload(@preloads)
  end

  @doc "One event, for someone who has (or had) it in their calendar, or whose server it invites."
  def get_for(%User{id: user_id}, event_id) do
    with true <- ChatAccess.valid_uuid?(event_id),
         %Event{} = event <- Repo.get(Event, event_id),
         true <-
           Repo.exists?(
             from a in Attendee, where: a.event_id == ^event.id and a.user_id == ^user_id
           ) or server_invited?(event, user_id) do
      {:ok, load(event)}
    else
      _ -> {:error, :not_found}
    end
  end

  @doc """
  "I can't make it anymore": out of my calendar, and the poll's author is told. The author
  can't decline their own event: they cancel it (`cancel/2`).
  """
  def decline(%User{} = user, event_id), do: set_going(user, event_id, false)

  @doc "Back in my calendar after declining (the author is told I'm coming after all)."
  def attend(%User{} = user, event_id), do: set_going(user, event_id, true)

  defp set_going(user, event_id, going?) do
    with {:ok, event} <- get_for(user, event_id),
         false <- event.author_id == user.id,
         %Attendee{} = me <- my_row(event, user.id),
         true <- is_nil(me.declined_at) == not going? do
      declined_at = if going?, do: nil, else: DateTime.utc_now() |> DateTime.truncate(:second)

      answer(me, declined_at: declined_at, pending: false)

      event = load(event)

      if going?, do: push_event(user.id, event), else: push_removed(user.id, event.id)
      if event.author_id, do: push_event(event.author_id, event)

      # Declining an invite I never answered is refusing it.
      kind =
        cond do
          going? -> "back"
          me.pending -> "refused"
          true -> "declined"
        end

      notify_author(event, user, kind)
      {:ok, event}
    else
      # The author, or nothing to change.
      true -> {:error, :forbidden}
      false -> {:error, :unchanged}
      {:error, reason} -> {:error, reason}
      _ -> {:error, :not_found}
    end
  end

  @doc "The poll's author calls it off: out of every calendar, and everyone still going is told."
  def cancel(%User{id: user_id} = user, event_id) do
    with {:ok, event} <- get_for(user, event_id),
         true <- event.author_id == user_id do
      # Of the invited server: those who hadn't answered yet (answers are in the rows).
      server_ids =
        if event.invited_server_id,
          do: server_member_ids(event.invited_server_id) -- involved_ids(event),
          else: []

      Repo.delete!(event)
      # The poll stays ended without an event (closing it again won't bring it back).
      Enum.each(involved_ids(event) ++ server_ids, &push_removed(&1, event.id))

      # Those going, and those invited who hadn't answered yet.
      told = (active_ids(event) ++ server_ids) -- [user_id]

      Enum.each(told, fn id ->
        DissonanceWeb.Endpoint.broadcast("user:#{id}", "calendar_notice", %{
          kind: "canceled",
          event: serialize(event),
          by: event.author && event.author.display_name
        })
      end)

      Push.notify_calendar(told, event, "Evento cancelado: #{event.title}", subtitle(event))
      Dissonance.Inbox.calendar(told, "canceled", serialize(event), event.author)

      if event.poll_id, do: Dissonance.Polls.broadcast(event.poll_id)
      {:ok, event}
    else
      false -> {:error, :forbidden}
      error -> error
    end
  end

  # ---------------------------------------------------------------------------
  # Reminders (used by the worker)
  # ---------------------------------------------------------------------------

  @doc """
  Claims the reminders that are due and returns them as `{lead, event, user_id}`:
  `"day"` a day before (only for events set more than a day ahead), `"soon"`
  #{@soon_minutes} minutes before. A single `UPDATE ... RETURNING` per kind, so two
  callers never remind twice. A reminder that is late by more than its lead is skipped.
  """
  def claim_reminders(now \\ DateTime.utc_now()) do
    now = DateTime.truncate(now, :second)
    soon = claim(:reminded_soon_at, now, @soon_minutes * 60, 0)
    # A day ahead, but not once it's time for the "soon" one.
    day = claim(:reminded_day_at, now, @day_seconds, @soon_minutes * 60)

    for {lead, rows} <- [{"day", day}, {"soon", soon}], {event_id, user_id} <- rows do
      {lead, event_id, user_id}
    end
    |> Enum.group_by(fn {_, event_id, _} -> event_id end)
    |> Enum.flat_map(fn {event_id, rows} ->
      case Repo.get(Event, event_id) do
        nil -> []
        event -> Enum.map(rows, fn {lead, _, user_id} -> {lead, load(event), user_id} end)
      end
    end)
  end

  defp claim(field, now, lead, until) do
    window_end = DateTime.add(now, lead, :second)
    not_yet = DateTime.add(now, until, :second)

    events =
      from(e in Event,
        where: e.starts_at > ^not_yet and e.starts_at <= ^window_end,
        select: e.id
      )

    query =
      from(a in Attendee,
        join: e in Event,
        on: e.id == a.event_id,
        where:
          a.event_id in subquery(events) and is_nil(a.declined_at) and not a.pending and
            is_nil(field(a, ^field)),
        select: {a.event_id, a.user_id}
      )

    # A day-before reminder only for events set more than a day ahead: one set for tomorrow
    # morning doesn't remind "tomorrow" right away.
    query =
      if field == :reminded_day_at,
        do: where(query, [_a, e], e.inserted_at <= datetime_add(e.starts_at, -1, "day")),
        else: query

    {_, rows} = Repo.update_all(query, set: [{field, now}])
    rows
  end

  @doc "Tells `user_id` that the event is near (socket, and a push on the phone)."
  def remind(lead, %Event{} = event, user_id) do
    DissonanceWeb.Endpoint.broadcast("user:#{user_id}", "calendar_reminder", %{
      lead: lead,
      event: serialize(event)
    })

    title =
      case lead do
        "day" -> "Amanhã: #{event.title}"
        _ -> "Começa em #{@soon_minutes} min: #{event.title}"
      end

    Push.notify_calendar([user_id], event, title, subtitle(event))

    Dissonance.Inbox.calendar(
      [user_id],
      if(lead == "day", do: "tomorrow", else: "soon"),
      serialize(event)
    )
  end

  @doc "Polls whose time ran out without being handled, that have a dated option."
  def expired_polls(now \\ DateTime.utc_now()) do
    from(p in Poll,
      as: :poll,
      where:
        is_nil(p.scheduled_at) and not p.closed and not is_nil(p.expires_at) and
          p.expires_at <= ^now,
      where:
        exists(
          from o in Option, where: o.poll_id == parent_as(:poll).id and not is_nil(o.starts_at)
        ),
      limit: 50
    )
    |> Repo.all()
  end

  # ---------------------------------------------------------------------------
  # Telling people
  # ---------------------------------------------------------------------------

  defp load(%Event{} = event), do: Repo.preload(event, @preloads, force: true)

  # Going: in their calendar and not an unanswered invite.
  defp going_ids(event),
    do: for(a <- event.attendees, is_nil(a.declined_at) and not a.pending, do: a.user_id)

  # Not out of it: going, or invited and not answered yet.
  defp active_ids(event),
    do: for(a <- event.attendees, is_nil(a.declined_at), do: a.user_id)

  # The line under a notification's title: the poll's option, or the event's description.
  defp subtitle(%Event{option_text: text}) when is_binary(text), do: text
  defp subtitle(%Event{description: text}), do: text || ""

  defp involved_ids(event),
    do: Enum.uniq([event.author_id | Enum.map(event.attendees, & &1.user_id)])

  # `quiet`: it goes into the calendar without a word about it.
  defp push_event(user_id, event, quiet \\ false) do
    payload = if quiet, do: Map.put(serialize(event), :quiet, true), else: serialize(event)
    DissonanceWeb.Endpoint.broadcast("user:#{user_id}", "calendar_event", payload)
  end

  defp push_removed(user_id, event_id),
    do:
      DissonanceWeb.Endpoint.broadcast("user:#{user_id}", "calendar_event_removed", %{
        id: event_id
      })

  # The event was made: a push to the phones of those who have it now (the apps open show it
  # from `calendar_event`).
  defp notify_scheduled(event) do
    Push.notify_calendar(
      going_ids(event),
      event,
      "Na sua agenda: #{event.title}",
      event.option_text
    )
  end

  defp notify_author(%Event{author_id: author_id} = event, %User{} = who, kind) do
    DissonanceWeb.Endpoint.broadcast("user:#{author_id}", "calendar_notice", %{
      kind: kind,
      event: serialize(event),
      by: who.display_name,
      byId: who.id
    })

    title =
      case kind do
        "back" -> "#{who.display_name} vai de novo"
        "accepted" -> "#{who.display_name} aceitou o convite"
        "refused" -> "#{who.display_name} recusou o convite"
        _ -> "#{who.display_name} não vai mais"
      end

    Push.notify_calendar([author_id], event, title, "#{event.title} · #{subtitle(event)}")
    Dissonance.Inbox.calendar([author_id], kind, serialize(event), who)
  end

  @doc "The payload apps get (REST and socket)."
  def serialize(%Event{} = event) do
    {server_id, server_name, channel_name} = place(event)

    %{
      id: event.id,
      # "poll": the most voted date of a poll; "own": made in the calendar.
      kind: if(event.poll_id, do: "poll", else: "own"),
      # Strings for an own event too (""), so apps from before own events still read it.
      pollId: event.poll_id || "",
      optionId: event.option_id,
      title: event.title,
      optionText: event.option_text || "",
      description: event.description,
      startsAt: event.starts_at,
      scope: event.scope,
      channelId: event.channel_id || "",
      serverId: server_id,
      serverName: server_name,
      channelName: channel_name,
      authorId: event.author_id,
      authorName: event.author && event.author.display_name,
      attendees:
        Enum.map(event.attendees, fn a ->
          %{
            id: a.user_id,
            name: a.user && a.user.display_name,
            avatarUrl: a.user && a.user.avatar_url,
            declined: not is_nil(a.declined_at),
            declinedAt: a.declined_at,
            # Invited, not answered yet.
            pending: a.pending
          }
        end),
      # Everyone in this server is invited: a member without an attendee row hasn't answered.
      invitedServer:
        event.invited_server &&
          %{
            id: event.invited_server.id,
            name: event.invited_server.name,
            iconUrl: event.invited_server.icon_url,
            members: member_count(event.invited_server.id)
          },
      insertedAt: event.inserted_at,
      updatedAt: event.updated_at
    }
  end

  defp place(%Event{scope: "channel", channel_id: channel_id}) do
    case Dissonance.Channels.get_channel(channel_id) do
      nil ->
        {nil, nil, nil}

      channel ->
        server = Dissonance.Servers.get_server(channel.server_id)
        {channel.server_id, server && server.name, channel.name}
    end
  end

  defp place(_event), do: {nil, nil, nil}
end
