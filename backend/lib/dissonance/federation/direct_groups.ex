defmodule Dissonance.Federation.DirectGroups do
  @moduledoc """
  Groups across instances (docs/federation.md 9.2): a group with people of several instances.
  Like a one-to-one conversation across instances (`Dissonance.Federation.Direct`), it is
  hosted by its creator's instance, the hub, and every instance with someone in it keeps a
  copy, a follower. Its sequence, files, deleting and pinning go the same way.

  **Who is in it** is the hub's to say:

    * Made with people of other instances, each of their instances takes its copy at once
      (`POST /api/federation/v1/dm` with `kind: "group"`); all must, or nothing is made. The
      same for an instance whose first person is added later.
    * After any change (someone added, removed or leaving, a new name) the hub sends every
      follower the whole group: name, owner, members in order of arrival, and the line it
      left ("Ana added Bruno") (`dm.group`). An instance whose last person left gets it too,
      and drops its copy.
    * A follower keeps its own people in the copy only when they are friends with whoever
      added them, as within one instance. Who added them is the hub's word when it is one of
      the hub's own people. For someone of a third instance, their home must have signed
      that they added that person to that group (`Dissonance.Federation.GroupAdds`): the hub
      passes it on, and can't make one.
    * A follower's people change the group through their instance, which asks the hub as
      them (`POST /api/federation/v1/dm/:id/group`): the hub applies its usual rules (only
      the owner removes someone else) and the follower keeps the hub's answer. Adding, the
      follower checks they are friends (the hub cannot) and signs who adds whom. From the
      hub's answer it takes, of its own people, only the ones that person asked to add.

  People are named between instances by their home and their id there (`ref/1`): someone of
  a third instance becomes a card here as anywhere else, and the follower reads their devices
  and key packages through the hub, never from their home (`Direct.refresh_devices/2`).

  A group that is not encrypted turns encryption on before someone of another instance is
  added (`{:error, :not_encrypted}`).
  """

  import Ecto.Query
  require Logger

  alias Dissonance.{DirectMessaging, Friendships, Repo}
  alias Dissonance.Accounts.User
  alias Dissonance.DirectMessaging.{Conversation, ConversationMember, DirectMessage}
  alias Dissonance.Federation
  alias Dissonance.Federation.{Cards, Client, Direct, GroupAdds, Outbox, Peers}
  alias DissonanceWeb.DmEvents

  # ---------------------------------------------------------------------------
  # People and groups on the wire
  # ---------------------------------------------------------------------------

  @doc "Someone as the instances of a group name them: their home, and their id and name there."
  def ref(%User{home_domain: nil} = user),
    do: user |> Cards.person() |> Map.put("domain", Federation.domain())

  def ref(%User{home_domain: domain} = user) do
    %{
      "domain" => domain,
      "id" => user.home_user_id,
      "username" => String.replace_suffix(user.username, "@" <> domain, ""),
      "displayName" => user.display_name,
      "avatar" => Cards.avatar_url(user)
    }
  end

  @doc """
  The account here of someone a group names, as `source` (the instance that sent it) names
  them: one of this instance's people, or the card of someone of another instance, made if
  needed. Only `source`'s own people have their card updated; someone of a third instance gets
  one made if there is none (`Cards.ensure/2`). Nil when it names nobody, and for someone of an
  instance the team blocked: a hub can't bring them in, or their lines, through itself.
  """
  def resolve(%{"domain" => domain, "id" => id} = ref, source)
      when is_binary(domain) and is_binary(id) do
    cond do
      domain == Federation.domain() ->
        with {:ok, id} <- Ecto.UUID.cast(id),
             %User{home_domain: nil} = user <- Repo.get(User, id) do
          user
        else
          _ -> nil
        end

      domain == source ->
        case Cards.upsert(domain, ref) do
          {:ok, card} -> card
          _ -> nil
        end

      Peers.blocked?(domain) ->
        nil

      true ->
        case Cards.ensure(domain, ref) do
          {:ok, card} -> card
          _ -> nil
        end
    end
  end

  def resolve(_ref, _source), do: nil

  @doc "A group as its hub tells the others: its name, owner and members in order of arrival."
  def view(%Conversation{} = c) do
    members = member_users(c.id)
    owner = Enum.find(members, &(&1.id == c.owner_id)) || List.first(members)
    %{"name" => c.name, "owner" => owner && ref(owner), "members" => Enum.map(members, &ref/1)}
  end

  defp member_users(conversation_id) do
    Repo.all(
      from u in User,
        join: m in ConversationMember,
        on: m.user_id == u.id,
        where: m.conversation_id == ^conversation_id,
        order_by: [asc: m.inserted_at, asc: m.user_id]
    )
  end

  @doc "A line about the group (\"Ana added Bruno\") as the hub tells the others."
  def line_view(nil), do: nil

  def line_view(%DirectMessage{} = line) do
    line = Repo.preload(line, :author)

    %{
      "id" => line.id,
      "kind" => line.kind,
      "author" => line.author && ref(line.author),
      "meta" => meta_out(line.meta),
      "insertedAt" => line.inserted_at
    }
  end

  # The people a line names carry who they are, so each instance names them by its own ids.
  defp meta_out(%{"users" => users} = meta) when is_list(users) do
    ids = for %{"id" => id} <- users, {:ok, id} <- [Ecto.UUID.cast(id)], do: id
    people = Repo.all(from u in User, where: u.id in ^ids) |> Map.new(&{&1.id, &1})

    users =
      Enum.map(users, fn user ->
        case people[user["id"]] do
          nil -> user
          person -> Map.put(user, "ref", ref(person))
        end
      end)

    %{meta | "users" => users}
  end

  defp meta_out(meta), do: meta

  defp meta_in(%{"users" => users} = meta, source) when is_list(users) do
    users =
      Enum.map(users, fn user ->
        case resolve(user["ref"], source) do
          %User{id: id} -> user |> Map.put("id", id) |> Map.delete("ref")
          nil -> Map.delete(user, "ref")
        end
      end)

    %{meta | "users" => users}
  end

  defp meta_in(meta, _source) when is_map(meta), do: meta
  defp meta_in(_meta, _source), do: %{}

  # ---------------------------------------------------------------------------
  # The hub
  # ---------------------------------------------------------------------------

  @doc """
  `creator` makes a group with `other_ids` (in that order), some of them of other instances:
  each of those instances takes its copy before it exists here. `{:ok, conversation}`, or
  `{:error, :remote | :unreachable | changeset}`.
  """
  def create(%User{} = creator, other_ids, name) do
    people = people(other_ids)

    if reachable?(people) do
      Repo.transaction(fn ->
        conv =
          case DirectMessaging.insert_group(creator.id, other_ids, name) do
            {:ok, conv} -> conv
            {:error, reason} -> Repo.rollback(reason)
          end

        case tell(domains(people), conv, [creator | people], creator, nil) do
          :ok -> conv
          :error -> Repo.rollback(:unreachable)
        end
      end)
    else
      {:error, :remote}
    end
  end

  @doc false
  # Called by `DirectMessaging.add_members/4` with the group's row locked, before adding
  # `new_ids` to `member_ids`: people of other instances may join only an encrypted group,
  # of instances this one talks to, and an instance with no copy yet takes one first.
  # `opts[:signed]`: what the actor's home signed, when they are of another instance.
  def before_add(%Conversation{} = conv, member_ids, new_ids, %User{} = actor, opts \\ []) do
    new = people(new_ids)
    remote = Enum.filter(new, & &1.home_domain)

    cond do
      remote == [] ->
        :ok

      not reachable?(remote) ->
        {:error, :remote}

      is_nil(conv.e2ee) and people(member_ids) |> Enum.all?(&is_nil(&1.home_domain)) ->
        {:error, :not_encrypted}

      true ->
        fresh = domains(remote) -- domains(people(member_ids))
        members = people(member_ids) ++ new

        case tell(fresh, conv, members, actor, opts[:signed]) do
          :ok -> :ok
          :error -> {:error, :unreachable}
        end
    end
  end

  defp people(ids) do
    found = Repo.all(from u in User, where: u.id in ^ids) |> Map.new(&{&1.id, &1})
    for id <- ids, user = found[id], do: user
  end

  defp domains(people),
    do: people |> Enum.map(& &1.home_domain) |> Enum.reject(&is_nil/1) |> Enum.uniq()

  # People of other instances only when federation is on, and of instances this one talks to.
  defp reachable?(people) do
    Federation.enabled?() and people |> domains() |> Enum.all?(&Peers.allowed?/1)
  end

  # Each of `domains` takes a copy of the group `conv` with `members`, added by `by` (with
  # what their home signed, `signed`, when they are of another instance). All of them, or
  # none: the ones that took it drop it again.
  defp tell(domains, conv, members, by, signed) do
    owner = Enum.find(members, &(&1.id == conv.owner_id)) || List.first(members)

    body =
      with_signed(
        %{
          "conversation" => conv.id,
          "kind" => "group",
          "from" => ref(by),
          "group" => %{
            "name" => conv.name,
            "owner" => ref(owner),
            "members" => Enum.map(members, &ref/1)
          }
        },
        signed
      )

    Enum.reduce_while(domains, [], fn domain, told ->
      case Client.request(domain, "POST", "/api/federation/v1/dm", body) do
        {:ok, status, _} when status in [200, 201] ->
          {:cont, [domain | told]}

        other ->
          Logger.info("[Federation] #{domain} did not take group #{conv.id}: #{inspect(other)}")
          drop(told, conv.id)
          {:halt, :error}
      end
    end)
    |> case do
      :error -> :error
      _told -> :ok
    end
  end

  defp with_signed(body, nil), do: body
  defp with_signed(body, signed), do: Map.put(body, "signed", signed)

  defp drop(domains, conversation_id) do
    for domain <- domains,
        do:
          Outbox.enqueue(domain, "dm.group", %{
            "conversation" => conversation_id,
            "group" => %{"members" => []}
          })
  end

  @doc """
  A group hosted here changed (`line` is what it left, `actor` who did it): every follower
  gets the whole group, and so do `opts[:also]` (the instance of someone who left), but not
  `opts[:except]` (the instance that asked, which keeps the answer). `opts[:signed]`: what
  the home of an actor of another instance signed about who they added.
  """
  def changed(conversation_id, line, actor, opts \\ []) do
    also = Keyword.get(opts, :also, [])

    case Repo.get(Conversation, conversation_id) do
      %Conversation{hub_domain: nil, kind: "group"} = c ->
        domains = Enum.uniq(Direct.followers(c) ++ also) -- [opts[:except]]

        if domains != [] do
          body =
            with_signed(
              %{
                "conversation" => c.id,
                "group" => view(c),
                "by" => actor && ref(actor),
                "line" => line_view(line)
              },
              opts[:signed]
            )

          for domain <- domains, do: Outbox.enqueue(domain, "dm.group", body)
        end

        :ok

      # The last person left: the conversation is gone, and its id stays this instance's.
      nil ->
        left!(conversation_id, Federation.domain(), List.wrap(actor && actor.id))
        drop(Enum.reject(also, &(&1 == opts[:except])), conversation_id)
        :ok

      _ ->
        :ok
    end
  end

  @doc "The instances of these people (to tell the one of someone who left)."
  def domains_of(user_ids), do: user_ids |> people() |> domains()

  @doc false
  # POST /api/federation/v1/dm/:id/group {as, action, …}: one of `domain`'s people changes a
  # group hosted here. `{:ok, %{group, line}}` (what the asking instance keeps) or an error of
  # `DirectMessaging`.
  def change_for(domain, conversation_id, %{"as" => as, "action" => action} = body) do
    with {:ok, c} <- Direct.related_conversation(domain, conversation_id),
         nil <- c.hub_domain,
         %User{} = card <- Cards.get(domain, as),
         {:ok, result} <- run(action, c, card, body, domain) do
      told_here(action, c.id, result)

      changed(c.id, result[:message], card,
        except: domain,
        also: result[:also] || [],
        signed: result[:signed]
      )

      group =
        case Repo.get(Conversation, c.id) do
          nil -> %{"members" => []}
          conv -> view(conv)
        end

      {:ok, %{group: group, line: line_view(result[:message])}}
    else
      {:error, _} = error -> error
      _ -> {:error, :not_found}
    end
  end

  def change_for(_domain, _conversation_id, _body), do: {:error, :invalid}

  # Only people of instances this one talks to (or its own) are named in a change. The asking
  # instance vouches for its own people being friends of whoever adds them; this one's people
  # only join a friend. A third instance's are checked at their home, which takes the asking
  # instance's word for who adds them, not this hub's: what it signed (`GroupAdds`) goes on
  # to them, and without it nobody of a third instance is added.
  defp run("add", c, card, %{"users" => refs} = body, domain)
       when is_list(refs) and refs != [] do
    people =
      Enum.map(refs, fn
        %{"domain" => d} = ref when is_binary(d) ->
          if d == Federation.domain() or Peers.allowed?(d), do: resolve(ref, domain)

        _ ->
          nil
      end)

    {signed, named} =
      case GroupAdds.verify(body["signed"], domain, card.home_user_id, c.id) do
        {:ok, named, _at} -> {body["signed"], named}
        {:error, _} -> {nil, []}
      end

    third? = &(is_binary(&1.home_domain) and &1.home_domain != domain)

    cond do
      Enum.any?(people, &is_nil/1) ->
        {:error, :not_found}

      Enum.any?(people, &(is_nil(&1.home_domain) and not Friendships.friends?(&1.id, card.id))) ->
        {:error, :not_friends}

      Enum.any?(people, &(third?.(&1) and {&1.home_domain, &1.home_user_id} not in named)) ->
        {:error, :unsigned}

      true ->
        with {:ok, result} <-
               DirectMessaging.add_members(c.id, card, Enum.map(people, & &1.id),
                 trusted: true,
                 signed: signed
               ),
             do: {:ok, Map.put(result, :signed, signed)}
    end
  end

  defp run("remove", c, card, %{"user" => ref}, domain) do
    case resolve(ref, domain) do
      nil ->
        {:error, :not_found}

      user ->
        with {:ok, result} <- DirectMessaging.remove_member(c.id, card, user.id),
             do: {:ok, Map.put(result, :also, domains_of([user.id]))}
    end
  end

  defp run("rename", c, card, %{"name" => name}, _domain) when is_binary(name) or is_nil(name),
    do: DirectMessaging.update_group(c.id, card, %{name: name})

  defp run(_action, _c, _card, _body, _domain), do: {:error, :invalid}

  # This instance's people with it open hear of it, as when one of them did it.
  defp told_here("add", id, %{added: added, message: line}) do
    DmEvents.system_line(id, line)
    DmEvents.created(added, id)
    DmEvents.updated(id)
  end

  defp told_here("remove", id, %{conversation: conv, removed: removed, message: line}) do
    DmEvents.removed(removed, id)

    if conv do
      DmEvents.system_line(id, line)
      DmEvents.updated(id)
    end
  end

  defp told_here("rename", id, %{message: line}) do
    DmEvents.system_line(id, line)
    DmEvents.updated(id)
  end

  # ---------------------------------------------------------------------------
  # The follower
  # ---------------------------------------------------------------------------

  @doc "The group `id` if it is hosted elsewhere and `user` is in it (their changes go there)."
  def elsewhere(id, %User{id: user_id}) do
    with {:ok, id} <- Ecto.UUID.cast(id),
         %Conversation{kind: "group", hub_domain: hub} = c when is_binary(hub) <-
           Repo.get(Conversation, id),
         true <- DirectMessaging.member?(c.id, user_id) do
      c
    else
      _ -> nil
    end
  end

  @doc """
  `user` changes a group hosted elsewhere (`action`: `"add"` with the ids of friends,
  `"remove"` with an id, yourself to leave, `"rename"` with a name). The hub decides; its
  answer is kept here at once. `{:ok, conversation | nil}` (nil: no longer in it), or an error
  as `DirectMessaging` gives it, or `:unreachable`.
  """
  def forward(%Conversation{hub_domain: hub} = c, %User{} = user, action, arg) do
    with {:ok, body} <- forward_body(c, user, action, arg) do
      # Of this instance's people, the hub's answer brings in only the ones `user` asked for.
      asked =
        for %{"domain" => d, "id" => id} <- body["users"] || [], d == Federation.domain(), do: id

      body = Map.merge(body, %{"as" => user.id, "action" => action})

      case Client.request(hub, "POST", "/api/federation/v1/dm/#{c.id}/group", body,
             timeout: 30_000
           ) do
        {:ok, 200, %{"group" => group} = answer} ->
          apply_group(
            hub,
            %{"conversation" => c.id, "group" => group, "line" => answer["line"]},
            {user, asked}
          )

          {:ok, Repo.get(Conversation, c.id)}

        {:ok, _status, %{"error" => error}} ->
          {:error, refusal(error)}

        _ ->
          {:error, :unreachable}
      end
    end
  end

  # Adding: friends of theirs, which only this instance can tell. It signs who adds whom:
  # the instances of the people added take that from it, not from the hub.
  defp forward_body(c, user, "add", ids) when is_list(ids) do
    ids = ids |> Enum.filter(&is_binary/1) |> Enum.uniq()
    found = people(Enum.filter(ids, &match?({:ok, _}, Ecto.UUID.cast(&1))))

    cond do
      found == [] ->
        {:error, :nothing_to_add}

      length(found) != length(ids) ->
        {:error, :not_found}

      not Enum.all?(found, &Friendships.friends?(user.id, &1.id)) ->
        {:error, :not_friends}

      true ->
        refs = Enum.map(found, &ref/1)
        {:ok, %{"users" => refs, "signed" => GroupAdds.sign(c.id, user.id, refs)}}
    end
  end

  defp forward_body(_c, _user, "remove", id) do
    case people([id]) do
      [person] -> {:ok, %{"user" => ref(person)}}
      _ -> {:error, :not_found}
    end
  end

  defp forward_body(_c, _user, "rename", name), do: {:ok, %{"name" => name}}
  defp forward_body(_c, _user, _action, _arg), do: {:error, :invalid}

  @refusals ~w(not_found not_a_group not_a_member not_owner not_friends too_many nothing_to_add remote not_encrypted)
  defp refusal(error) when error in @refusals, do: String.to_existing_atom(error)
  defp refusal(_error), do: :unreachable

  @doc false
  # POST /api/federation/v1/dm with kind "group" (made with people here, or the first of them
  # added) and dm.group (any change): the copy follows the hub's group. `{:ok, id}` or an error.
  # `local_by`: one of this instance's people made the change (the hub's answer to them), as
  # `{user, ids}`, the ids being who of this instance they asked to add.
  def apply_group(domain, body, local_by \\ nil)

  def apply_group(domain, %{"conversation" => id, "group" => %{} = group} = body, local_by) do
    with {:ok, id} <- Ecto.UUID.cast(id),
         members when is_list(members) <- group["members"] || [],
         people = Enum.map(members, &resolve(&1, domain)),
         false <- Enum.any?(people, &is_nil/1) do
      by = local_by || remote_by(body, id, people, domain)

      case Repo.get(Conversation, id) do
        nil ->
          if left_elsewhere?(id, domain),
            do: {:error, :not_found},
            else: follow(domain, id, nil, group, people, body, by)

        %Conversation{kind: "group", hub_domain: ^domain} = c ->
          follow(domain, id, c, group, people, body, by)

        _ ->
          {:error, :not_found}
      end
    else
      _ -> {:error, :invalid}
    end
  end

  def apply_group(_domain, _body, _local_by), do: {:error, :invalid}

  # Who the hub says added people, as `{user, who of this instance they may have added}`: one
  # of the group's members, of another instance. This instance's own people only act through
  # this instance (`forward/4`), never in a hub's name. One of the hub's own people: the hub's
  # word (`:any`, each still only as a friend of theirs). Someone of a third instance: only
  # with what their home signed, about this group, and only the people it names. A hub that
  # knows of a friend of someone here, elsewhere, can't add them in that friend's name.
  defp remote_by(body, id, people, domain) do
    case resolve(body["from"] || body["by"], domain) do
      %User{home_domain: home} = by when is_binary(home) ->
        cond do
          not Enum.any?(people, &(&1.id == by.id)) -> nil
          home == domain -> {by, :any}
          true -> signed_by(body["signed"], by, id)
        end

      _ ->
        nil
    end
  end

  defp signed_by(signed, %User{home_domain: home} = by, id) do
    with true <- Peers.allowed?(home),
         {:ok, named, at} <- GroupAdds.verify(signed, home, by.home_user_id, id) do
      gone = left_since(id, at)
      {by, for({d, user_id} <- named, d == Federation.domain(), user_id not in gone, do: user_id)}
    else
      _ -> nil
    end
  end

  @doc false
  # dm.group from the outbox.
  def handle_group(domain, body) do
    apply_group(domain, body)
    :ok
  end

  defp follow(domain, id, existing, group, people, body, by) do
    here = for %User{home_domain: nil, id: user_id} <- people, do: user_id
    current = if existing, do: DirectMessaging.list_member_ids(id), else: []

    # This instance's people newly in it: only the ones `by` added, and only their friends.
    {fresh, kept} = Enum.split_with(here, &(&1 not in current))

    welcome =
      case by do
        {%User{id: by_id}, added} ->
          Enum.filter(
            fresh,
            &((added == :any or &1 in added) and Friendships.friends?(&1, by_id))
          )

        nil ->
          []
      end

    wanted =
      for u <- people, is_binary(u.home_domain) or u.id in kept or u.id in welcome, do: u.id

    cond do
      kept == [] and welcome == [] ->
        if existing, do: unfollow(existing, current)
        if is_nil(existing) and fresh != [], do: {:error, :not_friends}, else: {:ok, id}

      true ->
        owner = resolve(group["owner"], domain)
        owner_id = if owner && owner.id in wanted, do: owner.id, else: hd(wanted)

        {:ok, line} =
          Repo.transaction(fn ->
            conv =
              existing ||
                Repo.insert!(%Conversation{id: id, kind: "group", hub_domain: domain})

            conv
            |> Ecto.Changeset.change(name: group["name"], owner_id: owner_id)
            |> Repo.update!()

            Repo.delete_all(
              from m in ConversationMember,
                where: m.conversation_id == ^id and m.user_id not in ^wanted
            )

            for user_id <- wanted,
                user_id not in current,
                do: Repo.insert!(%ConversationMember{conversation_id: id, user_id: user_id})

            insert_line(id, body["line"], domain, Enum.uniq(wanted ++ current))
          end)

        left!(id, domain, current -- wanted)
        locals = fn ids -> Enum.filter(ids, &(&1 in here)) end
        DmEvents.created(locals.(wanted -- current), id)
        for user_id <- current -- wanted, do: DmEvents.removed(user_id, id)
        DmEvents.system_line(id, line)
        DmEvents.updated(id)
        {:ok, id}
    end
  end

  # None of this instance's people are in it any more: its copy goes.
  defp unfollow(%Conversation{} = c, current) do
    Repo.delete!(c)
    left!(c.id, c.hub_domain, current)
    for user_id <- current, do: DmEvents.removed(user_id, c.id)
    :ok
  end

  # Who left a group, and its hub, for as long as what an adder's home signed is valid
  # (`GroupAdds`): the hub relays it to every follower, so with the copy gone, another one
  # could host a group of that id here and put them back with it. The id stays the hub's,
  # and a statement from before someone left doesn't bring them back.
  defp left!(_id, _hub, []), do: :ok

  defp left!(id, hub, user_ids) do
    now = System.os_time(:second)

    from(d in "federation_group_departures", where: d.left_at < ^(now - GroupAdds.max_age()))
    |> Repo.delete_all()

    rows =
      for user_id <- user_ids,
          do: %{
            conversation_id: Ecto.UUID.dump!(id),
            user_id: Ecto.UUID.dump!(user_id),
            hub_domain: hub,
            left_at: now
          }

    Repo.insert_all("federation_group_departures", rows,
      on_conflict: {:replace, [:hub_domain, :left_at]},
      conflict_target: [:conversation_id, :user_id]
    )

    :ok
  end

  defp left_elsewhere?(id, domain) do
    since = System.os_time(:second) - GroupAdds.max_age()

    Repo.exists?(
      from d in "federation_group_departures",
        where:
          d.conversation_id == type(^id, Ecto.UUID) and d.hub_domain != ^domain and
            d.left_at > ^since
    )
  end

  defp left_since(id, at) do
    Repo.all(
      from d in "federation_group_departures",
        where: d.conversation_id == type(^id, Ecto.UUID) and d.left_at >= ^at,
        select: type(d.user_id, Ecto.UUID)
    )
  end

  # The hub's line, with the same id (once), by someone who is or was just in the group.
  defp insert_line(conversation_id, %{"id" => id, "kind" => kind} = line, domain, people) do
    with {:ok, id} <- Ecto.UUID.cast(id),
         true <- kind in DirectMessage.system_kinds(),
         nil <- Repo.get(DirectMessage, id),
         %User{} = author <- resolve(line["author"], domain),
         true <- author.id in people do
      Repo.insert!(%DirectMessage{
        id: id,
        conversation_id: conversation_id,
        author_id: author.id,
        kind: kind,
        meta: meta_in(line["meta"], domain),
        inserted_at: naive(line["insertedAt"])
      })
      |> Repo.preload(:author)
    else
      _ -> nil
    end
  end

  defp insert_line(_conversation_id, _line, _domain, _people), do: nil

  defp naive(value) when is_binary(value) do
    case NaiveDateTime.from_iso8601(value) do
      {:ok, at} -> NaiveDateTime.truncate(at, :second)
      _ -> NaiveDateTime.utc_now() |> NaiveDateTime.truncate(:second)
    end
  end

  defp naive(_), do: NaiveDateTime.utc_now() |> NaiveDateTime.truncate(:second)
end
