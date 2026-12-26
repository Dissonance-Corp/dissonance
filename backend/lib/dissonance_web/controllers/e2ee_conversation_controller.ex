defmodule DissonanceWeb.E2eeConversationController do
  @moduledoc """
  End-to-end encryption, the part about conversations (docs/e2ee.md §4): turning it on,
  the conversation's sequence (messages, edits, commits, proposals) and welcomes.

  Bytes travel as base64 and the server reads none of them. Every request comes from a
  registered device (`E2eeController`): `404 no_device` otherwise.
  """

  use DissonanceWeb, :controller

  alias Dissonance.{Accounts, DirectMessaging, E2ee, RateLimit}
  alias Dissonance.DirectMessaging.Conversation
  alias Dissonance.E2ee.Conversations
  alias Dissonance.Federation.Direct
  alias Dissonance.Repo
  alias DissonanceWeb.{DmEvents, E2eeEvents}

  @default_page 200
  @max_page 500

  # GET /api/dm/:id/e2ee
  # The conversation's encryption: protocol, group, epoch, last sequence number and the
  # public group information (how a member's new device joins). `data: null` when it has
  # none.
  # Across instances (docs/federation.md 9.3) it also says `you`: how the conversation names
  # this person.
  def show(conn, %{"id" => id}) do
    if member?(conn, id) do
      state = Conversations.state(id)

      state =
        case state && Direct.naming(id) do
          %{} = naming ->
            Map.put(state, :you, Direct.person(naming[conn.assigns.current_user.id]))

          _ ->
            state
        end

      json(conn, %{data: state})
    else
      not_a_member(conn)
    end
  end

  # POST /api/dm/:id/e2ee
  #   {"generation": 0, "epoch": 1, "groupInfo": …, "welcome": …, "devices": ["<id>", …]}
  # Turns encryption on: this device created the group and added the others. One way.
  # On a conversation already encrypted, `generation` + 1 starts a new group (reset).
  def enable(conn, %{"id" => id} = params) do
    user = conn.assigns.current_user

    with {:member, true} <- {:member, member?(conn, id)},
         %E2ee.Device{} = device <- current_device(conn),
         :ok <- hosted_here(id),
         :ok <- RateLimit.check(:e2ee_enable, user.id),
         {:ok, attrs} <- enable_attrs(params),
         _ <- Direct.refresh_devices(id),
         {:ok, %{conversation: conversation, welcomes: welcomes}} <-
           Conversations.enable(id, device, attrs) do
      DmEvents.updated(id)
      E2eeEvents.welcomes(welcomes)
      Direct.after_enable(conversation, welcomes)
      conn |> put_status(:created) |> json(%{data: Conversations.state_view(conversation)})
    else
      {:error, {:conflict, state}} ->
        conn |> put_status(:conflict) |> json(%{error: "conflict", data: state})

      {:error, {:members_without_devices, users}} ->
        conn
        |> put_status(:unprocessable_entity)
        |> json(%{error: "members_without_devices", users: users})

      other ->
        refuse(conn, other)
    end
  end

  # GET /api/dm/:id/e2ee/events?after=<seq>&limit=<n>
  # The sequence after number `after` (default 0), in order. A device reads all of it and
  # skips nothing.
  def events(conn, %{"id" => id} = params) do
    with {:member, true} <- {:member, member?(conn, id)},
         {:ok, after_seq} <- whole(params["after"] || "0"),
         %{} = page <- Conversations.list_events(id, after_seq, page_size(params["limit"])) do
      naming = Direct.naming(id)

      json(conn, %{
        events: Enum.map(page.events, &event_view(&1, naming)),
        hasMore: page.has_more,
        state: Map.delete(page.state, :groupInfo)
      })
    else
      nil -> conn |> put_status(:conflict) |> json(%{error: "not_encrypted"})
      other -> refuse(conn, other)
    end
  end

  # POST /api/dm/:id/e2ee/events
  #   {"kind": "message", "generation": 0, "epoch": 3, "data": …, "replyToId": …,
  #    "attachments": ["/uploads/<uuid>.bin", …]}
  #   {"kind": "edit", …, "messageId": "<id>"}
  #   {"kind": "proposal", …}
  #   {"kind": "commit", …, "groupInfo": …, "welcome": …, "devices": ["<id>", …]}
  # Adds to the sequence. 409 `wrong_epoch` (with the current state): it was not made in
  # the group's current epoch, or another commit won it. The app catches up and sends again.
  def append(conn, %{"id" => id} = params) do
    user = conn.assigns.current_user
    kind = params["kind"]

    with {:member, true} <- {:member, member?(conn, id)},
         %E2ee.Device{} = device <- current_device(conn),
         :ok <- may_send(id, user, kind),
         :ok <- RateLimit.check(limit_of(kind), user.id),
         {:ok, attrs} <- append_attrs(params),
         {:ok, %{event: event}} <- send_item(id, user, device, kind, attrs, params) do
      conn |> put_status(:created) |> json(%{data: event_view(event, Direct.naming(id))})
    else
      {:error, {:wrong_epoch, state}} ->
        conn
        |> put_status(:conflict)
        |> json(%{error: "wrong_epoch", data: Map.delete(state, :groupInfo)})

      {:error, :not_encrypted} ->
        conn |> put_status(:conflict) |> json(%{error: "not_encrypted"})

      # Hosted by another instance that could not be reached.
      {:error, :unreachable} ->
        conn |> put_status(:bad_gateway) |> json(%{error: "unreachable"})

      {:error, %Ecto.Changeset{} = changeset} ->
        errors = Ecto.Changeset.traverse_errors(changeset, fn {message, _} -> message end)
        conn |> put_status(:unprocessable_entity) |> json(%{errors: errors})

      other ->
        refuse(conn, other)
    end
  end

  # GET /api/e2ee/welcomes
  # The welcomes waiting for this device, oldest first.
  def welcomes(conn, _params) do
    case current_device(conn) do
      nil ->
        refuse(conn, nil)

      device ->
        json(conn, %{
          data: device |> Conversations.list_welcomes() |> Enum.map(&E2eeEvents.welcome/1)
        })
    end
  end

  # DELETE /api/e2ee/welcomes/:id
  # This device joined with the welcome: the server drops it.
  def ack_welcome(conn, %{"id" => id}) do
    if device = current_device(conn), do: Conversations.delete_welcome(device, id)
    send_resp(conn, :no_content, "")
  end

  # ---------------------------------------------------------------------------

  # Hosted here: the sequence is numbered here, and what it accepted reaches the instances
  # that mirror it. Hosted elsewhere: the hub numbers it, and the mirror keeps its answer.
  defp send_item(id, user, device, kind, attrs, params) do
    case Repo.get(Conversation, id) do
      %Conversation{hub_domain: hub} = c when is_binary(hub) ->
        Direct.forward_append(c, user, device, kind, params)

      _ ->
        federated = Direct.federated?(id)
        if federated and kind == "commit", do: Direct.refresh_devices(id)

        # A message's files stay here; the followers fetch them (DirectFiles).
        with {:ok, %{event: event, welcomes: welcomes}} = ok <-
               Conversations.append(id, user, device, kind, attrs) do
          E2eeEvents.appended(event, user.id)
          E2eeEvents.welcomes(welcomes)
          if federated, do: Direct.after_append(event, welcomes)
          ok
        end
    end
  end

  # Only the hub's own people start (or reset) the group of a conversation across instances.
  defp hosted_here(id) do
    case Repo.get(Conversation, id) do
      %Conversation{hub_domain: hub} when is_binary(hub) -> {:error, :hub_only}
      _ -> :ok
    end
  end

  # Across instances an item also names its sender as the conversation does.
  defp event_view(event, nil), do: E2eeEvents.event(event)

  defp event_view(event, naming) do
    view = E2eeEvents.event(event)

    case naming[event.sender_id] do
      nil -> view
      name -> Map.put(view, :senderPerson, Direct.person(name))
    end
  end

  defp current_device(conn) do
    conn.assigns[:auth_token] |> Accounts.session_id() |> E2ee.device_of_session()
  end

  defp member?(conn, conversation_id) do
    match?({:ok, _}, Ecto.UUID.cast(conversation_id)) and
      DirectMessaging.member?(conversation_id, conn.assigns.current_user.id)
  end

  # Writing needs what writing always needed (two people who are no longer friends cannot
  # message each other). Commits and proposals are how devices leave and are removed, so
  # they stay possible.
  defp may_send(conversation_id, user, kind) when kind in ["message", "edit"] do
    if DirectMessaging.can_send?(conversation_id, user.id), do: :ok, else: {:error, :not_friends}
  end

  defp may_send(_conversation_id, _user, _kind), do: :ok

  defp limit_of("message"), do: :message
  defp limit_of("edit"), do: :edit
  defp limit_of(_), do: :e2ee_commit

  defp enable_attrs(params) do
    with {:ok, group_info} <- bytes(params["groupInfo"]),
         {:ok, welcome} <- bytes(params["welcome"]) do
      {:ok,
       %{
         generation: params["generation"],
         epoch: params["epoch"],
         group_info: group_info,
         welcome: welcome,
         devices: ids(params["devices"])
       }}
    end
  end

  defp append_attrs(params) do
    with {:ok, data} <- bytes(params["data"]),
         {:ok, group_info} <- optional_bytes(params["groupInfo"]),
         {:ok, welcome} <- optional_bytes(params["welcome"]) do
      {:ok,
       %{
         generation: params["generation"],
         epoch: params["epoch"],
         data: data,
         reply_to_id: params["replyToId"],
         # The encrypted files the message holds, as the paths their uploads were given.
         attachments: params["attachments"],
         message_id: params["messageId"],
         group_info: group_info,
         welcome: welcome,
         devices: ids(params["devices"] || [])
       }}
    end
  end

  defp bytes(value) when is_binary(value), do: Base.decode64(value)
  defp bytes(_), do: :error

  defp optional_bytes(nil), do: {:ok, nil}
  defp optional_bytes(value), do: bytes(value)

  # A list of ids, or something `Conversations` refuses as invalid.
  defp ids(list) when is_list(list),
    do: if(Enum.all?(list, &is_binary/1), do: list, else: :invalid)

  defp ids(_), do: :invalid

  defp whole(text) when is_binary(text) do
    case Integer.parse(text) do
      {n, ""} when n >= 0 -> {:ok, n}
      _ -> :error
    end
  end

  defp whole(_), do: :error

  defp page_size(nil), do: @default_page

  defp page_size(text) do
    case whole(text) do
      {:ok, n} when n in 1..@max_page -> n
      _ -> @default_page
    end
  end

  defp not_a_member(conn),
    do: conn |> put_status(:forbidden) |> json(%{error: "Not a member of this conversation"})

  # What every action answers the same way.
  defp refuse(conn, {:member, false}), do: not_a_member(conn)
  defp refuse(conn, nil), do: conn |> put_status(:not_found) |> json(%{error: "no_device"})

  defp refuse(conn, {:error, seconds}) when is_integer(seconds),
    do: DissonanceWeb.Throttle.refuse(conn, seconds)

  defp refuse(conn, {:error, :not_friends}),
    do: conn |> put_status(:forbidden) |> json(%{error: "not_friends"})

  defp refuse(conn, {:error, :not_author}),
    do: conn |> put_status(:forbidden) |> json(%{error: "not_author"})

  defp refuse(conn, {:error, :not_found}),
    do: conn |> put_status(:not_found) |> json(%{error: "message not found"})

  defp refuse(conn, {:error, :hub_only}),
    do: conn |> put_status(:forbidden) |> json(%{error: "hub_only"})

  defp refuse(conn, {:error, :unknown_devices}),
    do: conn |> put_status(:unprocessable_entity) |> json(%{error: "unknown_devices"})

  defp refuse(conn, _), do: conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid"})
end
