defmodule DissonanceWeb.DmController do
  @moduledoc """
  API endpoints for direct messages: one-to-one conversations and groups.
  """

  use DissonanceWeb, :controller
  alias Dissonance.{DirectMessaging, Accounts}
  alias Dissonance.Federation.DirectGroups
  alias DissonanceWeb.DmEvents

  # GET /api/dm            one-to-one conversations (what apps from before groups read)
  # GET /api/dm?groups=true  groups too
  def index(conn, params) do
    user = conn.assigns.current_user

    conversations =
      DirectMessaging.list_conversations(user, groups: params["groups"] in ["true", "1", true])

    json(conn, %{data: conversations})
  end

  # POST /api/dm
  #   {"userId": "..."}                      opens the conversation with that friend
  #   {"userIds": ["...", "..."], "name": …}  two or more friends: creates a group
  def create(conn, %{"userIds" => [_, _ | _] = user_ids} = params) do
    user = conn.assigns.current_user

    with :ok <- Dissonance.RateLimit.check(:dm_group_create, user.id),
         {:ok, conv} <- DirectMessaging.create_group(user, user_ids, params["name"]) do
      DmEvents.created(DirectMessaging.list_member_ids(conv.id), conv.id)
      conn |> put_status(:created) |> json(%{data: serialize_conversation(conv, user.id)})
    else
      {:error, seconds} when is_integer(seconds) -> DissonanceWeb.Throttle.refuse(conn, seconds)
      {:error, reason} -> group_error(conn, reason)
    end
  end

  # One id in the list is the same as `userId`.
  def create(conn, %{"userIds" => [only]} = params),
    do: create(conn, params |> Map.delete("userIds") |> Map.put("userId", only))

  def create(conn, params) do
    user = conn.assigns.current_user
    target = params["userId"] || params["user_id"] || params["target"]

    # By id only. An e-mail was taken too, and "not found" against "not friends" told anyone
    # whether an address had an account here; no app sends one.
    target_user =
      case Ecto.UUID.cast(target) do
        {:ok, id} -> Accounts.get_user(id)
        :error -> nil
      end

    case target_user do
      nil ->
        conn |> put_status(:not_found) |> json(%{error: "User not found"})

      %{id: id} when id == user.id ->
        conn
        |> put_status(:unprocessable_entity)
        |> json(%{error: "Cannot create conversation with yourself"})

      %{id: recipient_id} ->
        case DirectMessaging.open_conversation(user.id, recipient_id) do
          {:ok, conv} ->
            DmEvents.created([recipient_id, user.id], conv.id)

            conn
            |> put_status(:created)
            |> json(%{data: serialize_conversation(conv, user.id)})

          {:error, :not_friends} ->
            conn |> put_status(:forbidden) |> json(%{error: "not_friends"})

          # Someone from another instance whose instance this one doesn't talk to (or a guest
          # here, whose conversations are at home): docs/federation.md section 9.
          {:error, :remote} ->
            conn |> put_status(:unprocessable_entity) |> json(%{error: "remote"})

          # Their instance did not answer: nothing was created.
          {:error, :unreachable} ->
            conn |> put_status(:bad_gateway) |> json(%{error: "unreachable"})

          # They opened one with this person at the same moment: it arrives in a moment.
          {:error, :conflict} ->
            conn |> put_status(:conflict) |> json(%{error: "dm_conflict"})

          {:error, cs} ->
            conn |> put_status(:unprocessable_entity) |> json(%{errors: format_errors(cs)})
        end
    end
  end

  # GET /api/dm/:id
  def show(conn, %{"id" => id}) do
    user = conn.assigns.current_user

    case DirectMessaging.get_conversation_for_user(id, user) do
      {:ok, conv} ->
        json(conn, %{data: serialize_conversation(conv, user.id)})

      {:error, :not_a_member} ->
        conn |> put_status(:forbidden) |> json(%{error: "Not a member of this conversation"})

      {:error, :not_found} ->
        conn |> put_status(:not_found) |> json(%{error: "Conversation not found"})
    end
  end

  # PATCH /api/dm/:id  body: {"name": …, "iconUrl": …}
  # Any member renames a group or changes its icon (blank clears).
  def update(conn, %{"id" => id} = params) do
    user = conn.assigns.current_user

    attrs =
      %{}
      |> put_if_sent(params, "name", :name)
      |> put_if_sent(params, "iconUrl", :icon_url)

    case DirectGroups.elsewhere(id, user) do
      # Hosted on another instance: it decides. A picture is an upload here, which it can't show.
      %{} = conv ->
        if Map.has_key?(attrs, :icon_url) and not Map.has_key?(attrs, :name),
          do: group_error(conn, :remote),
          else: forwarded(conn, DirectGroups.forward(conv, user, "rename", attrs[:name]), user)

      nil ->
        case DirectMessaging.update_group(id, user, attrs) do
          {:ok, %{conversation: conv, message: line}} ->
            DmEvents.system_line(conv.id, line)
            DmEvents.updated(conv.id)
            DirectGroups.changed(conv.id, line, user)
            json(conn, %{data: serialize_conversation(conv, user.id)})

          {:error, reason} ->
            group_error(conn, reason)
        end
    end
  end

  # POST /api/dm/:id/members  body: {"userIds": [...]}
  # A member adds friends of theirs to the group.
  def add_members(conn, %{"id" => id} = params) do
    user = conn.assigns.current_user
    user_ids = params["userIds"] || []

    case DirectGroups.elsewhere(id, user) do
      %{} = conv ->
        forwarded(conn, DirectGroups.forward(conv, user, "add", user_ids), user)

      nil ->
        case DirectMessaging.add_members(id, user, user_ids) do
          {:ok, %{conversation: conv, added: added, message: line}} ->
            DmEvents.system_line(conv.id, line)
            DmEvents.created(added, conv.id)
            DmEvents.updated(conv.id)
            DirectGroups.changed(conv.id, line, user)
            json(conn, %{data: serialize_conversation(conv, user.id)})

          {:error, reason} ->
            group_error(conn, reason)
        end
    end
  end

  # DELETE /api/dm/:id/members/:user_id
  # Yourself: leave the group. Someone else: the owner removes them.
  def remove_member(conn, %{"id" => id, "user_id" => user_id}) do
    user = conn.assigns.current_user

    case DirectGroups.elsewhere(id, user) do
      %{} = conv ->
        case DirectGroups.forward(conv, user, "remove", user_id) do
          {:ok, _} -> send_resp(conn, :no_content, "")
          {:error, reason} -> group_error(conn, reason)
        end

      nil ->
        case DirectMessaging.remove_member(id, user, user_id) do
          {:ok, %{conversation: conv, removed: removed, message: line}} ->
            DmEvents.removed(removed, id)

            if conv do
              DmEvents.system_line(conv.id, line)
              DmEvents.updated(conv.id)
            end

            # Their instance hears of it too (and drops its copy when they were its last).
            DirectGroups.changed(id, line, user, also: DirectGroups.domains_of([removed]))
            send_resp(conn, :no_content, "")

          {:error, reason} ->
            group_error(conn, reason)
        end
    end
  end

  # What the hub of a group hosted elsewhere answered, kept here.
  defp forwarded(conn, {:ok, %{} = conv}, user),
    do: json(conn, %{data: serialize_conversation(conv, user.id)})

  defp forwarded(conn, {:ok, nil}, _user), do: group_error(conn, :not_found)
  defp forwarded(conn, {:error, reason}, _user), do: group_error(conn, reason)

  defp put_if_sent(attrs, params, key, field) do
    if Map.has_key?(params, key), do: Map.put(attrs, field, params[key]), else: attrs
  end

  defp group_error(conn, %Ecto.Changeset{} = cs),
    do: conn |> put_status(:unprocessable_entity) |> json(%{errors: format_errors(cs)})

  defp group_error(conn, reason) when reason in [:not_found, :not_a_group],
    do: conn |> put_status(:not_found) |> json(%{error: "Conversation not found"})

  # Not in the group, not its owner, or adding someone who isn't a friend.
  defp group_error(conn, reason) when reason in [:not_a_member, :not_owner, :not_friends],
    do: conn |> put_status(:forbidden) |> json(%{error: to_string(reason)})

  defp group_error(conn, :remote),
    do: conn |> put_status(:unprocessable_entity) |> json(%{error: "remote"})

  # Someone of another instance joins only an encrypted group (docs/federation.md 9.1).
  defp group_error(conn, :not_encrypted),
    do: conn |> put_status(:unprocessable_entity) |> json(%{error: "group_not_encrypted"})

  # Another instance (one of theirs, or the group's hub) did not answer: nothing changed.
  defp group_error(conn, :unreachable),
    do: conn |> put_status(:bad_gateway) |> json(%{error: "unreachable"})

  # Too few or too many people, or nobody new to add.
  defp group_error(conn, reason) when reason in [:too_few, :too_many, :nothing_to_add],
    do:
      conn
      |> put_status(:unprocessable_entity)
      |> json(%{error: to_string(reason), max: DirectMessaging.max_group_members()})

  # GET /api/dm/:id/messages
  def list_messages(conn, %{"id" => id} = params) do
    user = conn.assigns.current_user

    if not DirectMessaging.member?(id, user.id) do
      conn |> put_status(:forbidden) |> json(%{error: "Not a member of this conversation"})
    else
      limit =
        case Integer.parse(params["limit"] || "50") do
          {n, ""} when n in 1..100 -> n
          _ -> 50
        end

      opts = [limit: limit, before: params["before"]]
      result = DirectMessaging.list_messages(id, opts)

      json(conn, %{
        messages: Enum.map(result.messages, &serialize_message/1),
        has_more: result.has_more
      })
    end
  end

  # POST /api/dm/:id/messages
  def create_message(conn, %{"id" => id} = params) do
    user = conn.assigns.current_user

    cond do
      not DirectMessaging.member?(id, user.id) ->
        conn |> put_status(:forbidden) |> json(%{error: "Not a member of this conversation"})

      not DirectMessaging.can_send?(id, user.id) ->
        conn |> put_status(:forbidden) |> json(%{error: "not_friends"})

      (gate = Dissonance.RateLimit.check(:message, user.id)) != :ok ->
        {:error, seconds} = gate
        DissonanceWeb.Throttle.refuse(conn, seconds)

      true ->
        send_message(conn, id, user, params)
    end
  end

  defp send_message(conn, id, user, params) do
    content = Map.get(params, "content", "")
    attachments = Map.get(params, "attachments", [])
    reply_to_id = Map.get(params, "reply_to_id")

    case DirectMessaging.create_message(id, user, %{
           content: content,
           attachments: attachments,
           reply_to_id: reply_to_id
         }) do
      {:ok, msg} ->
        serialized = serialize_message(msg)

        # Same real-time fan-out as DmChannel's "new_message", so messages sent over
        # REST (e.g. invites from the invite modal) show up without a reload.
        DissonanceWeb.Endpoint.broadcast("dm:#{id}", "new_message", serialized)
        DmEvents.message_sent(id, user.id, serialized)

        conn |> put_status(:created) |> json(%{data: serialized})

      # The conversation is end-to-end encrypted: plain text is never accepted in it.
      {:error, :encrypted} ->
        conn |> put_status(:unprocessable_entity) |> json(%{error: "encrypted"})

      {:error, cs} ->
        conn |> put_status(:unprocessable_entity) |> json(%{errors: format_errors(cs)})
    end
  end

  # POST /api/dm/:id/report  body: {"messageId": "...", "reason": "...", "texts": [{"id", "content"}]}
  # Reports someone else's message to the Dissonance team, with a copy of the conversation
  # up to it (Dissonance.Reports). The same message twice: the report already made.
  def report(conn, %{"id" => id} = params) do
    user = conn.assigns.current_user
    message_id = params["messageId"] || params["message_id"]

    # In an encrypted conversation the app also sends the text it read (`texts`).
    case Dissonance.Reports.report_dm(user, id, message_id, params["reason"], params["texts"] || []) do
      {:ok, report} ->
        conn |> put_status(:created) |> json(%{data: %{id: report.id, status: report.status}})

      {:error, :own_message} ->
        conn |> put_status(:unprocessable_entity) |> json(%{error: "cannot_report_own_message"})

      {:error, :not_found} ->
        conn |> put_status(:not_found) |> json(%{error: "message not found"})

      {:error, %Ecto.Changeset{} = cs} ->
        conn |> put_status(:unprocessable_entity) |> json(%{errors: format_errors(cs)})
    end
  end

  # ---------------------------------------------------------------------------
  # Serializers
  # ---------------------------------------------------------------------------

  defp serialize_conversation(conv, current_user_id),
    do: DirectMessaging.conversation_view(conv, current_user_id)

  defp serialize_message(m), do: DmEvents.message(m)

  defp format_errors(cs) do
    Ecto.Changeset.traverse_errors(cs, fn {msg, _} -> msg end)
  end
end
