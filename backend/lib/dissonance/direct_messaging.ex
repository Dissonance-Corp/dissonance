defmodule Dissonance.DirectMessaging do
  @moduledoc """
  The DirectMessaging context.

  Private conversations and their messages: one-to-one ("direct", one per pair of
  friends) and groups (up to `max_group_members/0` people, with a name, an icon and an
  owner).

  Who may talk: in a direct conversation, the two while they are friends. In a group,
  every member; people get into a group only by being added by a friend of theirs.
  """

  import Ecto.Query, warn: false
  alias Dissonance.Repo
  alias Dissonance.Accounts.User
  alias Dissonance.Friendships
  alias Dissonance.DirectMessaging.{Conversation, ConversationMember, DirectMessage}

  # The most people a group holds, the creator included.
  @max_group_members 10

  @doc "The most people a group conversation holds."
  def max_group_members, do: @max_group_members

  # ---------------------------------------------------------------------------
  # Conversations
  # ---------------------------------------------------------------------------

  # Someone from another instance (docs/federation.md section 9). A one-to-one conversation
  # with them is hosted here and mirrored there (`Dissonance.Federation.Direct`); groups
  # across instances come later, and until then they are refused.
  defp remote?(user_ids) do
    ids = Enum.filter(user_ids, &match?({:ok, _}, Ecto.UUID.cast(&1)))
    ids != [] and Repo.exists?(from u in User, where: u.id in ^ids and not is_nil(u.home_domain))
  end

  @doc """
  Gets an existing 1-on-1 conversation between user_a and user_b, or creates a new one.
  """
  def get_or_create_conversation(user_a_id, user_b_id) do
    if user_a_id == user_b_id do
      {:error, :cannot_message_self}
    else
      case find_conversation_between(user_a_id, user_b_id) do
        %Conversation{} = conv ->
          {:ok, conv}

        nil ->
          create_conversation_between(user_a_id, user_b_id)
      end
    end
  end

  @doc """
  Opens the 1-on-1 conversation `user_id` asked for. An existing one opens as is (its
  history stays readable); a new one only between friends, so strangers can't start
  a conversation with anyone.
  """
  def open_conversation(user_id, target_id) do
    cond do
      user_id == target_id -> {:error, :cannot_message_self}
      conv = find_conversation_between(user_id, target_id) -> {:ok, conv}
      not Friendships.friends?(user_id, target_id) -> {:error, :not_friends}
      remote?([target_id]) -> open_remote(user_id, target_id)
      true -> create_conversation_between(user_id, target_id)
    end
  end

  @doc """
  True when `user_id` may send in the conversation. In a direct one: a member who is still
  friends with the other person, so unfriending (or blocking) closes it for both. In a
  group: any member, friends with the others or not.
  """
  def can_send?(conversation_id, user_id) do
    member?(conversation_id, user_id) and
      (kind(conversation_id) == "group" or
         conversation_id
         |> list_member_ids()
         |> Enum.reject(&(&1 == user_id))
         |> Enum.all?(&Friendships.friends?(user_id, &1)))
  end

  @doc "\"direct\" or \"group\"; nil when there is no such conversation."
  def kind(conversation_id) do
    Repo.one(from c in Conversation, where: c.id == ^conversation_id, select: c.kind)
  end

  # Someone of another instance (docs/federation.md section 9): hosted here, mirrored there.
  defp open_remote(user_id, target_id) do
    Dissonance.Federation.Direct.open(Repo.get!(User, user_id), Repo.get!(User, target_id))
  end

  @doc "The direct conversation of these two people, if they have one."
  def direct_between(user_a_id, user_b_id), do: find_conversation_between(user_a_id, user_b_id)

  defp find_conversation_between(user_a_id, user_b_id) do
    # The direct conversation both are in. A group the two share isn't "their" conversation.
    query =
      from cm1 in ConversationMember,
        join: cm2 in ConversationMember,
        on: cm1.conversation_id == cm2.conversation_id,
        join: c in Conversation,
        on: c.id == cm1.conversation_id,
        where: cm1.user_id == ^user_a_id and cm2.user_id == ^user_b_id and c.kind == "direct",
        select: cm1.conversation_id,
        limit: 1

    case Repo.one(query) do
      nil -> nil
      conv_id -> get_conversation_by_id(conv_id)
    end
  end

  defp create_conversation_between(user_a_id, user_b_id) do
    Repo.transaction(fn ->
      conv = %Conversation{} |> Conversation.changeset() |> Repo.insert!()

      %ConversationMember{conversation_id: conv.id, user_id: user_a_id} |> Repo.insert!()
      %ConversationMember{conversation_id: conv.id, user_id: user_b_id} |> Repo.insert!()

      get_conversation_by_id(conv.id)
    end)
  end

  @doc "Gets a conversation by id with preloaded users."
  def get_conversation_by_id(id) do
    Repo.one(
      from c in Conversation,
        where: c.id == ^id,
        preload: [
          users: ^from(u in User, select: [:id, :username, :display_name, :avatar_url, :status])
        ]
    )
  end

  @doc "Gets a conversation by id if the user is a member."
  def get_conversation_for_user(conversation_id, %User{id: user_id}) do
    if member?(conversation_id, user_id) do
      case get_conversation_by_id(conversation_id) do
        nil -> {:error, :not_found}
        conv -> {:ok, conv}
      end
    else
      {:error, :not_a_member}
    end
  end

  @doc "Returns true if user is member of conversation."
  def member?(conversation_id, user_id) do
    Repo.exists?(
      from cm in ConversationMember,
        where: cm.conversation_id == ^conversation_id and cm.user_id == ^user_id
    )
  end

  @doc """
  Lists a user's conversations, each as `conversation_view/3` plus its latest message.

  Groups come only with `groups: true`: apps from before groups expect every conversation
  to have a `recipient` and would fail to read the whole list.
  """
  def list_conversations(%User{id: user_id}, opts \\ []) do
    kinds = if Keyword.get(opts, :groups, false), do: ["direct", "group"], else: ["direct"]

    convs =
      Repo.all(
        from c in Conversation,
          join: cm in ConversationMember,
          on: cm.conversation_id == c.id and cm.user_id == ^user_id,
          where: c.kind in ^kinds,
          order_by: [desc: c.inserted_at]
      )

    ids = Enum.map(convs, & &1.id)
    members = members_of(ids)
    received = last_received(ids, user_id)
    visible = Dissonance.PresenceVisibility.visible_ids(user_id)

    Enum.map(convs, fn c ->
      last_message = get_last_message(c.id)

      c
      |> conversation_view(user_id, members: Map.get(members, c.id, []), visible: visible)
      |> Map.put(
        :lastMessage,
        last_message &&
          %{
            id: last_message.id,
            content: shown_content(last_message),
            encrypted: last_message.encrypted,
            authorId: last_message.author_id,
            kind: last_message.kind,
            insertedAt: last_message.inserted_at
          }
      )
      # When someone else last wrote there (nil: never).
      |> Map.put(:lastReceivedAt, Map.get(received, c.id))
    end)
    |> Enum.sort_by(
      fn conv ->
        case conv.lastMessage do
          %{insertedAt: dt} when not is_nil(dt) -> dt
          _ -> conv.insertedAt
        end
      end,
      {:desc, NaiveDateTime}
    )
  end

  @doc """
  A conversation as `viewer_id` sees it, in the shape the apps read:

    * `kind`, `name`, `iconUrl`, `ownerId` and `members` (who has been there longest first);
    * `recipient`, the other person of a direct conversation (nil for a group);
    * `canSend` (see `can_send?/2`).

  A member's status is shared only with who may see it (`PresenceVisibility`): in a group,
  someone who is neither your friend nor in a server with you shows none.
  """
  def conversation_view(%Conversation{} = c, viewer_id, opts \\ []) do
    members = Keyword.get_lazy(opts, :members, fn -> Map.get(members_of([c.id]), c.id, []) end)

    visible =
      Keyword.get_lazy(opts, :visible, fn ->
        Dissonance.PresenceVisibility.visible_ids(viewer_id)
      end)

    person = fn u ->
      %{
        id: u.id,
        username: u.username,
        displayName: u.display_name,
        avatarUrl: u.avatar_url,
        status: Dissonance.PresenceStatus.shared(u.id, visible)
      }
    end

    # Across instances, each member also has the name the conversation knows them by.
    federated = not is_nil(c.hub_domain) or Enum.any?(members, &remote_username?/1)
    naming = if federated, do: Dissonance.Federation.Direct.naming(c.id) || %{}, else: %{}

    person =
      if federated,
        do: fn u ->
          case naming[u.id] do
            nil -> person.(u)
            name -> Map.put(person.(u), :person, Dissonance.Federation.Direct.person(name))
          end
        end,
        else: person

    group? = c.kind == "group"
    recipient = if group?, do: nil, else: Enum.find(members, &(&1.id != viewer_id))
    in? = Enum.any?(members, &(&1.id == viewer_id))

    %{
      id: c.id,
      kind: c.kind,
      name: c.name,
      iconUrl: c.icon_url,
      ownerId: if(group?, do: owner_id(c, members)),
      members: Enum.map(members, person),
      recipient: recipient && person.(recipient),
      # The apps lock the message box when this is false.
      canSend:
        in? and
          (group? or (not is_nil(recipient) and Friendships.friends?(viewer_id, recipient.id))),
      # End-to-end encryption, once a member turned it on (docs/e2ee.md); nil otherwise.
      e2ee: Dissonance.E2ee.Conversations.summary(c),
      # With someone of another instance (docs/federation.md section 9): encrypted from its
      # first message, so the apps turn it on themselves; and where it is hosted (nil: here).
      e2eeRequired: federated,
      hub: c.hub_domain,
      insertedAt: c.inserted_at
    }
  end

  # A card of another instance's person is named `name@domain`.
  defp remote_username?(%{username: name}) when is_binary(name), do: String.contains?(name, "@")
  defp remote_username?(_), do: false

  @doc """
  The text of a message as the server can show it. An encrypted message has none here:
  apps from before encryption get a fixed line asking to update, and the others ignore
  it and decrypt (`encrypted` says which it is).
  """
  def shown_content(%DirectMessage{encrypted: true, deleted: false}),
    do: Dissonance.E2ee.Conversations.placeholder()

  def shown_content(%DirectMessage{content: content}), do: content

  # The people of each conversation, who has been there longest first.
  defp members_of([]), do: %{}

  defp members_of(conversation_ids) do
    from(cm in ConversationMember,
      join: u in User,
      on: u.id == cm.user_id,
      where: cm.conversation_id in ^conversation_ids,
      order_by: [asc: cm.inserted_at, asc: cm.user_id],
      select: {cm.conversation_id, map(u, [:id, :username, :display_name, :avatar_url])}
    )
    |> Repo.all()
    |> Enum.group_by(&elem(&1, 0), &elem(&1, 1))
  end

  # A group's owner: the one recorded while still a member, else whoever has been there
  # longest (the owner's account was deleted).
  defp owner_id(%Conversation{owner_id: owner_id}, members) do
    cond do
      Enum.any?(members, &(&1.id == owner_id)) -> owner_id
      first = List.first(members) -> first.id
      true -> nil
    end
  end

  # ---------------------------------------------------------------------------
  # Groups
  # ---------------------------------------------------------------------------

  @doc """
  Creates a group of `creator` and `user_ids` (two or more of the creator's friends), up to
  `max_group_members/0` people in all. The same people twice make two groups.

  With friends of other instances it is hosted here and their instances keep a copy
  (`Dissonance.Federation.DirectGroups`).

  `{:error, :too_few | :too_many | :not_friends | :remote | :unreachable}` or a changeset (a
  name too long).
  """
  def create_group(%User{id: creator_id} = creator, user_ids, name \\ nil) do
    others = user_ids |> clean_ids() |> Enum.reject(&(&1 == creator_id))

    cond do
      length(others) < 2 ->
        {:error, :too_few}

      length(others) + 1 > @max_group_members ->
        {:error, :too_many}

      not Enum.all?(others, &Friendships.friends?(creator_id, &1)) ->
        {:error, :not_friends}

      remote?(others) ->
        Dissonance.Federation.DirectGroups.create(creator, others, name)

      true ->
        insert_group(creator_id, others, name)
    end
  end

  @doc false
  # The group's rows: the creator first, the member there longest.
  def insert_group(creator_id, others, name) do
    Repo.transaction(fn ->
      conv =
        case %Conversation{}
             |> Conversation.group_changeset(%{name: name, owner_id: creator_id})
             |> Repo.insert() do
          {:ok, conv} -> conv
          {:error, changeset} -> Repo.rollback(changeset)
        end

      Enum.each([creator_id | others], fn id ->
        Repo.insert!(%ConversationMember{conversation_id: conv.id, user_id: id})
      end)

      conv
    end)
  end

  @doc """
  `actor`, a member of the group, adds `user_ids`: friends of theirs, up to the cap. People
  already in it are skipped. `trusted: true`: the friendships were checked by the actor's own
  instance (someone of another instance adding, `Dissonance.Federation.DirectGroups`), which
  signed who they add (`signed:`), for the instances of the people added.

  `{:ok, %{conversation: conv, added: [ids], message: line}}`, or `{:error, :not_found |
  :not_a_group | :not_a_member | :nothing_to_add | :not_friends | :too_many | :remote |
  :not_encrypted | :unreachable}`.
  """
  def add_members(conversation_id, %User{id: actor_id} = actor, user_ids, opts \\ []) do
    in_group(conversation_id, actor_id, fn conv, member_ids ->
      new = user_ids |> clean_ids() |> Enum.reject(&(&1 in member_ids))

      cond do
        new == [] ->
          {:error, :nothing_to_add}

        length(member_ids) + length(new) > @max_group_members ->
          {:error, :too_many}

        opts[:trusted] != true and not Enum.all?(new, &Friendships.friends?(actor_id, &1)) ->
          {:error, :not_friends}

        true ->
          # People of other instances: their instances take the group first.
          with :ok <-
                 Dissonance.Federation.DirectGroups.before_add(
                   conv,
                   member_ids,
                   new,
                   actor,
                   Keyword.take(opts, [:signed])
                 ) do
            Enum.each(
              new,
              &Repo.insert!(%ConversationMember{conversation_id: conv.id, user_id: &1})
            )

            line = system_line(conv.id, actor, "member_added", %{"users" => names(new)})
            {:ok, %{conversation: conv, added: new, message: line}}
          end
      end
    end)
  end

  @doc """
  Takes `user_id` out of the group. Yourself: you leave. Someone else: only the owner may.

  When the owner leaves, whoever has been there longest becomes the owner; when the last
  person leaves, the conversation and its messages are deleted (`conversation: nil`).

  `{:ok, %{conversation: conv | nil, removed: id, message: line | nil}}`, or `{:error,
  :not_found | :not_a_group | :not_a_member | :not_owner}`.
  """
  def remove_member(conversation_id, %User{id: actor_id} = actor, user_id) do
    in_group(conversation_id, actor_id, fn conv, member_ids ->
      leaving? = user_id == actor_id
      owner = owner_id(conv, Enum.map(member_ids, &%{id: &1}))

      cond do
        user_id not in member_ids ->
          {:error, :not_found}

        not leaving? and owner != actor_id ->
          {:error, :not_owner}

        true ->
          Repo.delete_all(
            from cm in ConversationMember,
              where: cm.conversation_id == ^conv.id and cm.user_id == ^user_id
          )

          case List.delete(member_ids, user_id) do
            [] ->
              Repo.delete!(conv)
              {:ok, %{conversation: nil, removed: user_id, message: nil}}

            [next | _] = left ->
              # `member_ids` is in order of arrival: the first left is there longest.
              conv =
                if owner in left,
                  do: conv,
                  else: conv |> Ecto.Changeset.change(owner_id: next) |> Repo.update!()

              line =
                if leaving?,
                  do: system_line(conv.id, actor, "member_left", %{}),
                  else:
                    system_line(conv.id, actor, "member_removed", %{"users" => names([user_id])})

              {:ok, %{conversation: conv, removed: user_id, message: line}}
          end
      end
    end)
  end

  @doc """
  A member renames the group or changes its icon (`attrs` with `:name` and/or `:icon_url`;
  blank clears). A new name leaves a line in the conversation.

  `{:ok, %{conversation: conv, message: line | nil}}`, a changeset, or `{:error, :not_found
  | :not_a_group | :not_a_member}`.
  """
  def update_group(conversation_id, %User{id: actor_id} = actor, attrs) do
    in_group(conversation_id, actor_id, fn conv, _member_ids ->
      case conv
           |> Conversation.group_changeset(Map.take(attrs, [:name, :icon_url]))
           |> Repo.update() do
        {:ok, updated} ->
          line =
            if updated.name != conv.name,
              do: system_line(conv.id, actor, "renamed", %{"name" => updated.name})

          {:ok, %{conversation: updated, message: line}}

        {:error, changeset} ->
          {:error, changeset}
      end
    end)
  end

  # Runs `fun.(conv, member_ids)` on a group `actor_id` is in, with the conversation's row
  # locked: two people adding at once can't pass the cap together.
  defp in_group(conversation_id, actor_id, fun) do
    Repo.transaction(fn ->
      with {:ok, id} <- Ecto.UUID.cast(conversation_id),
           %Conversation{} = conv <-
             Repo.one(from c in Conversation, where: c.id == ^id, lock: "FOR UPDATE") do
        member_ids =
          Repo.all(
            from cm in ConversationMember,
              where: cm.conversation_id == ^conv.id,
              order_by: [asc: cm.inserted_at, asc: cm.user_id],
              select: cm.user_id
          )

        result =
          cond do
            conv.kind != "group" -> {:error, :not_a_group}
            actor_id not in member_ids -> {:error, :not_a_member}
            true -> fun.(conv, member_ids)
          end

        case result do
          {:ok, value} -> value
          {:error, reason} -> Repo.rollback(reason)
        end
      else
        _ -> Repo.rollback(:not_found)
      end
    end)
  end

  # Ids as a client sent them: only well-formed ones, each once.
  defp clean_ids(ids) when is_list(ids) do
    ids
    |> Enum.flat_map(fn id ->
      case Ecto.UUID.cast(id) do
        {:ok, uuid} -> [uuid]
        :error -> []
      end
    end)
    |> Enum.uniq()
  end

  defp clean_ids(_), do: []

  # Who a line is about, with the name they had then.
  defp names(user_ids) do
    found =
      Repo.all(from u in User, where: u.id in ^user_ids, select: {u.id, u.display_name})
      |> Map.new()

    Enum.map(user_ids, &%{"id" => &1, "name" => Map.get(found, &1)})
  end

  @doc """
  The line a call leaves in the conversation (`Dissonance.DmCalls`): `caller_id` called; `meta`
  says whether it was missed, how long it lasted (`seconds`) and whether it was a video call.
  """
  def call_line(conversation_id, caller_id, meta) do
    %DirectMessage{}
    |> DirectMessage.system_changeset(%{
      conversation_id: conversation_id,
      author_id: caller_id,
      kind: "call",
      meta: meta
    })
    |> Repo.insert()
    |> case do
      {:ok, line} -> {:ok, Repo.preload(line, :author)}
      error -> error
    end
  end

  defp system_line(conversation_id, %User{id: actor_id}, kind, meta) do
    %DirectMessage{}
    |> DirectMessage.system_changeset(%{
      conversation_id: conversation_id,
      author_id: actor_id,
      kind: kind,
      meta: meta
    })
    |> Repo.insert!()
    |> Repo.preload(:author)
  end

  @doc """
  Who hears about a message `author_id` sent in the conversation: the other members, and
  in a group not the ones who blocked the author. `group` is the group's name as a
  notification shows it (nil for a direct conversation).
  """
  def delivery(conversation_id, author_id) do
    others = conversation_id |> list_member_ids() |> Enum.reject(&(&1 == author_id))

    case Repo.get(Conversation, conversation_id) do
      %Conversation{kind: "group"} = conv ->
        %{
          kind: "group",
          recipients: Dissonance.Blocks.without_blockers(others, author_id),
          group: group_title(conv)
        }

      _ ->
        %{kind: "direct", recipients: others, group: nil}
    end
  end

  # A group's name, or its people's names when it has none.
  defp group_title(%Conversation{name: name}) when is_binary(name), do: name

  defp group_title(%Conversation{id: id}) do
    members_of([id])
    |> Map.get(id, [])
    |> Enum.map_join(", ", & &1.display_name)
    |> String.slice(0, Conversation.max_name())
  end

  # `%{conversation_id => when}` of the newest message `user_id` did not write.
  defp last_received([], _user_id), do: %{}

  defp last_received(conversation_ids, user_id) do
    Repo.all(
      from m in DirectMessage,
        where:
          m.conversation_id in ^conversation_ids and m.author_id != ^user_id and
            m.kind == "default" and not m.deleted,
        group_by: m.conversation_id,
        select: {m.conversation_id, max(m.inserted_at)}
    )
    |> Map.new()
  end

  defp get_last_message(conversation_id) do
    Repo.one(
      from m in DirectMessage,
        where: m.conversation_id == ^conversation_id,
        order_by: [desc: m.inserted_at],
        limit: 1
    )
  end

  @doc "Lists member IDs of a conversation."
  def list_member_ids(conversation_id) do
    Repo.all(
      from cm in ConversationMember,
        where: cm.conversation_id == ^conversation_id,
        select: cm.user_id
    )
  end

  # ---------------------------------------------------------------------------
  # Messages
  # ---------------------------------------------------------------------------

  @doc """
  Lists direct messages for a conversation with keyset pagination.
  """
  def list_messages(conversation_id, opts \\ []) do
    limit = Keyword.get(opts, :limit, 50)
    before_id = Keyword.get(opts, :before)

    base =
      from m in DirectMessage,
        where: m.conversation_id == ^conversation_id,
        preload: [author: ^from(u in User, select: [:id, :display_name, :avatar_url])],
        order_by: [desc: m.inserted_at, desc: m.id],
        limit: ^(limit + 1)

    query =
      if before_id do
        case Repo.get(DirectMessage, before_id) do
          nil ->
            base

          ref ->
            from m in base,
              where:
                m.inserted_at < ^ref.inserted_at or
                  (m.inserted_at == ^ref.inserted_at and m.id < ^ref.id)
        end
      else
        base
      end

    results = Repo.all(query)
    has_more = length(results) > limit
    messages = results |> Enum.take(limit) |> Enum.reverse()

    %{messages: messages, has_more: has_more}
  end

  @doc "Gets a message by id."
  def get_message(id) do
    Repo.get(DirectMessage, id) |> Repo.preload(:author)
  end

  @doc """
  Creates a direct message in a conversation.

  `{:error, :encrypted}` in an end-to-end encrypted conversation: there, a message is
  ciphertext in the conversation's sequence (`Dissonance.E2ee.Conversations.append/5`) and
  plain text is never accepted, so nothing can be sent in the clear by mistake or by an
  app from before encryption.
  """
  def create_message(conversation_id, %User{id: author_id} = author, attrs) do
    if Dissonance.E2ee.Conversations.plain_text_refused?(conversation_id) do
      {:error, :encrypted}
    else
      %DirectMessage{}
      |> DirectMessage.changeset(
        attrs
        |> Dissonance.PrivateAttachments.prepare_message(author)
        |> Map.put(:conversation_id, conversation_id)
        |> Map.put(:author_id, author_id)
      )
      |> validate_reply_in_conversation(conversation_id)
      |> Repo.insert()
      |> case do
        {:ok, msg} ->
          Dissonance.LinkPreviews.schedule(DirectMessage, msg, "dm:#{conversation_id}")
          Dissonance.PrivateAttachments.drop_originals(attrs)
          {:ok, Repo.preload(msg, :author)}

        err ->
          err
      end
    end
  end

  @doc """
  The message an encrypted one is to the server: its author, its time, what it replies
  to and the encrypted files it holds (`attachments`, from
  `Dissonance.E2ee.Attachments.from_paths/1`). The text is in the conversation's sequence.
  No link previews: the server cannot read the links.
  """
  def create_encrypted_message(
        conversation_id,
        %User{id: author_id} = author,
        reply_to_id,
        attachments \\ []
      ) do
    %DirectMessage{}
    |> DirectMessage.encrypted_changeset(
      %{
        conversation_id: conversation_id,
        author_id: author_id,
        reply_to_id: reply_to_id
      },
      Dissonance.E2ee.Attachments.claim(attachments, author)
    )
    |> validate_reply_in_conversation(conversation_id)
    |> Repo.insert()
    |> case do
      {:ok, msg} -> {:ok, Repo.preload(msg, :author)}
      err -> err
    end
  end

  # A reply must point at a message of the same conversation — otherwise a
  # client could reference (and leak the existence of) someone else's DM.
  defp validate_reply_in_conversation(changeset, conversation_id) do
    case Ecto.Changeset.get_change(changeset, :reply_to_id) do
      nil ->
        changeset

      id ->
        case Repo.get(DirectMessage, id) do
          %DirectMessage{conversation_id: ^conversation_id} ->
            changeset

          _ ->
            Ecto.Changeset.add_error(
              changeset,
              :reply_to_id,
              "is not a message of this conversation"
            )
        end
    end
  end

  @doc """
  Edits a direct message. An encrypted one is edited through the conversation's sequence
  (an "edit" event): `{:error, :encrypted}` here.
  """
  def edit_message(%DirectMessage{encrypted: true}, _attrs), do: {:error, :encrypted}

  def edit_message(%DirectMessage{} = msg, attrs) do
    now = DateTime.utc_now() |> DateTime.truncate(:second)

    msg
    |> DirectMessage.changeset(Map.put(attrs, :edited_at, now))
    |> Repo.update()
    |> case do
      {:ok, updated} ->
        Dissonance.LinkPreviews.schedule(DirectMessage, updated, "dm:#{updated.conversation_id}")
        {:ok, Repo.preload(updated, :author)}

      err ->
        err
    end
  end

  @doc "The author removes the link previews of their DM; pushes `message_embeds` with none."
  def suppress_embeds(%DirectMessage{} = msg) do
    with {:ok, updated} <-
           msg |> Ecto.Changeset.change(embeds: [], embeds_suppressed: true) |> Repo.update() do
      DissonanceWeb.Endpoint.broadcast("dm:#{msg.conversation_id}", "message_embeds", %{
        id: msg.id,
        embeds: []
      })

      {:ok, updated}
    end
  end

  @doc """
  Soft-deletes a direct message: blanks its content and drops its attachments and link
  previews. The files go with the next `Dissonance.UploadSweeper` run, once nothing else
  refers to them.
  """
  def soft_delete_message(%DirectMessage{} = msg) do
    msg
    |> DirectMessage.changeset(%{deleted: true, content: "[deleted]", attachments: []})
    |> Ecto.Changeset.put_change(:embeds, [])
    |> Repo.update()
    |> case do
      {:ok, deleted} ->
        # An encrypted message: its ciphertext, and that of its edits, goes too.
        if deleted.encrypted, do: Dissonance.E2ee.Conversations.blank_message(deleted.id)
        {:ok, deleted}

      err ->
        err
    end
  end

  @doc "Pins a direct message."
  def pin_message(%DirectMessage{} = msg) do
    msg
    |> DirectMessage.pin_changeset(true)
    |> Repo.update()
    |> case do
      {:ok, updated} -> {:ok, Repo.preload(updated, :author)}
      err -> err
    end
  end

  @doc "Unpins a direct message."
  def unpin_message(%DirectMessage{} = msg) do
    msg
    |> DirectMessage.pin_changeset(false)
    |> Repo.update()
    |> case do
      {:ok, updated} -> {:ok, Repo.preload(updated, :author)}
      err -> err
    end
  end

  @doc "Lists pinned direct messages in a conversation."
  def list_pinned_messages(conversation_id) do
    from(m in DirectMessage,
      where: m.conversation_id == ^conversation_id and m.pinned == true and m.deleted == false,
      preload: [author: ^from(u in User, select: [:id, :display_name, :avatar_url])],
      order_by: [desc: m.inserted_at]
    )
    |> Repo.all()
  end
end
