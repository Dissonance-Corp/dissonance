defmodule DissonanceWeb.MemberController do
  @moduledoc """
  Moderator view of one member: server activity, effective permissions and how they
  joined. Only for the owner or members who can manage members or roles.
  """
  use DissonanceWeb, :controller
  import Bitwise

  alias Dissonance.Servers
  alias Dissonance.Servers.{Permissions, ServerMember}
  alias Dissonance.Repo

  plug DissonanceWeb.ServerMemberPlug

  # GET /api/servers/:server_id/members/:user_id/overview
  def overview(conn, %{"user_id" => user_id}) do
    actor_perms = Servers.member_permissions(conn.assigns.membership)
    allowed = Permissions.manage_members() ||| Permissions.manage_roles()

    cond do
      band(actor_perms, allowed) == 0 ->
        conn |> put_status(:forbidden) |> json(%{error: "insufficient permissions"})

      member = Repo.get_by(ServerMember, server_id: conn.assigns.server.id, user_id: user_id) ->
        o = Servers.member_overview(member)

        json(conn, %{
          data: %{
            messages: o.messages,
            links: o.links,
            media: o.media,
            permissions: Servers.member_permissions(member),
            inviteCode: o.invite_code,
            invitedBy:
              o.invited_by &&
                %{
                  id: o.invited_by.id,
                  displayName: o.invited_by.display_name,
                  avatarUrl: o.invited_by.avatar_url
                }
          }
        })

      true ->
        conn |> put_status(:not_found) |> json(%{error: "member not found"})
    end
  end

  # GET /api/servers/:server_id/members/:user_id/messages?before=<message id>&q=<text>
  def messages(conn, %{"user_id" => user_id} = params) do
    actor_perms = Servers.member_permissions(conn.assigns.membership)
    allowed = Permissions.manage_members() ||| Permissions.manage_roles()

    cond do
      band(actor_perms, allowed) == 0 ->
        conn |> put_status(:forbidden) |> json(%{error: "insufficient permissions"})

      member = Repo.get_by(ServerMember, server_id: conn.assigns.server.id, user_id: user_id) ->
        data =
          member
          |> Servers.member_messages(before_id: params["before"], search: params["q"])
          |> Enum.map(fn {msg, channel_name} ->
            msg
            |> DissonanceWeb.MessagesController.serialize_message()
            |> Map.put(:channelName, channel_name)
          end)

        json(conn, %{data: data})

      true ->
        conn |> put_status(:not_found) |> json(%{error: "member not found"})
    end
  end

  # DELETE /api/servers/:server_id/members/:user_id
  def kick(conn, %{"user_id" => user_id}) do
    moderate(conn, user_id, &Servers.kick_member/2)
  end

  # POST /api/servers/:server_id/members/:user_id/ban
  # body (optional): {"reason": "..."}
  def ban(conn, %{"user_id" => user_id} = params) do
    moderate(conn, user_id, &Servers.ban_member(&1, &2, params["reason"]))
  end

  # GET /api/servers/:server_id/bans
  # Who is banned, by whom, when and why. For whoever can ban (manage members).
  def bans(conn, _params) do
    if Servers.has_permission?(conn.assigns.membership, Permissions.manage_members()) do
      json(conn, %{data: Enum.map(Servers.list_bans(conn.assigns.server.id), &serialize_ban/1)})
    else
      conn |> put_status(:forbidden) |> json(%{error: "insufficient permissions"})
    end
  end

  # DELETE /api/servers/:server_id/bans/:user_id
  # They can join again through an invite.
  def unban(conn, %{"user_id" => user_id}) do
    cond do
      not Servers.has_permission?(conn.assigns.membership, Permissions.manage_members()) ->
        conn |> put_status(:forbidden) |> json(%{error: "insufficient permissions"})

      match?({:ok, _}, Servers.unban(conn.assigns.server.id, user_id)) ->
        send_resp(conn, :no_content, "")

      true ->
        conn |> put_status(:not_found) |> json(%{error: "ban not found"})
    end
  end

  # PUT /api/servers/:server_id/members/:user_id/timeout  body: {"seconds": 600, "reason": "..."}
  # Seconds from Servers.timeout_durations/0; 0 lifts it.
  def timeout(conn, %{"user_id" => user_id, "seconds" => seconds} = params) when is_integer(seconds) do
    moderate(conn, user_id, &Servers.timeout_member(&1, &2, seconds, params["reason"]))
  end

  def timeout(conn, _params) do
    conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid_duration"})
  end

  defp serialize_ban(b) do
    %{
      userId: b.user_id,
      displayName: b.user && b.user.display_name,
      username: b.user && b.user.username,
      avatarUrl: b.user && b.user.avatar_url,
      reason: b.reason,
      bannedAt: b.inserted_at,
      bannedBy: b.banned_by && %{id: b.banned_by.id, displayName: b.banned_by.display_name}
    }
  end

  # PUT /api/servers/:server_id/members/:user_id/voice-mute  body: {"muted": true | false}
  # Silences them in the server's calls for everyone, or lets them speak again.
  def voice_mute(conn, %{"user_id" => user_id, "muted" => muted}) when muted in [true, false, "true", "false"] do
    muted = muted in [true, "true"]
    moderate(conn, user_id, &Dissonance.Voice.set_server_mute(&1, &2, muted))
  end

  def voice_mute(conn, _params) do
    conn |> put_status(:unprocessable_entity) |> json(%{error: "muted must be true or false"})
  end

  # POST /api/servers/:server_id/members/:user_id/voice-disconnect
  def voice_disconnect(conn, %{"user_id" => user_id}) do
    moderate(conn, user_id, &Dissonance.Voice.disconnect_member/2)
  end

  # POST /api/servers/:server_id/members/:user_id/voice-move  body: {"channel_id": "<voice channel>"}
  # Moves them from the server's call they are in to another of its voice channels.
  def voice_move(conn, %{"user_id" => user_id, "channel_id" => channel_id}) when is_binary(channel_id) do
    moderate(conn, user_id, &Dissonance.Voice.move_member(&1, &2, channel_id))
  end

  def voice_move(conn, _params) do
    conn |> put_status(:unprocessable_entity) |> json(%{error: "channel_id is required"})
  end

  defp moderate(conn, user_id, action) do
    case Repo.get_by(ServerMember, server_id: conn.assigns.server.id, user_id: user_id) do
      nil ->
        conn |> put_status(:not_found) |> json(%{error: "member not found"})

      member ->
        case action.(member, conn.assigns.membership) do
          {:ok, _} -> send_resp(conn, :no_content, "")
          {:error, :forbidden} -> conn |> put_status(:forbidden) |> json(%{error: "insufficient permissions"})
          {:error, :hierarchy} -> conn |> put_status(:forbidden) |> json(%{error: "member_hierarchy"})
          {:error, :self} -> conn |> put_status(:unprocessable_entity) |> json(%{error: "cannot_moderate_self"})
          {:error, :invalid_duration} -> conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid_duration"})
          {:error, :not_found} -> conn |> put_status(:not_found) |> json(%{error: "member not found"})
          {:error, :not_in_voice} -> conn |> put_status(:conflict) |> json(%{error: "member_not_in_voice"})
          {:error, :channel_not_found} -> conn |> put_status(:not_found) |> json(%{error: "channel not found"})
          {:error, :cannot_connect} -> conn |> put_status(:unprocessable_entity) |> json(%{error: "member_cannot_connect"})
          {:error, :livekit} -> conn |> put_status(:bad_gateway) |> json(%{error: "voice_unavailable"})
          {:error, _} -> conn |> put_status(:unprocessable_entity) |> json(%{error: "could not remove member"})
        end
    end
  end
end
