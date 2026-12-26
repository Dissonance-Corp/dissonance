defmodule DissonanceWeb.AutoModController do
  @moduledoc """
  Assisted moderation of one server (`Dissonance.AutoMod`): its settings (the owner or
  "Gerenciar servidor") and the review queue (the owner, "Gerenciar membros" or "Apagar
  mensagens").
  """
  use DissonanceWeb, :controller
  import Bitwise

  alias Dissonance.AutoMod
  alias Dissonance.Servers
  alias Dissonance.Servers.Permissions

  plug DissonanceWeb.ServerMemberPlug

  # GET /api/servers/:server_id/automod
  def show(conn, _params) do
    if reviewer?(conn) or manager?(conn) do
      json(conn, %{data: settings_json(AutoMod.settings(conn.assigns.server))})
    else
      forbidden(conn)
    end
  end

  # PATCH /api/servers/:server_id/automod  {enabled?, words?}
  def update(conn, params) do
    if manager?(conn) do
      attrs =
        %{}
        |> put_if(params, "enabled", :automod_enabled, &is_boolean/1)
        |> put_if(params, "words", :automod_words, &is_list/1)

      case AutoMod.update_settings(conn.assigns.server, attrs) do
        {:ok, server} -> json(conn, %{data: settings_json(AutoMod.settings(server))})
        {:error, _} -> conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid settings"})
      end
    else
      forbidden(conn)
    end
  end

  # GET /api/servers/:server_id/automod/flags?status=open|closed
  def flags(conn, params) do
    if reviewer?(conn) do
      flags = AutoMod.list_flags(conn.assigns.server.id, params["status"] || "open")
      json(conn, %{data: Enum.map(flags, &flag_json/1)})
    else
      forbidden(conn)
    end
  end

  # POST /api/servers/:server_id/automod/flags/:id/resolve  {action}
  def resolve(conn, %{"id" => id} = params) do
    action = params["action"]

    cond do
      not reviewer?(conn) ->
        forbidden(conn)

      action == "delete" and not Servers.has_permission?(conn.assigns.membership, Permissions.delete_messages()) ->
        forbidden(conn)

      flag = AutoMod.get_flag(conn.assigns.server.id, id) ->
        case AutoMod.resolve(flag, action, conn.assigns.current_user.id) do
          {:ok, flag} -> json(conn, %{data: flag_json(flag)})
          {:error, :already_reviewed} -> conn |> put_status(:conflict) |> json(%{error: "already reviewed"})
          {:error, _} -> conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid action"})
        end

      true ->
        conn |> put_status(:not_found) |> json(%{error: "not found"})
    end
  end

  defp reviewer?(conn),
    do: band(Servers.member_permissions(conn.assigns.membership), AutoMod.reviewer_permissions()) != 0

  defp manager?(conn), do: Servers.has_permission?(conn.assigns.membership, Permissions.manage_server())

  defp forbidden(conn), do: conn |> put_status(:forbidden) |> json(%{error: "insufficient permissions"})

  defp put_if(acc, params, key, field, valid?) do
    case Map.fetch(params, key) do
      {:ok, value} -> if valid?.(value), do: Map.put(acc, field, value), else: acc
      :error -> acc
    end
  end

  defp settings_json(s) do
    %{enabled: s.enabled, words: s.words, aiAvailable: s.ai_available, open: s.open}
  end

  defp flag_json(f) do
    %{
      id: f.id,
      channelId: f.channel_id,
      channelName: f.channel && f.channel.name,
      messageId: f.message_id,
      author: f.author && %{id: f.author.id, displayName: f.author.display_name, avatarUrl: f.author.avatar_url},
      content: f.content,
      context: Enum.map(f.context || [], &%{author: &1["author"], content: &1["content"]}),
      categories: f.categories,
      severity: f.severity,
      reason: f.reason,
      source: f.source,
      status: f.status,
      action: f.action,
      reviewedBy: f.reviewed_by && %{id: f.reviewed_by.id, displayName: f.reviewed_by.display_name},
      reviewedAt: f.reviewed_at,
      createdAt: f.inserted_at
    }
  end
end
