defmodule DissonanceWeb.ServerController do
  use DissonanceWeb, :controller

  alias Dissonance.{Servers, Channels, Plans}
  alias DissonanceWeb.PlanLimit
  alias Dissonance.Servers.Permissions
  alias Dissonance.Accounts.PlatformRole

  # Apply ServerMemberPlug for all actions that need server membership
  plug DissonanceWeb.ServerMemberPlug when action in [:update, :delete, :transfer, :leave,
    :list_invites, :create_invite, :delete_invite, :plan]

  # Per-user limits (Dissonance.RateLimit)
  plug DissonanceWeb.Throttle, :server_create when action in [:create]
  plug DissonanceWeb.Throttle, :invite_create when action in [:create_invite]

  # GET /api/invites/:code (public — no auth)
  def preview_invite(conn, %{"code" => code}) do
    case Servers.get_invite_by_code(code) do
      nil ->
        conn |> put_status(:not_found) |> json(%{error: "invite not found"})

      invite ->
        if Dissonance.Servers.Invite.valid?(invite) do
          server = Servers.get_server(invite.server_id)
          json(conn, %{data: %{
            code: invite.code,
            serverName: server && server.name,
            serverIcon: server && server.icon_url,
            uses: invite.uses,
            maxUses: invite.max_uses,
            expiresAt: invite.expires_at
          }})
        else
          conn |> put_status(:gone) |> json(%{error: "invite expired or exhausted"})
        end
    end
  end

  # GET /api/servers
  # `hidden: true` on the servers a platform admin is in without being seen.
  def index(conn, _params) do
    user = conn.assigns.current_user
    servers = Servers.list_for_user(user)
    hidden = Servers.hidden_server_ids(user)
    plans = Plans.table()
    json(conn, %{data: Enum.map(servers, &Map.put(serialize_server(&1, plans), :hidden, MapSet.member?(hidden, &1.id)))})
  end

  # POST /api/servers
  def create(conn, params) do
    attrs = %{
      name: params["name"],
      description: params["description"]
    }

    # `trial: true`: start with the trial of the paid plan, where the instance offers one.
    case Servers.create_server(conn.assigns.current_user, attrs, trial: params["trial"] in [true, "true"]) do
      {:ok, server} ->
        conn |> put_status(:created) |> json(%{data: serialize_server(server)})

      # They already own as many free servers as the plan lets one person have.
      {:error, {:plan_limit, key, max}} ->
        PlanLimit.refuse(conn, key, max)

      {:error, changeset} ->
        conn |> put_status(:unprocessable_entity) |> json(%{errors: format_errors(changeset)})
    end
  end

  # GET /api/servers/:server_id/plan
  # The server's hosting plan, its limits and what it uses of each (docs/hosting-plans.md).
  # `data` is null on an instance that does not charge for hosting: there are no plans there.
  def plan(conn, _params) do
    server = conn.assigns.server

    data =
      if Plans.billing?() do
        limits =
          server
          |> Plans.limits()
          |> Map.merge(%{
            emojis: Dissonance.Emojis.max_emojis(server),
            stickers: Dissonance.Stickers.max_stickers(server),
            sounds: Dissonance.Soundboard.max_sounds(server)
          })

        %{
          plan: server.plan,
          seats: server.seats,
          # The seats a paid server lacks for its members: while any, `limits` are the
          # free plan's.
          seatsShort: Plans.seats_short(server),
          trialEndsAt: if(server.plan == "trial", do: server.trial_ends_at),
          limits: Plans.to_json(limits),
          usage: Plans.to_json(Plans.usage(server))
        }
      end

    json(conn, %{data: data})
  end

  # GET /api/servers/:server_id
  def show(conn, %{"server_id" => id}) do
    case Servers.get_server_detail(id) do
      nil ->
        conn |> put_status(:not_found) |> json(%{error: "not found"})

      server ->
        if Servers.member?(server, conn.assigns.current_user) do
          members = Servers.list_members(server)
          categories = Channels.list_categories(server)
          # A platform admin can do anything here (Servers.member_permissions/1): the apps
          # show them everything the owner sees.
          detail =
            server
            |> serialize_server_detail(members, categories)
            |> Map.put(:viewerIsPlatformAdmin, PlatformRole.admin_now?(conn.assigns.current_user))

          json(conn, %{data: detail})
        else
          conn |> put_status(:forbidden) |> json(%{error: "not a member"})
        end
    end
  end

  # PATCH /api/servers/:server_id
  # Profile fields need "manage server"; the welcome channel needs "manage channels".
  def update(conn, %{"server_id" => _id} = params) do
    server = conn.assigns.server
    membership = conn.assigns.membership
    profile = Map.take(params, ["name", "description", "icon_url", "banner_from", "banner_to", "allow_guests"])
    welcome? = Map.has_key?(params, "welcome_channel_id")

    cond do
      profile != %{} and not Servers.has_permission?(membership, Permissions.manage_server()) ->
        conn |> put_status(:forbidden) |> json(%{error: "insufficient permissions"})

      welcome? and not Servers.has_permission?(membership, Permissions.manage_channels()) ->
        conn |> put_status(:forbidden) |> json(%{error: "insufficient permissions"})

      true ->
        with {:ok, server} <- if(profile == %{}, do: {:ok, server}, else: Servers.update_server(server, profile)),
             {:ok, server} <-
               if(welcome?, do: Servers.set_welcome_channel(server, params["welcome_channel_id"]), else: {:ok, server}) do
          json(conn, %{data: serialize_server(server)})
        else
          {:error, :invalid_welcome_channel} ->
            conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid_welcome_channel"})

          # A cover of its own on a plan without one.
          {:error, {:plan_limit, key, max}} ->
            PlanLimit.refuse(conn, key, max)

          {:error, cs} ->
            conn |> put_status(:unprocessable_entity) |> json(%{errors: format_errors(cs)})
        end
    end
  end

  # DELETE /api/servers/:server_id
  def delete(conn, %{"server_id" => _id, "confirm" => "true"}) do
    server = conn.assigns.server

    user = conn.assigns.current_user
    owner? = is_owner?(server, user)

    # The owner, or a platform admin (recorded in the admin log).
    unless owner? or PlatformRole.admin_now?(user) do
      conn |> put_status(:forbidden) |> json(%{error: "only the owner can delete the server"}) |> halt()
    else
      case Servers.delete_server(server, user.id) do
        {:ok, _} ->
          unless owner? do
            Dissonance.Accounts.log_admin_action(user, "server.delete", "server", server.id, %{
              name: server.name,
              ip: DissonanceWeb.ClientIP.get(conn)
            })
          end

          send_resp(conn, :no_content, "")

        {:error, _} ->
          conn |> put_status(:unprocessable_entity) |> json(%{error: "could not delete server"})
      end
    end
  end

  def delete(conn, _params) do
    conn |> put_status(:bad_request) |> json(%{error: "pass confirm=true to delete"})
  end

  # POST /api/servers/:server_id/transfer  {"user_id": "..."}
  # The owner passes the server to another member. A platform admin can too (when the
  # owner is suspended or gone, say); that goes to the admin log.
  def transfer(conn, params) do
    server = conn.assigns.server
    user = conn.assigns.current_user
    owner? = is_owner?(server, user)

    new_owner =
      case Ecto.UUID.cast(params["user_id"] || "") do
        {:ok, id} -> Dissonance.Accounts.get_user(id)
        :error -> nil
      end

    cond do
      not owner? and not PlatformRole.admin_now?(user) ->
        conn |> put_status(:forbidden) |> json(%{error: "only the owner can transfer the server"})

      is_nil(new_owner) ->
        conn |> put_status(:unprocessable_entity) |> json(%{error: "new owner is not a member"})

      true ->
        case Servers.transfer_ownership(server, new_owner) do
          {:ok, updated} ->
            unless owner? do
              Dissonance.Accounts.log_admin_action(user, "server.transfer", "server", server.id, %{
                name: server.name,
                from: server.owner_id,
                to: new_owner.id,
                ip: DissonanceWeb.ClientIP.get(conn)
              })
            end

            json(conn, %{data: serialize_server(updated)})

          {:error, :same_owner} ->
            conn |> put_status(:unprocessable_entity) |> json(%{error: "already the owner"})

          {:error, :not_member} ->
            conn |> put_status(:unprocessable_entity) |> json(%{error: "new owner is not a member"})

          {:error, :suspended} ->
            conn |> put_status(:unprocessable_entity) |> json(%{error: "new owner is suspended"})

          # A guest from another instance (docs/federation.md section 7).
          {:error, :guest} ->
            conn |> put_status(:unprocessable_entity) |> json(%{error: "new owner is a guest"})

          # A free server, and the new owner already has as many as one person can.
          {:error, {:plan_limit, key, max}} ->
            PlanLimit.refuse(conn, key, max)

          {:error, _} ->
            conn |> put_status(:unprocessable_entity) |> json(%{error: "could not transfer the server"})
        end
    end
  end

  # POST /api/servers/join
  def join(conn, %{"code" => code}) do
    case Servers.consume_invite(code, conn.assigns.current_user) do
      {:ok, {server, _member}} ->
        post_welcome_message(server, conn.assigns.current_user)
        conn |> put_status(:ok) |> json(%{data: serialize_server(server)})

      {:error, :not_found} ->
        conn |> put_status(:not_found) |> json(%{error: "invite not found"})

      {:error, :expired} ->
        conn |> put_status(:gone) |> json(%{error: "invite expired or exhausted"})

      # The server's id goes back (they are in it): an app sent here by an invite opens it.
      {:error, :already_member} ->
        invite = Servers.get_invite_by_code(code)
        conn |> put_status(:conflict) |> json(%{error: "already a member", serverId: invite && invite.server_id})

      {:error, :banned} ->
        conn |> put_status(:forbidden) |> json(%{error: "banned"})

      {:error, :guests_not_allowed} ->
        conn |> put_status(:forbidden) |> json(%{error: "guests_not_allowed"})

      # The server's plan has no room for one more member.
      {:error, {:plan_limit, key, max}} ->
        PlanLimit.refuse(conn, key, max)

      {:error, _} ->
        conn |> put_status(:unprocessable_entity) |> json(%{error: "could not join server"})
    end
  end

  def join(conn, _params) do
    conn |> put_status(:bad_request) |> json(%{error: "code is required"})
  end

  # Greets a new member in the server's first text channel. Best effort: a
  # failure here must never make the join itself fail. Only the channel topic is
  # notified (no per-member "new message" sound for every join).
  @doc false
  # Also for someone who signs up with the server's invite (PasswordAuthController).
  def post_welcome_message(server, user) do
    case Dissonance.Messaging.create_welcome_message(server, user) do
      {:ok, message} ->
        DissonanceWeb.Endpoint.broadcast(
          "channel:#{message.channel_id}",
          "new_message",
          DissonanceWeb.MessagesController.serialize_message(message)
        )

      {:error, reason} ->
        require Logger
        Logger.warning("[ServerController] Welcome message not posted reason=#{inspect(reason)}")
    end
  end

  # DELETE /api/servers/:server_id/members/me
  def leave(conn, _params) do
    server = conn.assigns.server
    user = conn.assigns.current_user

    cond do
      is_owner?(server, user) ->
        conn |> put_status(:bad_request) |> json(%{error: "owner cannot leave; transfer ownership first"})

      # A platform admin inside hidden: the exit goes to the admin log.
      conn.assigns.membership.hidden ->
        Servers.leave_hidden(server, user)

        Dissonance.Accounts.log_admin_action(user, "server.leave_hidden", "server", server.id, %{
          name: server.name,
          ip: DissonanceWeb.ClientIP.get(conn)
        })

        send_resp(conn, :no_content, "")

      true ->
        Servers.remove_member(server, user)
        send_resp(conn, :no_content, "")
    end
  end

  # GET /api/servers/:server_id/invites
  def list_invites(conn, _params) do
    server = conn.assigns.server
    membership = conn.assigns.membership

    unless is_owner?(server, conn.assigns.current_user) or
             Servers.has_permission?(membership, Permissions.manage_invites()) do
      conn |> put_status(:forbidden) |> json(%{error: "insufficient permissions"}) |> halt()
    else
      invites = Servers.list_invites(server)
      json(conn, %{data: Enum.map(invites, &serialize_invite/1)})
    end
  end

  # POST /api/servers/:server_id/invites
  def create_invite(conn, params) do
    server = conn.assigns.server
    membership = conn.assigns.membership

    unless is_owner?(server, conn.assigns.current_user) or
             Servers.has_permission?(membership, Permissions.manage_invites()) do
      conn |> put_status(:forbidden) |> json(%{error: "insufficient permissions"}) |> halt()
    else
      opts =
        []
        |> then(fn o -> if params["max_uses"], do: Keyword.put(o, :max_uses, params["max_uses"]), else: o end)
        |> then(fn o -> if params["expires_in_hours"], do: Keyword.put(o, :expires_in_hours, params["expires_in_hours"]), else: o end)

      case Servers.create_invite(server, conn.assigns.current_user, opts) do
        {:ok, invite} ->
          conn |> put_status(:created) |> json(%{data: serialize_invite(invite)})

        {:error, cs} ->
          conn |> put_status(:unprocessable_entity) |> json(%{errors: format_errors(cs)})
      end
    end
  end

  # DELETE /api/servers/:server_id/invites/:code
  def delete_invite(conn, %{"code" => code}) do
    server = conn.assigns.server
    membership = conn.assigns.membership

    unless is_owner?(server, conn.assigns.current_user) or
             Servers.has_permission?(membership, Permissions.manage_invites()) do
      conn |> put_status(:forbidden) |> json(%{error: "insufficient permissions"}) |> halt()
    else
      # Only an invite of this server: the permission was checked here, not where the code leads.
      case Servers.get_invite_by_code(code) do
        %{server_id: server_id} = invite when server_id == server.id ->
          Servers.revoke_invite(invite)
          send_resp(conn, :no_content, "")

        _ ->
          conn |> put_status(:not_found) |> json(%{error: "not found"})
      end
    end
  end

  # ---------------------------------------------------------------------------
  # Serializers
  # ---------------------------------------------------------------------------

  # `plans` is `Plans.table/0`, read once by whoever serializes several servers.
  defp serialize_server(s, plans \\ nil) do
    # The default cover on a plan without its own.
    {banner_from, banner_to} = Plans.cover(s, plans)

    %{
      id: s.id,
      name: s.name,
      description: s.description,
      iconUrl: s.icon_url,
      bannerFrom: banner_from,
      bannerTo: banner_to,
      # The hosting plan; null where hosting is not charged.
      plan: Plans.name(s),
      # When the trial ends, for a server on trial.
      trialEndsAt: if(Plans.name(s) == "trial", do: s.trial_ends_at),
      ownerId: s.owner_id,
      createdAt: s.inserted_at,
      welcomeChannelId: s.welcome_channel_id,
      # Assisted moderation is on: members are told their messages are checked.
      autoModeration: s.automod_enabled,
      # People from other instances may join by invite (docs/federation.md section 7.2).
      allowGuests: s.allow_guests
    }
  end

  defp serialize_server_detail(server, members, categories) do
    # Who helps pay for the server (none where hosting is not charged).
    supporters = Dissonance.Billing.supporter_ids(server)

    serialize_server(server)
    |> Map.merge(%{
      roles: Enum.map(server.roles, &serialize_role/1),
      categories: Enum.map(categories, &serialize_category/1),
      channels: Enum.map(server.channels, &serialize_channel/1),
      members: Enum.map(members, &serialize_member(&1, supporters))
    })
  end

  defp serialize_role(r) do
    %{
      id: r.id,
      name: r.name,
      permissions: r.permissions,
      position: r.position,
      isDefault: r.is_default,
      color: r.color,
      hoist: r.hoist
    }
  end

  defp serialize_channel(c),
    do: %{id: c.id, name: c.name, type: c.type, topic: c.topic, position: c.position, categoryId: c.category_id, isDefault: c.is_default,
        slowmodeSeconds: c.slowmode_seconds || 0}
  defp serialize_category(c), do: %{id: c.id, name: c.name, position: c.position, channels: Enum.map(c.channels, &serialize_channel/1)}
  # `role` is the member's highest role (kept for older clients); `roleIds` lists them all.
  # `color` comes from the highest role that has one, like Discord name colors.
  defp serialize_member(sm, supporters) do
    roles = Enum.sort_by(sm.roles, & &1.position)
    top = List.first(roles)

    %{
      userId: sm.user_id,
      displayName: sm.user.display_name,
      avatarUrl: sm.user.avatar_url,
      role: top && %{id: top.id, name: top.name},
      roleIds: Enum.map(roles, & &1.id),
      color: Enum.find_value(roles, & &1.color),
      username: sm.user.username,
      # When they joined this server, and when their account was created.
      joinedAt: sm.joined_at,
      accountCreatedAt: sm.user.inserted_at,
      # Silenced by a moderator in this server's calls.
      voiceMuted: sm.voice_muted == true,
      # Timed out until then (nil when not, or when it already ended).
      timedOutUntil: timed_out_until(sm),
      # Pays for seats of this server without being its owner (docs/hosting-plans.md).
      supporter: MapSet.member?(supporters, sm.user_id)
    }
  end
  defp timed_out_until(%{timed_out_until: %DateTime{} = until}) do
    if DateTime.compare(until, DateTime.utc_now()) == :gt, do: until
  end

  defp timed_out_until(_), do: nil

  defp serialize_invite(i), do: %{
    code: i.code,
    maxUses: i.max_uses,
    uses: i.uses,
    expiresAt: i.expires_at,
    createdBy: i.created_by
  }

  defp is_owner?(%{owner_id: owner_id}, %{id: user_id}), do: owner_id == user_id
  defp format_errors(cs), do: Ecto.Changeset.traverse_errors(cs, fn {msg, _} -> msg end)
end
