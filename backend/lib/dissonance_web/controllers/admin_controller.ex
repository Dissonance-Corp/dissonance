defmodule DissonanceWeb.AdminController do
  @moduledoc """
  The admin panel's API. Staff reach the read-only side (statistics, users, server search,
  reports) and the owner and admins the rest (see the router and
  `Dissonance.Accounts.PlatformRole`).

  Every change made here is recorded in the admin log (`Accounts.log_admin_action/5`),
  with the admin who did it and their IP; `GET /api/admin/logs` lists it.
  """

  use DissonanceWeb, :controller

  alias Dissonance.Accounts
  alias Dissonance.Accounts.PlatformRole

  # GET /api/admin/users — the users, newest first.
  # With `limit` (and `after`, `q`): one page, `{data, nextCursor, total}`, for the lists that
  # load more as they scroll. Without it, everyone at once, as the apps before paging expect.
  def list_users(conn, %{"limit" => limit} = params) do
    limit =
      case Integer.parse(to_string(limit)) do
        {n, _} -> n
        :error -> 50
      end

    page = Accounts.list_users_page(limit: limit, after: params["after"], query: params["q"])
    json(conn, %{data: Enum.map(page.users, &admin_user/1), nextCursor: page.next, total: page.total})
  end

  def list_users(conn, _params) do
    json(conn, %{data: Enum.map(Accounts.list_users(), &admin_user/1)})
  end

  defp admin_user(u) do
    %{
      id: u.id,
      email: u.email,
      username: u.username,
      displayName: u.display_name,
      avatarUrl: u.avatar_url,
      role: u.role,
      suspendedAt: u.suspended_at,
      # Whether it's on -- never the secret.
      twoFactor: Dissonance.Accounts.TwoFactor.enabled?(u),
      insertedAt: u.inserted_at
    }
  end

  # GET /api/admin/allowed-emails — list allowed emails
  def list_allowed_emails(conn, _params) do
    emails = Accounts.list_allowed_emails()
    json(conn, %{data: emails})
  end

  # POST /api/admin/allowed-emails — add email to allowlist
  def add_allowed_email(conn, %{"email" => email}) do
    case validate_email(email) do
      :ok ->
        Accounts.allow_email(email)
        log(conn, "allowlist.add", nil, nil, %{email: String.downcase(String.trim(email))})
        conn |> put_status(:created) |> json(%{data: %{email: String.downcase(email)}})

      :error ->
        conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid email address"})
    end
  end

  def add_allowed_email(conn, _params) do
    conn |> put_status(:bad_request) |> json(%{error: "email is required"})
  end

  # DELETE /api/admin/allowed-emails/:email — remove email from allowlist
  def remove_allowed_email(conn, %{"email" => email}) do
    Accounts.remove_allowed_email(email)
    log(conn, "allowlist.remove", nil, nil, %{email: String.downcase(String.trim(email))})
    send_resp(conn, :no_content, "")
  end

  # GET /api/admin/account-invites — sign-up invite codes
  def list_account_invites(conn, _params) do
    json(conn, %{data: Enum.map(Accounts.list_account_invites(), &invite_json/1)})
  end

  # POST /api/admin/account-invites {max_uses?, expires_in_hours?, note?, email?}
  #
  # With `email` the invite is also mailed. The invite exists either way: `data.mail` says what
  # happened to the message ("accepted" = the provider took it, not "delivered"; see
  # Dissonance.Mail), and a failure leaves a perfectly good code to copy.
  def create_account_invite(conn, params) do
    opts =
      params
      |> Map.take(["max_uses", "expires_in_hours", "note"])

    case Accounts.create_account_invite(conn.assigns.current_user, opts) do
      {:ok, invite} ->
        mail = mail_status(conn, invite, params["email"])

        log(conn, "account_invite.create", "account_invite", invite.id, %{
          max_uses: invite.max_uses,
          expires_at: invite.expires_at,
          note: invite.note,
          mailed_to: if(mail, do: params["email"])
        })

        conn
        |> put_status(:created)
        |> json(%{data: with_mail(invite_json(invite), mail)})

      {:error, _cs} ->
        conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid invite options"})
    end
  end

  # DELETE /api/admin/account-invites/:id
  def delete_account_invite(conn, %{"id" => id}) do
    case Accounts.delete_account_invite(id) do
      {:ok, invite} ->
        log(conn, "account_invite.delete", "account_invite", invite.id, %{code: invite.code, uses: invite.uses})
        send_resp(conn, :no_content, "")

      {:error, _} -> conn |> put_status(:not_found) |> json(%{error: "not found"})
    end
  end

  defp with_mail(json, nil), do: json
  defp with_mail(json, mail), do: Map.put(json, :mail, mail)

  defp mail_status(_conn, _invite, email) when email in [nil, ""], do: nil

  defp mail_status(conn, invite, email) when is_binary(email) do
    lang =
      case get_req_header(conn, "accept-language") do
        [value | _] -> value |> String.split(",") |> List.first() |> String.split(";") |> List.first() |> String.trim()
        _ -> nil
      end

    case Accounts.deliver_account_invite(invite, email, inviter: conn.assigns.current_user, lang: lang) do
      {:ok, _} -> %{status: "accepted"}
      {:error, reason} -> %{status: "failed", reason: reason}
    end
  end

  defp mail_status(_conn, _invite, _email), do: %{status: "failed", reason: :invalid_email}

  defp invite_json(i) do
    %{
      id: i.id,
      code: i.code,
      maxUses: i.max_uses,
      uses: i.uses,
      expiresAt: i.expires_at,
      note: i.note,
      insertedAt: i.inserted_at,
      usedAt: i.used_at,
      usedBy: person_json(i.used_by),
      createdBy: person_json(i.created_by)
    }
  end

  defp person_json(%Dissonance.Accounts.User{} = u),
    do: %{id: u.id, displayName: u.display_name, username: u.username}

  defp person_json(_), do: nil

  # PUT /api/admin/users/:id/role {"role": "owner" | "admin" | "staff" | "member"}
  # Follows the platform ladder (Accounts.PlatformRole): owners give and take Admin,
  # admins give and take Staff. "owner" is never given here.
  def set_role(conn, %{"id" => id} = params), do: change_role(conn, id, params["role"])

  # POST /api/admin/users/:id/promote — older apps: give the role "admin"
  def promote_user(conn, %{"id" => id}), do: change_role(conn, id, "admin")

  defp change_role(conn, id, role) do
    actor = conn.assigns.current_user

    with {:ok, _} <- Ecto.UUID.cast(id),
         %{} = user <- Accounts.get_user(id),
         {:ok, updated} <- Accounts.set_role(actor, user, role) do
      if updated.role != user.role do
        log(conn, "user.role", "user", updated.id, %{username: updated.username, name: updated.display_name, from: user.role, to: updated.role})
      end

      json(conn, %{data: %{id: updated.id, role: updated.role}})
    else
      {:error, :self} -> conn |> put_status(:unprocessable_entity) |> json(%{error: "platform_self"})
      {:error, :invalid_role} -> conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid role"})
      {:error, :forbidden} -> conn |> put_status(:forbidden) |> json(%{error: "forbidden"})
      {:error, :hierarchy} -> conn |> put_status(:forbidden) |> json(%{error: "platform_hierarchy"})
      {:error, :two_factor_required} -> conn |> put_status(:unprocessable_entity) |> json(%{error: "platform_two_factor"})
      {:error, _changeset} -> conn |> put_status(:unprocessable_entity) |> json(%{error: "failed to promote user"})
      _ -> conn |> put_status(:not_found) |> json(%{error: "user not found"})
    end
  end

  # DELETE /api/admin/users/:id/access — revoke user's sessions. Only on accounts below
  # the actor's rung (staff: members only).
  def revoke_access(conn, %{"id" => id}) do
    actor = conn.assigns.current_user

    with {:ok, _} <- Ecto.UUID.cast(id),
         %{} = user <- Accounts.get_user(id) do
      if PlatformRole.can_act_on?(actor, user) do
        Accounts.revoke_access(user)
        log(conn, "user.revoke_access", "user", user.id, %{username: user.username})
        send_resp(conn, :no_content, "")
      else
        error = if actor.id == user.id, do: "platform_self", else: "platform_hierarchy"
        conn |> put_status(:forbidden) |> json(%{error: error})
      end
    else
      _ -> conn |> put_status(:not_found) |> json(%{error: "user not found"})
    end
  end

  # DELETE /api/admin/users/:id/2fa — turns two-factor off for someone who lost the phone
  # and the backup codes. Admins only (it's what an attacker would ask for), on accounts
  # below their rung; logged, and the person is e-mailed.
  def reset_two_factor(conn, %{"id" => id}) do
    actor = conn.assigns.current_user

    with {:ok, _} <- Ecto.UUID.cast(id),
         %{} = user <- Accounts.get_user(id) do
      cond do
        actor.id == user.id ->
          conn |> put_status(:forbidden) |> json(%{error: "platform_self"})

        not PlatformRole.can_act_on?(actor, user) ->
          conn |> put_status(:forbidden) |> json(%{error: "platform_hierarchy"})

        true ->
          case Dissonance.Accounts.TwoFactor.reset(user) do
            :ok ->
              log(conn, "user.2fa_reset", "user", user.id, %{username: user.username, name: user.display_name})
              json(conn, %{data: %{id: user.id, twoFactor: false}})

            {:error, :not_enabled} ->
              conn |> put_status(:conflict) |> json(%{error: "two-factor is off"})
          end
      end
    else
      _ -> conn |> put_status(:not_found) |> json(%{error: "user not found"})
    end
  end

  # POST /api/admin/users/:id/suspend — the account can't sign in until it's lifted; its
  # sessions, websockets and calls end now. Only on accounts below the actor's rung.
  def suspend(conn, %{"id" => id}), do: suspension(conn, id, &Accounts.suspend/2, "user.suspend")

  # DELETE /api/admin/users/:id/suspend — lifts it.
  def unsuspend(conn, %{"id" => id}), do: suspension(conn, id, &Accounts.unsuspend/2, "user.unsuspend")

  defp suspension(conn, id, fun, action) do
    actor = conn.assigns.current_user

    with {:ok, _} <- Ecto.UUID.cast(id),
         %{} = user <- Accounts.get_user(id),
         {:ok, updated} <- fun.(actor, user) do
      if updated.suspended_at != user.suspended_at do
        log(conn, action, "user", user.id, %{username: user.username, name: user.display_name})
      end

      json(conn, %{data: %{id: updated.id, suspendedAt: updated.suspended_at}})
    else
      {:error, :self} -> conn |> put_status(:forbidden) |> json(%{error: "platform_self"})
      {:error, :hierarchy} -> conn |> put_status(:forbidden) |> json(%{error: "platform_hierarchy"})
      {:error, %Ecto.Changeset{}} -> conn |> put_status(:unprocessable_entity) |> json(%{error: "could not suspend the account"})
      _ -> conn |> put_status(:not_found) |> json(%{error: "user not found"})
    end
  end

  # GET /api/admin/logs — what admins did, newest first (200 entries)
  def list_logs(conn, _params) do
    json(conn, %{
      data:
        Enum.map(Accounts.list_admin_logs(), fn l ->
          %{
            id: l.id,
            action: l.action,
            targetType: l.target_type,
            targetId: l.target_id,
            metadata: l.metadata,
            actor: person_json(l.actor),
            insertedAt: l.inserted_at
          }
        end)
    })
  end

  # GET /api/admin/servers?q= — servers whose name or one of whose channels matches
  def list_servers(conn, params) do
    results = Dissonance.Servers.admin_search(params["q"], conn.assigns.current_user.id)

    json(conn, %{
      data:
        Enum.map(results, fn %{server: s, members: members, inside: inside} ->
          %{
            id: s.id,
            name: s.name,
            iconUrl: s.icon_url,
            owner: s.owner && %{id: s.owner.id, displayName: s.owner.display_name},
            memberCount: members,
            inside: inside,
            channels: Enum.map(s.channels, &%{id: &1.id, name: &1.name, type: &1.type, isDefault: &1.is_default})
          }
        end)
    })
  end

  # POST /api/admin/servers/:id/enter — enter the server hidden (no welcome, not listed)
  def enter_server(conn, %{"id" => id}) do
    admin = conn.assigns.current_user

    with {:ok, _} <- Ecto.UUID.cast(id),
         %{} = server <- Dissonance.Servers.get_server(id),
         {:ok, member} <- Dissonance.Servers.enter_hidden(server, admin) do
      if member.hidden do
        log(conn, "server.enter_hidden", "server", server.id, %{name: server.name})
      end

      json(conn, %{data: %{serverId: server.id, inside: if(member.hidden, do: "hidden", else: "member")}})
    else
      {:error, %Ecto.Changeset{}} -> conn |> put_status(:unprocessable_entity) |> json(%{error: "could not join server"})
      {:error, :forbidden} -> conn |> put_status(:forbidden) |> json(%{error: "forbidden"})
      _ -> conn |> put_status(:not_found) |> json(%{error: "server not found"})
    end
  end

  # DELETE /api/admin/servers/:id/enter — leave a server entered hidden
  def leave_server(conn, %{"id" => id}) do
    admin = conn.assigns.current_user

    with {:ok, _} <- Ecto.UUID.cast(id),
         %{} = server <- Dissonance.Servers.get_server(id) do
      case Dissonance.Servers.leave_hidden(server, admin) do
        {:ok, _} ->
          log(conn, "server.leave_hidden", "server", server.id, %{name: server.name})
          send_resp(conn, :no_content, "")

        {:error, :not_member} ->
          conn |> put_status(:conflict) |> json(%{error: "not inside hidden"})

        {:error, _} ->
          conn |> put_status(:unprocessable_entity) |> json(%{error: "could not leave server"})
      end
    else
      _ -> conn |> put_status(:not_found) |> json(%{error: "server not found"})
    end
  end

  # ---------------------------------------------------------------------------
  # Reports of direct messages (Dissonance.Reports)
  # ---------------------------------------------------------------------------

  # GET /api/admin/reports?status=open|resolved — newest first, without the conversation
  def list_reports(conn, params) do
    json(conn, %{data: Enum.map(Dissonance.Reports.list_reports(params["status"]), &report_json/1)})
  end

  # GET /api/admin/reports/:id — with the copy of the conversation. Each opening is logged:
  # it's the only way the team reads a DM.
  def show_report(conn, %{"id" => id}) do
    case Dissonance.Reports.get_report(id) do
      nil ->
        conn |> put_status(:not_found) |> json(%{error: "report not found"})

      report ->
        log(conn, "report.view", "report", report.id, report_log_meta(report))
        json(conn, %{data: Map.put(report_json(report), :messages, sign_report_messages(report.messages))})
    end
  end

  # The snapshot keeps the attachments' plain paths; private files go out signed.
  defp sign_report_messages(messages) when is_list(messages) do
    Enum.map(messages, fn
      %{"attachments" => atts} = m when is_list(atts) ->
        Map.put(m, "attachments", Enum.map(atts, &sign_attachment/1))

      m ->
        m
    end)
  end

  defp sign_report_messages(other), do: other

  defp sign_attachment(%{"url" => url} = att), do: Map.put(att, "url", Dissonance.AttachmentLinks.sign(url))
  defp sign_attachment(att), do: att

  # POST /api/admin/reports/:id/resolve
  def resolve_report(conn, %{"id" => id}) do
    with %Dissonance.Reports.Report{} = report <- Dissonance.Reports.get_report(id),
         {:ok, resolved} <- Dissonance.Reports.resolve(report, conn.assigns.current_user) do
      if report.status != "resolved", do: log(conn, "report.resolve", "report", report.id, report_log_meta(report))
      json(conn, %{data: report_json(resolved)})
    else
      nil -> conn |> put_status(:not_found) |> json(%{error: "report not found"})
      {:error, _} -> conn |> put_status(:unprocessable_entity) |> json(%{error: "could not resolve report"})
    end
  end

  # POST /api/admin/reports/:id/pass-on — to the team of the reported person's instance
  # (docs/federation.md section 11), without who made it. Logged.
  def pass_on_report(conn, %{"id" => id}) do
    with %Dissonance.Reports.Report{} = report <- Dissonance.Reports.get_report(id),
         {:ok, passed} <- Dissonance.Federation.Reports.pass_on(report) do
      log(conn, "report.pass_on", "report", report.id, Map.put(report_log_meta(report), :domain, passed.passed_to))
      json(conn, %{data: report_json(Dissonance.Reports.get_report(id))})
    else
      nil -> conn |> put_status(:not_found) |> json(%{error: "report not found"})
      {:error, :not_possible} -> conn |> put_status(:unprocessable_entity) |> json(%{error: "cannot_pass_on"})
      {:error, _} -> conn |> put_status(:bad_gateway) |> json(%{error: "unreachable"})
    end
  end

  defp report_json(r) do
    %{
      id: r.id,
      status: r.status,
      reason: r.reason,
      messageId: r.message_id,
      conversationId: r.conversation_id,
      reporter: person_json(r.reporter),
      reported: person_json(r.reported),
      resolvedBy: person_json(r.resolved_by),
      resolvedAt: r.resolved_at,
      insertedAt: r.inserted_at,
      # Across instances (docs/federation.md section 11): from another instance's team (no
      # reporter here), or passed on to one; and where it can be passed on now (or nil).
      sourceDomain: r.source_domain,
      passedTo: r.passed_to,
      passedAt: r.passed_at,
      passOnTo: Dissonance.Federation.Reports.pass_on_to(r)
    }
  end

  # The log names the reported person ("Abriu a denúncia contra <name>").
  defp report_log_meta(r) do
    %{name: r.reported && (r.reported.display_name || r.reported.username)}
  end

  # ---------------------------------------------------------------------------
  # Private
  # ---------------------------------------------------------------------------

  defp log(conn, action, target_type, target_id, metadata) do
    metadata = Map.put(metadata, :ip, DissonanceWeb.ClientIP.get(conn))
    Accounts.log_admin_action(conn.assigns.current_user, action, target_type, target_id, metadata)
  end

  defp validate_email(email) when is_binary(email) do
    if Regex.match?(~r/^[^\s@]+@[^\s@]+\.[^\s@]+$/, String.trim(email)) do
      :ok
    else
      :error
    end
  end

  defp validate_email(_), do: :error
end
