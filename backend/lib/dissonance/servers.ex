defmodule Dissonance.Servers do
  @moduledoc """
  The Servers context.

  Handles server CRUD, membership, roles, invites, and ownership.
  """

  import Ecto.Query, warn: false
  import Bitwise

  alias Dissonance.Plans
  alias Dissonance.Repo
  alias Dissonance.Accounts.User
  alias Dissonance.Servers.{Server, Role, ServerMember, MemberRole, Invite, Permissions, Ban}
  alias Dissonance.ServerEvents

  # ---------------------------------------------------------------------------
  # Servers — queries
  # ---------------------------------------------------------------------------

  @doc "Returns all servers the given user is a member of, ordered by name."
  def list_for_user(%User{id: user_id}) do
    Repo.all(
      from s in Server,
        join: sm in ServerMember,
        on: sm.server_id == s.id and sm.user_id == ^user_id,
        order_by: s.name,
        preload: [:owner]
    )
  end

  @doc "Gets a server by id. Returns nil if not found."
  def get_server(id), do: Repo.get(Server, id)

  @doc """
  Gets a server by id, preloading roles, categories, channels and member count.
  Returns nil if not found.
  """
  def get_server_detail(id) do
    Repo.one(
      from s in Server,
        where: s.id == ^id,
        preload: [
          :owner,
          roles: ^from(r in Role, order_by: [asc: r.is_default, asc: r.position]),
          channel_categories: ^from(c in Dissonance.Channels.Category, order_by: c.position),
          channels: ^from(ch in Dissonance.Channels.Channel, where: ch.type != "thread", order_by: ch.position)
        ]
    )
  end

  @doc "Returns true if the given user is a member of the given server."
  def member?(%Server{id: server_id}, %User{id: user_id}) do
    Repo.exists?(
      from sm in ServerMember,
        where: sm.server_id == ^server_id and sm.user_id == ^user_id
    )
  end

  @doc "Gets the server membership for a user. Returns nil if not a member."
  def get_membership(%Server{id: server_id}, %User{id: user_id}) do
    Repo.one(
      from sm in ServerMember,
        where: sm.server_id == ^server_id and sm.user_id == ^user_id,
        preload: [:roles]
    )
  end

  @doc "Lists the members of a server with their roles (platform admins inside hidden are left out)."
  def list_members(%Server{id: server_id}) do
    Repo.all(
      from sm in ServerMember,
        where: sm.server_id == ^server_id and not sm.hidden,
        preload: [:user, :roles],
        order_by: sm.joined_at
    )
  end

  # ---------------------------------------------------------------------------
  # Servers — mutations
  # ---------------------------------------------------------------------------

  @doc """
  Creates a new server owned by `owner`.

  Also seeds the default role (@everyone) and adds the owner as a member. The owner holds
  no role: their powers come from `owner_id`.

  Where hosting is charged the server starts on the free plan, or, with `trial: true`, on
  its trial (`Dissonance.Plans.start/1`). A person who already owns as many free and trial
  servers as the plan lets them gets `{:error, {:plan_limit, :owned_servers, max}}`.
  """
  def create_server(%User{} = owner, attrs, opts \\ []) do
    with :ok <- Plans.check_owner(owner.id), do: do_create_server(owner, attrs, opts[:trial] == true)
  end

  defp do_create_server(owner, attrs, trial?) do
    {plan, trial_ends_at} = Plans.start(trial?)

    Repo.transaction(fn ->
      # An invalid server (no name...) is `{:error, changeset}`, which the API answers with
      # 422. `insert!` raised and the request ended in a 500.
      server =
        case %Server{plan: plan, trial_ends_at: trial_ends_at} |> Server.changeset(Map.put(attrs, :owner_id, owner.id)) |> Repo.insert() do
          {:ok, server} -> server
          {:error, changeset} -> Repo.rollback(changeset)
        end

      seed_default_role(server)

      now = DateTime.utc_now() |> DateTime.truncate(:second)

      %ServerMember{}
      |> ServerMember.changeset(%{server_id: server.id, user_id: owner.id, joined_at: now})
      |> Repo.insert!()

      # Automatically seed default category and channel
      {:ok, category} =
        Dissonance.Channels.create_category(server, %{name: "General", position: 0})

      {:ok, _channel} =
        %Dissonance.Channels.Channel{is_default: true}
        |> Dissonance.Channels.Channel.changeset(%{
          name: "geral",
          type: "text",
          server_id: server.id,
          category_id: category.id,
          position: 0
        })
        |> Repo.insert()

      server
    end)
  end

  @doc """
  Updates a server's name, description, icon or cover. Requires owner or manage_server
  permission. On a plan without its own cover, choosing one is
  `{:error, {:plan_limit, :custom_cover, nil}}`.
  """
  def update_server(%Server{} = server, attrs) do
    with {:ok, attrs} <- cover_in_plan(server, attrs) do
      server
      |> Server.changeset(attrs)
      |> Repo.update()
    end
  end

  @cover_keys [:banner_from, :banner_to, "banner_from", "banner_to"]

  # A plan without its own cover refuses a new one. An empty cover is left out instead of
  # saved: the apps show such a server the default cover and send that back, and the
  # colors it had must still be there when it is paid again.
  defp cover_in_plan(server, attrs) do
    cond do
      Plans.allows?(server, :custom_cover) -> {:ok, attrs}
      Enum.any?(@cover_keys, &(Map.get(attrs, &1) not in [nil, ""])) -> Plans.check_allowed(server, :custom_cover)
      true -> {:ok, Map.drop(attrs, @cover_keys)}
    end
  end

  @doc """
  Sets the text channel that receives welcome messages (nil = back to "geral").
  Requires owner or manage_channels; the check lives in the controller.
  """
  def set_welcome_channel(%Server{} = server, nil) do
    server |> Ecto.Changeset.change(welcome_channel_id: nil) |> Repo.update()
  end

  def set_welcome_channel(%Server{id: server_id} = server, channel_id) do
    channel =
      case Ecto.UUID.cast(channel_id) do
        {:ok, id} -> Dissonance.Channels.get_channel(id)
        :error -> nil
      end

    case channel do
      %{server_id: ^server_id, type: "text"} ->
        server |> Ecto.Changeset.change(welcome_channel_id: channel_id) |> Repo.update()

      _ ->
        {:error, :invalid_welcome_channel}
    end
  end

  @doc """
  Deletes a server and all associated data (cascades via FK). `deleted_by` (a user id,
  the owner by default, or a platform admin) is the one whose apps already left it.
  """
  def delete_server(%Server{} = server, deleted_by \\ nil) do
    member_ids = Repo.all(from m in ServerMember, where: m.server_id == ^server.id, select: m.user_id)
    # Whoever pays for its seats stops being charged (docs/hosting-plans.md).
    Dissonance.Billing.server_deleted(server.id)

    with {:ok, _} = result <- Repo.delete(server) do
      # They may no longer share a server with each other (PresenceVisibility).
      Dissonance.PresenceVisibility.changed(member_ids)
      # Everyone's apps leave it; whoever deleted it already did.
      ServerEvents.server_deleted(server, List.delete(member_ids, deleted_by || server.owner_id))
      result
    end
  end

  @doc """
  Passes `server` to `new_owner`, who must be a member (not one inside hidden) and not
  suspended, and not a guest from another instance (docs/federation.md section 7: a server
  belongs to the instance that hosts it, and is run by that instance's own people). Only
  `owner_id` changes: everyone keeps their roles, the old owner included. Members' apps
  refresh. A free server does not go to someone who already owns as many as the plan
  lets them. Returns `{:ok, server}` or
  `{:error, :same_owner | :not_member | :suspended | :guest | {:plan_limit, :owned_servers, max} | changeset}`.
  """
  def transfer_ownership(%Server{} = server, %User{} = new_owner) do
    membership = get_membership(server, new_owner)

    cond do
      new_owner.id == server.owner_id ->
        {:error, :same_owner}

      is_nil(membership) or membership.hidden ->
        {:error, :not_member}

      not is_nil(new_owner.suspended_at) ->
        {:error, :suspended}

      User.guest?(new_owner) ->
        {:error, :guest}

      (refusal = Plans.check_new_owner(server, new_owner.id)) != :ok ->
        refusal

      true ->
        former_owner_id = server.owner_id

        with {:ok, server} <- server |> Server.changeset(%{owner_id: new_owner.id}) |> Repo.update() do
          ServerEvents.server_changed(server.id)
          ServerEvents.notify_server_permissions_changed(server.id)
          # The seats the former owner pays stay theirs: the new owner is told
          # (docs/hosting-plans.md, section 5).
          Dissonance.Billing.ownership_transferred(server, former_owner_id)
          {:ok, server}
        end
    end
  end

  # ---------------------------------------------------------------------------
  # Membership
  # ---------------------------------------------------------------------------

  @doc """
  Adds a user to a server. New members hold no roles: the default role (@everyone)
  applies to everyone implicitly.
  Returns `{:ok, member}` or `{:error, reason}`.
  """
  def add_member(%Server{id: server_id}, %User{id: user_id}, invite \\ nil) do
    now = DateTime.utc_now() |> DateTime.truncate(:second)

    %ServerMember{}
    |> ServerMember.changeset(%{
      server_id: server_id,
      user_id: user_id,
      joined_at: now,
      invite_code: invite && invite.code,
      invited_by_id: invite && invite.created_by
    })
    |> Repo.insert()
  end

  @doc """
  What a moderator sees about one member: their activity in the server (messages,
  messages with links, attachments; deleted messages left out) and how they joined.
  """
  def member_overview(%ServerMember{server_id: server_id, user_id: user_id} = member) do
    messages = member_messages_query(server_id, user_id)

    media =
      from a in Dissonance.Messaging.Attachment,
        join: m in subquery(messages),
        on: m.id == a.message_id

    links = from m in messages, where: ilike(m.content, "%http://%") or ilike(m.content, "%https://%")

    %{
      messages: Repo.aggregate(messages, :count),
      links: Repo.aggregate(links, :count),
      media: Repo.aggregate(media, :count),
      invite_code: member.invite_code,
      invited_by: member.invited_by_id && Repo.get(User, member.invited_by_id)
    }
  end

  @doc """
  The member's messages in the server, newest first, as `{message, channel_name}`.
  Same messages counted by `member_overview/1`. `before_id` pages back from a message;
  `search` keeps only messages containing the text (case-insensitive).
  """
  def member_messages(%ServerMember{server_id: server_id, user_id: user_id}, opts \\ []) do
    limit = min(opts[:limit] || 50, 100)

    # What the server's plan no longer shows is left out here too.
    windowed =
      case Plans.messages_cutoff(server_id) do
        nil -> member_messages_query(server_id, user_id)
        cutoff -> from m in member_messages_query(server_id, user_id), where: m.inserted_at >= ^cutoff
      end

    base =
      from m in windowed,
        order_by: [desc: m.inserted_at, desc: m.id],
        limit: ^limit,
        # serialize_message/1 reads reactions too.
        preload: [:author, :attachments, :channel, reactions: [:user]]

    query =
      case opts[:before_id] && Repo.get(Dissonance.Messaging.Message, opts[:before_id]) do
        nil ->
          base

        pivot ->
          from m in base,
            where: m.inserted_at < ^pivot.inserted_at or (m.inserted_at == ^pivot.inserted_at and m.id < ^pivot.id)
      end

    query =
      case String.trim(opts[:search] || "") do
        "" ->
          query

        text ->
          pattern = "%" <> String.replace(text, ["\\", "%", "_"], &("\\" <> &1)) <> "%"
          from m in query, where: ilike(m.content, ^pattern)
      end

    query
    |> Repo.all()
    |> Enum.map(&{&1, &1.channel.name})
  end

  # Messages the member wrote in the server's channels (not deleted, not automatic ones).
  defp member_messages_query(server_id, user_id) do
    from m in Dissonance.Messaging.Message,
      join: c in Dissonance.Channels.Channel,
      on: c.id == m.channel_id,
      where: c.server_id == ^server_id and m.author_id == ^user_id and not m.deleted and m.kind == "user"
  end

  # ---------------------------------------------------------------------------
  # Platform admins
  #
  # A platform admin (`users.role` "owner" or "admin") can do anything in any server: every
  # permission, above the owner in the hierarchy, and nobody in the server can act on
  # them. They enter servers hidden (`enter_hidden/2`): a membership flagged `hidden`,
  # left out of the member list and of other members' presence, with no welcome message.
  # The admin API records each hidden entry and exit in the admin log.
  # ---------------------------------------------------------------------------

  @doc """
  Servers for the admin search: those whose name, or the name of one of whose channels,
  contains `query` (all of them when blank), by name, at most 50. Each comes with its
  channels, its visible member count and `inside` for `admin_id`: "member", "hidden" or nil.
  """
  def admin_search(query, admin_id) do
    text = String.trim(query || "")

    base = from s in Server, order_by: s.name, limit: 50, preload: [:owner, channels: ^from(c in Dissonance.Channels.Channel, where: c.type != "thread", order_by: c.position)]

    servers =
      case text do
        "" ->
          Repo.all(base)

        text ->
          pattern = "%" <> String.replace(text, ["\\", "%", "_"], &("\\" <> &1)) <> "%"

          Repo.all(
            from s in base,
              where:
                ilike(s.name, ^pattern) or
                  s.id in subquery(from c in Dissonance.Channels.Channel, where: ilike(c.name, ^pattern), select: c.server_id)
          )
      end

    ids = Enum.map(servers, & &1.id)

    counts =
      Repo.all(
        from m in ServerMember,
          where: m.server_id in ^ids and not m.hidden,
          group_by: m.server_id,
          select: {m.server_id, count(m.id)}
      )
      |> Map.new()

    inside =
      Repo.all(
        from m in ServerMember,
          where: m.server_id in ^ids and m.user_id == ^admin_id,
          select: {m.server_id, m.hidden}
      )
      |> Map.new(fn {id, hidden} -> {id, if(hidden, do: "hidden", else: "member")} end)

    Enum.map(servers, &%{server: &1, members: Map.get(counts, &1.id, 0), inside: Map.get(inside, &1.id)})
  end

  @doc "Ids of the servers `user` is in hidden (a MapSet; empty for everyone but platform admins)."
  def hidden_server_ids(%User{id: user_id}) do
    Repo.all(from m in ServerMember, where: m.user_id == ^user_id and m.hidden, select: m.server_id)
    |> MapSet.new()
  end

  @doc """
  Whether the user is a platform admin: the platform owner or an admin (not staff), with
  two-factor sign-in on (R9, `Accounts.PlatformRole.effective/1`).
  """
  def platform_admin?(user_id) do
    Repo.exists?(from u in with_two_factor(), where: u.id == ^user_id and u.role in ["owner", "admin"])
  end

  defp platform_owner?(user_id) do
    Repo.exists?(from u in with_two_factor(), where: u.id == ^user_id and u.role == "owner")
  end

  # Accounts with two-factor on: the same test as Accounts.TwoFactor.enabled?/1.
  defp with_two_factor do
    from u in User, where: not is_nil(u.totp_enabled_at) and not is_nil(u.totp_secret)
  end

  @doc "Takes `user` out of every server they are in hidden (they are no longer a platform admin)."
  def leave_all_hidden(%User{} = user) do
    Repo.all(from m in ServerMember, where: m.user_id == ^user.id and m.hidden, preload: :server)
    |> Enum.each(&leave_hidden(&1.server, user))
  end

  @doc """
  Whether `member` acts as the Dissonance team in their server: a platform admin who isn't
  its owner. What they change there goes to the admin log (`DissonanceWeb.TeamLog`) and the
  people in the server see "Equipe Dissonance" instead of their name.
  """
  def team_actor?(%ServerMember{server_id: server_id, user_id: user_id}) do
    platform_admin?(user_id) and not owner?(server_id, user_id)
  end

  @doc """
  `admin` enters `server` hidden. Already a member (hidden or not): nothing changes.
  `{:error, :forbidden}` for anyone who is not a platform admin.
  """
  def enter_hidden(%Server{} = server, %User{} = admin) do
    if Dissonance.Accounts.PlatformRole.admin_now?(admin),
      do: do_enter_hidden(server, admin),
      else: {:error, :forbidden}
  end

  defp do_enter_hidden(server, admin) do
    case get_membership(server, admin) do
      %ServerMember{} = member ->
        {:ok, member}

      nil ->
        now = DateTime.utc_now() |> DateTime.truncate(:second)

        %ServerMember{hidden: true}
        |> ServerMember.changeset(%{server_id: server.id, user_id: admin.id, joined_at: now})
        |> Repo.insert()
        |> case do
          {:ok, member} ->
            # The admin now sees the members' presence; nobody sees theirs (PresenceVisibility).
            Dissonance.PresenceVisibility.changed([admin.id])
            {:ok, member}

          other ->
            other
        end
    end
  end

  @doc """
  `admin` leaves a server they entered hidden: their open channels close and their apps
  leave it, like any member leaving. `{:error, :not_member}` when not inside hidden.
  """
  def leave_hidden(%Server{} = server, %User{} = admin) do
    case get_membership(server, admin) do
      %ServerMember{hidden: true} = member ->
        with {:ok, _} = result <- Repo.delete(member) do
          ServerEvents.member_removed(server.id, admin.id, "left")
          result
        end

      _ ->
        {:error, :not_member}
    end
  end

  @doc "Removes a user from a server."
  def remove_member(%Server{id: server_id}, %User{id: user_id}) do
    case Repo.get_by(ServerMember, server_id: server_id, user_id: user_id) do
      nil -> {:error, :not_member}
      member -> member |> Repo.delete() |> announce_removal(member, "left")
    end
  end

  # ---------------------------------------------------------------------------
  # Kick and ban
  #
  # Needs "manage members" and a role strictly above the target's (the owner is
  # above everyone and can never be kicked or banned; nobody can target themselves).
  # ---------------------------------------------------------------------------

  @doc "Removes `member` from the server. `actor` is the membership doing it."
  def kick_member(%ServerMember{} = member, %ServerMember{} = actor) do
    with :ok <- require_can_moderate(member, actor) do
      member |> Repo.delete() |> announce_removal(member, "kicked")
    end
  end

  @doc """
  Removes `member` and blocks them from joining again through invites. `reason` is
  optional (trimmed, up to 512 characters) and shows in the server's list of bans.
  """
  def ban_member(%ServerMember{} = member, %ServerMember{} = actor, reason \\ nil) do
    with :ok <- require_can_moderate(member, actor) do
      Repo.transaction(fn ->
        %Ban{}
        |> Ban.changeset(%{
          server_id: member.server_id,
          user_id: member.user_id,
          banned_by_id: actor.user_id,
          reason: clean_reason(reason)
        })
        |> Repo.insert!(on_conflict: :nothing, conflict_target: [:server_id, :user_id])

        Repo.delete!(member)
      end)
      |> announce_removal(member, "banned")
    end
  end

  # After the membership is gone: their open channels close, they leave the calls and the
  # apps follow (ServerEvents.member_removed/3). Errors pass through untouched.
  defp announce_removal({:ok, _} = result, %ServerMember{} = member, reason) do
    ServerEvents.member_removed(member.server_id, member.user_id, reason)
    result
  end

  defp announce_removal(other, _member, _reason), do: other

  @doc "Whether the user is banned from the server."
  def banned?(server_id, user_id) do
    Repo.exists?(from b in Ban, where: b.server_id == ^server_id and b.user_id == ^user_id)
  end

  @doc "The server's bans, newest first, with the banned user and who banned them."
  def list_bans(server_id) do
    Repo.all(
      from b in Ban,
        where: b.server_id == ^server_id,
        order_by: [desc: b.inserted_at],
        preload: [:user, :banned_by]
    )
  end

  @doc """
  Lifts the ban of `user_id`: they can join again through an invite (they are not added
  back). `{:error, :not_found}` when they weren't banned.
  """
  def unban(server_id, user_id) do
    case Ecto.UUID.cast(user_id) do
      {:ok, user_id} ->
        case Repo.delete_all(from b in Ban, where: b.server_id == ^server_id and b.user_id == ^user_id) do
          {0, _} -> {:error, :not_found}
          {_, _} -> {:ok, :unbanned}
        end

      :error ->
        {:error, :not_found}
    end
  end

  # ---------------------------------------------------------------------------
  # Timeouts: for a while the member reads but can't send, react, vote or join calls.
  # The same rank rules as kicking. It ends on its own (a past `timed_out_until`).
  # ---------------------------------------------------------------------------

  # 60 s, 5 min, 10 min, 1 h, 1 day, 1 week (the apps offer these).
  @timeout_durations [60, 300, 600, 3600, 86_400, 604_800]

  @doc "The timeout lengths accepted, in seconds."
  def timeout_durations, do: @timeout_durations

  @doc """
  Times `member` out for `seconds` (one of `timeout_durations/0`), or lifts it with 0.
  When timed out while in one of the server's calls, they are dropped from it. The
  members' apps are told (`server_changed`), and the member list carries `timedOutUntil`.
  """
  def timeout_member(%ServerMember{} = member, %ServerMember{} = actor, seconds, reason \\ nil) do
    with :ok <- require_can_moderate(member, actor),
         :ok <- valid_timeout(seconds) do
      until =
        if seconds == 0,
          do: nil,
          else: DateTime.utc_now() |> DateTime.add(seconds, :second) |> DateTime.truncate(:second)

      changes = [timed_out_until: until, timeout_reason: until && clean_reason(reason)]

      with {:ok, updated} <- member |> Ecto.Changeset.change(changes) |> Repo.update() do
        if until, do: Dissonance.Voice.drop_from_call(updated)
        ServerEvents.server_changed(member.server_id)
        {:ok, updated}
      end
    end
  end

  defp valid_timeout(seconds) when seconds == 0 or seconds in @timeout_durations, do: :ok
  defp valid_timeout(_), do: {:error, :invalid_duration}

  @doc "When the user's timeout in the server ends, or nil when they aren't timed out."
  def timed_out_until(server_id, user_id) do
    now = DateTime.utc_now()

    Repo.one(
      from sm in ServerMember,
        where: sm.server_id == ^server_id and sm.user_id == ^user_id and sm.timed_out_until > ^now,
        select: sm.timed_out_until
    )
  end

  @doc "`timed_out_until/2` for the server of a channel (polls, voice)."
  def timed_out_in_channel(channel_id, user_id) do
    now = DateTime.utc_now()

    with {:ok, channel_id} <- Ecto.UUID.cast(channel_id) do
      Repo.one(
        from sm in ServerMember,
          join: c in Dissonance.Channels.Channel,
          on: c.server_id == sm.server_id,
          where: c.id == ^channel_id and sm.user_id == ^user_id and sm.timed_out_until > ^now,
          select: sm.timed_out_until
      )
    else
      _ -> nil
    end
  end

  # A moderator's note: trimmed, nil when empty, at most 512 characters.
  defp clean_reason(reason) when is_binary(reason) do
    case String.trim(reason) do
      "" -> nil
      text -> String.slice(text, 0, 512)
    end
  end

  defp clean_reason(_), do: nil

  @doc """
  `:ok` when `actor` may act on `member` with `permission` (kick and ban use "manage members";
  silencing and disconnecting from calls use their own permissions): same server, not
  themselves, not the owner (unless the actor is a platform admin), and a rank strictly
  above the target's.
  """
  def require_can_moderate(member, actor, permission \\ Permissions.manage_members()) do
    cond do
      member.server_id != actor.server_id -> {:error, :not_found}
      member.user_id == actor.user_id -> {:error, :self}
      owner?(member.server_id, member.user_id) and not platform_admin?(actor.user_id) -> {:error, :hierarchy}
      not has_permission?(actor, permission) -> {:error, :forbidden}
      moderation_rank(actor) < moderation_rank(member) -> :ok
      true -> {:error, :hierarchy}
    end
  end

  # Lower is higher up (platform admin -2, owner -1, then role positions); members without
  # roles sit at the bottom.
  defp moderation_rank(member), do: top_role_position(member) || 1_000_000

  # ---------------------------------------------------------------------------
  # Roles
  #
  # Like Discord: a member holds any number of roles and their permissions are the
  # union of the default role (@everyone, implicit for everyone) and every role they
  # hold. Roles are ranked by `position` (0 = top); the default role is always last.
  # Someone with "manage roles" can only touch roles strictly below their own highest
  # role and can only grant permissions they have themselves. The owner can do anything.
  # ---------------------------------------------------------------------------

  @doc "Lists all roles for a server, top to bottom, the default role last."
  def list_roles(%Server{id: server_id}) do
    Repo.all(from r in Role, where: r.server_id == ^server_id, order_by: [asc: r.is_default, asc: r.position])
  end

  @doc "Gets a role by id."
  def get_role(id), do: Repo.get(Role, id)

  @doc "Gets the default role (is_default: true, shown as @everyone) for a server."
  def get_default_role(%Server{id: server_id}) do
    Repo.get_by(Role, server_id: server_id, is_default: true)
  end

  @doc """
  Number of members holding each role: %{role_id => count}. The default role is not
  included, nor a platform admin inside hidden.
  """
  def role_member_counts(%Server{id: server_id}) do
    Repo.all(
      from mr in MemberRole,
        join: r in Role,
        on: r.id == mr.role_id,
        join: m in ServerMember,
        on: m.id == mr.member_id,
        where: r.server_id == ^server_id and not m.hidden,
        group_by: mr.role_id,
        select: {mr.role_id, count(mr.member_id)}
    )
    |> Map.new()
  end

  @doc "The member's effective permission bitmask (all permissions for the owner and platform admins)."
  def member_permissions(%ServerMember{id: member_id, server_id: server_id, user_id: user_id}) do
    if owner?(server_id, user_id) or platform_admin?(user_id) do
      Permissions.all_permissions()
    else
      Repo.all(
        from r in Role,
          left_join: mr in MemberRole,
          on: mr.role_id == r.id and mr.member_id == ^member_id,
          where: r.server_id == ^server_id and (r.is_default or not is_nil(mr.member_id)),
          select: r.permissions
      )
      |> Enum.reduce(0, &bor/2)
    end
  end

  @doc "Checks if a member has the given permission bit."
  def has_permission?(%ServerMember{} = member, permission) do
    Permissions.has_permission?(member_permissions(member), permission)
  end

  @doc "Creates a role at the bottom of the list (just above the default one). `actor` is the membership doing it."
  def create_role(%Server{} = server, %ServerMember{} = actor, attrs) do
    with :ok <- require_manage_roles(actor),
         :ok <- require_grantable(actor, 0, attrs) do
      position =
        (Repo.one(
           from r in Role,
             where: r.server_id == ^server.id and not r.is_default,
             select: max(r.position)
         ) || -1) + 1

      attrs =
        attrs
        |> Map.take(["name", "color", "hoist", "permissions"])
        |> Map.put_new_lazy("name", fn -> next_default_role_name(server) end)
        |> Map.put_new("permissions", default_permissions_of(server))
        |> Map.merge(%{"server_id" => server.id, "position" => position, "is_default" => false})

      %Role{} |> Role.changeset(attrs) |> Repo.insert() |> ServerEvents.after_change(server.id)
    end
  end

  @doc "Updates name, color, hoist or permissions. The default role only takes permissions."
  def update_role(%Role{} = role, %ServerMember{} = actor, attrs) do
    allowed = if role.is_default, do: ["permissions"], else: ["name", "color", "hoist", "permissions"]

    with :ok <- require_can_manage(actor, role),
         :ok <- require_grantable(actor, role.permissions, attrs),
         :ok <- require_no_everyone_moderation(role, attrs) do
      case role |> Role.changeset(Map.take(attrs, allowed)) |> Repo.update() do
        {:ok, updated_role} ->
          if Map.has_key?(attrs, "permissions") do
            ServerEvents.notify_server_permissions_changed(updated_role.server_id)
            Dissonance.Voice.sync_server_voice_permissions(updated_role.server_id)
          end

          ServerEvents.server_changed(updated_role.server_id)
          {:ok, updated_role}

        error ->
          error
      end
    end
  end

  @doc "Deletes a role. The default role can never be deleted."
  def delete_role(%Role{is_default: true}, _actor), do: {:error, :default_role}

  def delete_role(%Role{} = role, %ServerMember{} = actor) do
    with :ok <- require_can_manage(actor, role) do
      case Repo.delete(role) do
        {:ok, deleted_role} ->
          ServerEvents.notify_server_permissions_changed(deleted_role.server_id)
          Dissonance.Voice.sync_server_voice_permissions(deleted_role.server_id)
          ServerEvents.server_changed(deleted_role.server_id)
          {:ok, deleted_role}

        error ->
          error
      end
    end
  end

  @doc """
  Reorders the non-default roles. `role_ids` lists every one of them, top to bottom.
  Roles at or above the actor's highest role must keep their place.
  """
  def reorder_roles(%Server{} = server, %ServerMember{} = actor, role_ids) when is_list(role_ids) do
    current_ids = server |> list_roles() |> Enum.reject(& &1.is_default) |> Enum.map(& &1.id)

    with :ok <- require_manage_roles(actor),
         :ok <- require_same_roles(current_ids, role_ids),
         :ok <- require_untouched_above(actor, current_ids, role_ids) do
      Repo.transaction(fn ->
        role_ids
        |> Enum.with_index()
        |> Enum.each(fn {id, index} ->
          from(r in Role, where: r.id == ^id) |> Repo.update_all(set: [position: index])
        end)

        list_roles(server)
      end)
      |> ServerEvents.after_change(server.id)
    end
  end

  def reorder_roles(_server, _actor, _role_ids), do: {:error, :invalid_order}

  @doc "Gives `role` to `member`. Idempotent."
  def add_member_role(%ServerMember{} = member, %Role{} = role, %ServerMember{} = actor) do
    with :ok <- require_assignable(member, role, actor) do
      %MemberRole{member_id: member.id, role_id: role.id}
      |> Repo.insert(on_conflict: :nothing)

      perms = member_permissions(member)
      ServerEvents.permissions_updated(member.server_id, member.user_id, perms)
      Dissonance.Voice.sync_member_voice_permissions(member.server_id, member.user_id)
      ServerEvents.server_changed(member.server_id)
      {:ok, role}
    end
  end

  @doc "Takes `role` away from `member`. Idempotent."
  def remove_member_role(%ServerMember{} = member, %Role{} = role, %ServerMember{} = actor) do
    with :ok <- require_assignable(member, role, actor) do
      from(mr in MemberRole, where: mr.member_id == ^member.id and mr.role_id == ^role.id)
      |> Repo.delete_all()

      perms = member_permissions(member)
      ServerEvents.permissions_updated(member.server_id, member.user_id, perms)
      Dissonance.Voice.sync_member_voice_permissions(member.server_id, member.user_id)
      ServerEvents.server_changed(member.server_id)
      {:ok, role}
    end
  end

  @doc """
  Position of the member's highest role: -3 for the platform owner and -2 for a platform
  admin (both above the server owner; an admin never acts on another admin or on the
  platform owner), -1 for the owner, nil when they hold none.
  """
  def top_role_position(%ServerMember{id: member_id, server_id: server_id, user_id: user_id}) do
    cond do
      platform_owner?(user_id) ->
        -3

      platform_admin?(user_id) ->
        -2

      owner?(server_id, user_id) ->
        -1

      true ->
        Repo.one(
          from mr in MemberRole,
            join: r in Role,
            on: r.id == mr.role_id,
            where: mr.member_id == ^member_id,
            select: min(r.position)
        )
    end
  end

  defp owner?(server_id, user_id) do
    Repo.exists?(from s in Server, where: s.id == ^server_id and s.owner_id == ^user_id)
  end

  # Role names are unique per server: "novo cargo", then "novo cargo 2", "novo cargo 3"...
  defp next_default_role_name(%Server{id: server_id}) do
    taken =
      Repo.all(from r in Role, where: r.server_id == ^server_id, select: r.name)
      |> MapSet.new()

    Stream.iterate(1, &(&1 + 1))
    |> Stream.map(fn
      1 -> "novo cargo"
      n -> "novo cargo #{n}"
    end)
    |> Enum.find(&(not MapSet.member?(taken, &1)))
  end

  defp default_permissions_of(%Server{} = server) do
    case get_default_role(server) do
      %Role{permissions: perms} -> perms
      nil -> Permissions.default_permissions()
    end
  end

  defp require_manage_roles(actor) do
    if has_permission?(actor, Permissions.manage_roles()), do: :ok, else: {:error, :forbidden}
  end

  # The default role is below everyone, so anyone with "manage roles" can edit it.
  defp require_can_manage(actor, %Role{is_default: true}), do: require_manage_roles(actor)

  defp require_can_manage(actor, %Role{position: position}) do
    with :ok <- require_manage_roles(actor) do
      case top_role_position(actor) do
        top when is_integer(top) and top < position -> :ok
        _ -> {:error, :hierarchy}
      end
    end
  end

  defp require_assignable(_member, %Role{is_default: true}, _actor), do: {:error, :default_role}

  defp require_assignable(%ServerMember{server_id: member_server}, %Role{server_id: role_server}, _actor)
       when member_server != role_server,
       do: {:error, :not_found}

  defp require_assignable(member, role, actor) do
    with :ok <- require_can_manage(actor, role),
         :ok <- require_holds(actor, role),
         do: require_outranks(member, actor)
  end

  # A role carries only permissions the actor has themselves: "manage roles" alone can't hand
  # out (or take away) a role with "manage members" or "manage server" (the owner has them all).
  defp require_holds(actor, %Role{permissions: permissions}) do
    if band(permissions || 0, bnot(member_permissions(actor))) == 0, do: :ok, else: {:error, :hierarchy}
  end

  # Someone else's roles change only when they rank below the actor (the owner ranks above
  # everyone, and nobody else touches the owner's). Their own roles, within the two checks
  # above, give them nothing they didn't have.
  defp require_outranks(member, actor) do
    cond do
      member.user_id == actor.user_id -> :ok
      owner?(member.server_id, member.user_id) and not platform_admin?(actor.user_id) -> {:error, :hierarchy}
      moderation_rank(actor) < moderation_rank(member) -> :ok
      true -> {:error, :hierarchy}
    end
  end

  # Nobody can hand out a permission they do not have themselves (the owner has them all).
  defp require_grantable(actor, current_perms, attrs) do
    case attrs["permissions"] do
      nil ->
        :ok

      new_perms when is_integer(new_perms) ->
        added = band(new_perms, bnot(current_perms))
        if band(added, bnot(member_permissions(actor))) == 0, do: :ok, else: {:error, :hierarchy}

      _ ->
        {:error, :invalid_permissions}
    end
  end

  # The default role (@everyone) never carries moderation permissions (R8).
  defp require_no_everyone_moderation(%Role{is_default: true}, %{"permissions" => perms}) when is_integer(perms) do
    if band(perms, Permissions.moderation_permissions()) == 0, do: :ok, else: {:error, :everyone_moderation}
  end

  defp require_no_everyone_moderation(_role, _attrs), do: :ok

  defp require_same_roles(current_ids, new_ids) do
    if Enum.sort(current_ids) == Enum.sort(new_ids), do: :ok, else: {:error, :invalid_order}
  end

  # Roles at or above the actor's highest role keep their place; only the ones below move.
  defp require_untouched_above(actor, current_ids, new_ids) do
    case top_role_position(actor) do
      # The owner and platform admins.
      top when is_integer(top) and top < 0 ->
        :ok

      nil ->
        if current_ids == new_ids, do: :ok, else: {:error, :hierarchy}

      top ->
        locked = top + 1
        if Enum.take(current_ids, locked) == Enum.take(new_ids, locked), do: :ok, else: {:error, :hierarchy}
    end
  end

  # ---------------------------------------------------------------------------
  # Invites
  # ---------------------------------------------------------------------------

  @doc "Creates a new invite for a server."
  def create_invite(%Server{} = server, %User{} = creator, opts \\ []) do
    code = generate_invite_code()
    max_uses = Keyword.get(opts, :max_uses)

    expires_at =
      case Keyword.get(opts, :expires_in_hours) do
        nil -> nil
        hours -> DateTime.utc_now() |> DateTime.add(hours * 3600, :second) |> DateTime.truncate(:second)
      end

    %Invite{}
    |> Invite.changeset(%{
      server_id: server.id,
      created_by: creator.id,
      code: code,
      max_uses: max_uses,
      expires_at: expires_at
    })
    |> Repo.insert()
  end

  @doc "Gets an invite by code."
  def get_invite_by_code(code) when is_binary(code) do
    Repo.get_by(Invite, code: code)
  end

  @doc """
  Consumes an invite — validates, increments uses, adds user to server. A server whose
  plan has no room for one more member answers `{:error, {:plan_limit, :members, max}}`.
  """
  def consume_invite(code, %User{} = user) when is_binary(code) do
    Repo.transaction(fn ->
      # Locked: two people can't both take the last use.
      case Repo.one(from i in Invite, where: i.code == ^code, lock: "FOR UPDATE") do
        nil -> Repo.rollback(:not_found)
        invite -> join_with!(invite, user)
      end
    end)
    |> case do
      {:ok, {server, _member}} = result ->
        announce_join(server)
        result

      other ->
        other
    end
  end

  @doc """
  The invite `code` for someone who has no account yet, locked, or nil
  (`Accounts.server_invite_signup?/0`). Not one made by a guest of another instance or by
  somebody suspended: they bring no accounts to this instance.
  """
  def lock_signup_invite(code) when is_binary(code) do
    Repo.one(
      from i in Invite,
        join: u in User,
        on: u.id == i.created_by,
        where: i.code == ^code and is_nil(u.home_domain) and is_nil(u.suspended_at),
        lock: fragment("FOR UPDATE OF ?", i)
    )
  end

  @doc """
  Uses the (locked) invite up and adds the user to its server: `{server, member}`. Only
  inside a transaction, which it rolls back when they can't join. `announce_join/1` goes
  after the commit.
  """
  def join_with!(%Invite{} = invite, %User{} = user) do
    cond do
      not Invite.valid?(invite) ->
        Repo.rollback(:expired)

      banned?(invite.server_id, user.id) ->
        Repo.rollback(:banned)

      true ->
        server = Plans.lock_server!(invite.server_id)

        cond do
          # Its owner keeps people from other instances out (docs/federation.md 7.2).
          User.guest?(user) and not server.allow_guests ->
            Repo.rollback(:guests_not_allowed)

          member?(server, user) ->
            Repo.rollback(:already_member)

          (full = Plans.check(server, :members, fn -> Plans.member_count(server.id) end)) != :ok ->
            {:error, reason} = full
            Repo.rollback(reason)

          true ->
            Repo.update_all(
              from(i in Invite, where: i.id == ^invite.id),
              inc: [uses: 1]
            )

            case add_member(server, user, invite) do
              {:ok, member} -> {server, member}
              {:error, reason} -> Repo.rollback(reason)
            end
        end
    end
  end

  @doc """
  The new member and everyone already there now see each other's presence, and everyone's
  member list gains them at once. Sent after the commit: the apps refetch the server when
  they hear it.
  """
  def announce_join(%Server{id: server_id}) do
    Dissonance.PresenceVisibility.server_changed(server_id)
    ServerEvents.server_changed(server_id)
  end

  @doc "Lists all invites for a server."
  def list_invites(%Server{id: server_id}) do
    Repo.all(
      from i in Invite,
        where: i.server_id == ^server_id,
        preload: [:creator],
        order_by: [desc: i.inserted_at]
    )
  end

  @doc "Revokes (deletes) an invite."
  def revoke_invite(%Invite{} = invite), do: Repo.delete(invite)

  # ---------------------------------------------------------------------------
  # Private helpers
  # ---------------------------------------------------------------------------

  # Only the default role (@everyone). The owner's powers come from `owner_id`, not from a
  # role; Admin and Moderator are suggestions the roles screen offers to create (R7).
  defp seed_default_role(%Server{id: server_id}) do
    %Role{}
    |> Role.changeset(%{
      server_id: server_id,
      name: "Member",
      permissions: Permissions.default_permissions(),
      position: 0,
      is_default: true
    })
    |> Repo.insert!()
  end

  defp generate_invite_code do
    :crypto.strong_rand_bytes(6) |> Base.url_encode64(padding: false)
  end
end
