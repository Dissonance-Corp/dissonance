defmodule DissonanceWeb.FederationDirectController do
  @moduledoc """
  Direct messages across instances, the routes other instances call (signed, under
  `/api/federation/v1`, docs/federation.md section 9). `Dissonance.Federation.Direct` does the
  work; `conn.assigns.federation_domain` is the instance that signed the request.
  """

  use DissonanceWeb, :controller

  alias Dissonance.Federation.{Direct, DirectCalls, DirectFiles, DirectGroups}

  # POST /dm {conversation, from, to}: one of their people opened a conversation with one of ours.
  def open(conn, params) do
    case Direct.handle_open(domain(conn), params) do
      {:ok, id} ->
        conn |> put_status(:created) |> json(%{conversation: id})

      {:error, {:exists, id}} ->
        conn |> put_status(:conflict) |> json(%{error: :exists, conversation: id})

      {:error, :not_friends} ->
        conn |> put_status(:forbidden) |> json(%{error: :not_friends})

      {:error, _} ->
        conn |> put_status(:not_found) |> json(%{error: :not_found})
    end
  end

  # POST /dm/:id/events {as, device, kind, …}: one of their people sends to a conversation
  # hosted here.
  def append(conn, %{"id" => id} = params) do
    case Direct.append_for(domain(conn), id, Map.delete(params, "id")) do
      {:ok, answer} ->
        conn |> put_status(:created) |> json(answer)

      {:error, {:wrong_epoch, state}} ->
        conn |> put_status(:conflict) |> json(%{error: :wrong_epoch, state: state})

      {:error, :not_encrypted} ->
        conn |> put_status(:conflict) |> json(%{error: :not_encrypted})

      {:error, :not_friends} ->
        conn |> put_status(:forbidden) |> json(%{error: :not_friends})

      {:error, :not_author} ->
        conn |> put_status(:forbidden) |> json(%{error: :not_author})

      {:error, :unknown_devices} ->
        conn |> put_status(:unprocessable_entity) |> json(%{error: :unknown_devices})

      {:error, seconds} when is_integer(seconds) ->
        conn |> put_status(429) |> json(%{error: :rate_limited, retry_after: seconds})

      {:error, :not_found} ->
        conn |> put_status(:not_found) |> json(%{error: :not_found})

      _ ->
        conn |> put_status(:unprocessable_entity) |> json(%{error: :invalid})
    end
  end

  # GET /dm/:id/events?after=<seq>: the sequence of a conversation hosted here.
  def events(conn, %{"id" => id} = params) do
    after_seq =
      case Integer.parse(params["after"] || "0") do
        {n, ""} when n >= 0 -> n
        _ -> 0
      end

    case Direct.events_for(domain(conn), id, after_seq) do
      {:ok, page} -> json(conn, page)
      {:error, _} -> conn |> put_status(:not_found) |> json(%{error: :not_found})
    end
  end

  # POST /dm/:id/messages/:message_id {as, action}: one of their people deletes, pins or
  # unpins a message of a conversation hosted here.
  def message(conn, %{"id" => id, "message_id" => message_id} = params) do
    case Direct.message_for(domain(conn), id, message_id, params) do
      :ok -> json(conn, %{ok: true})
      {:error, :not_author} -> conn |> put_status(:forbidden) |> json(%{error: :not_author})
      {:error, _} -> conn |> put_status(:not_found) |> json(%{error: :not_found})
    end
  end

  # POST /dm/:id/group {as, action, …}: one of their people changes a group hosted here.
  def group(conn, %{"id" => id} = params) do
    case DirectGroups.change_for(domain(conn), id, Map.delete(params, "id")) do
      {:ok, answer} ->
        json(conn, answer)

      {:error, reason} when reason in [:not_found, :not_a_group] ->
        conn |> put_status(:not_found) |> json(%{error: :not_found})

      {:error, reason} when reason in [:not_a_member, :not_owner, :not_friends] ->
        conn |> put_status(:forbidden) |> json(%{error: reason})

      {:error, :unreachable} ->
        conn |> put_status(:bad_gateway) |> json(%{error: :unreachable})

      {:error, reason} when is_atom(reason) ->
        conn |> put_status(:unprocessable_entity) |> json(%{error: reason})

      {:error, _changeset} ->
        conn |> put_status(:unprocessable_entity) |> json(%{error: :invalid})
    end
  end

  # POST /dm/:id/call {as, action, video}: one of their people calls (answers, rejoins,
  # declines, leaves) in a conversation hosted here.
  # (Not `call/2`: that is how Phoenix runs a controller.)
  def dm_call(conn, %{"id" => id} = params) do
    case DirectCalls.call_for(domain(conn), id, params) do
      {:ok, answer} -> json(conn, answer)
      :ok -> send_resp(conn, :no_content, "")
      {:error, :not_friends} -> conn |> put_status(:forbidden) |> json(%{error: :not_friends})
      {:error, :not_direct} -> conn |> put_status(422) |> json(%{error: :not_direct})
      {:error, :no_call} -> conn |> put_status(:not_found) |> json(%{error: :no_call})
      {:error, _} -> conn |> put_status(:not_found) |> json(%{error: :not_found})
    end
  end

  # GET /dm/:id/call: the call of a conversation hosted here (their instance checks it).
  def current_call(conn, %{"id" => id}) do
    case DirectCalls.current_for(domain(conn), id) do
      {:ok, answer} -> json(conn, answer)
      {:error, _} -> conn |> put_status(:not_found) |> json(%{error: :no_call})
    end
  end

  # POST /dm/:id/call-state {call, line, version}: the hub says how a call is.
  def call_state(conn, %{"id" => id} = params) do
    case DirectCalls.handle_state(domain(conn), id, params) do
      :ok -> send_resp(conn, :no_content, "")
      {:error, _} -> conn |> put_status(:not_found) |> json(%{error: :not_found})
    end
  end

  # POST /dm/:id/typing {person, typing}: someone of a conversation we share typed.
  def typing(conn, %{"id" => id} = params) do
    case Dissonance.Federation.Typing.remote(domain(conn), id, params) do
      :ok -> send_resp(conn, :no_content, "")
      {:error, _} -> conn |> put_status(:not_found) |> json(%{error: :not_found})
    end
  end

  # POST /dm/:id/files {as, files: [{id, size}]}: one of their people is about to send a
  # message with files; this instance fetches them from theirs first.
  def files(conn, %{"id" => id} = params) do
    case DirectFiles.receive_files(domain(conn), id, params) do
      {:ok, paths} -> json(conn, %{paths: paths})
      {:error, :not_friends} -> conn |> put_status(:forbidden) |> json(%{error: :not_friends})
      {:error, :invalid} -> conn |> put_status(:unprocessable_entity) |> json(%{error: :invalid})
      {:error, :rate_limited} -> conn |> put_status(429) |> json(%{error: :rate_limited})
      {:error, :unreachable} -> conn |> put_status(:bad_gateway) |> json(%{error: :unreachable})
      {:error, _} -> conn |> put_status(:not_found) |> json(%{error: :not_found})
    end
  end

  # GET /dm/:id/uploads/:upload_id: a file this instance offered their instance, the hub.
  def upload(conn, %{"id" => id, "upload_id" => upload_id}),
    do: sealed(conn, DirectFiles.upload_for(domain(conn), id, upload_id))

  # GET /dm/:id/messages/:message_id/files/:index: a file of a message hosted here.
  def file(conn, %{"id" => id, "message_id" => message_id, "index" => index}),
    do: sealed(conn, DirectFiles.file_for(domain(conn), id, message_id, index))

  # Ciphertext: served as opaque bytes, never as anything a browser would open.
  defp sealed(conn, {:ok, path}) do
    conn
    |> put_resp_header("content-type", "application/octet-stream")
    |> put_resp_header("x-content-type-options", "nosniff")
    |> send_file(200, path)
  end

  defp sealed(conn, _), do: conn |> put_status(:not_found) |> json(%{error: :not_found})

  # GET /e2ee/devices?user=&conversation=: the devices of one of our people.
  def devices(conn, params) do
    case Direct.devices_for(domain(conn), params) do
      {:ok, answer} -> json(conn, answer)
      {:error, _} -> conn |> put_status(:not_found) |> json(%{error: :not_found})
    end
  end

  # POST /e2ee/key-packages {conversation, devices}: key packages of our devices.
  def key_packages(conn, params) do
    case Direct.key_packages_for(domain(conn), params) do
      {:ok, list} -> json(conn, %{keyPackages: list})
      {:error, :rate_limited} -> conn |> put_status(429) |> json(%{error: :rate_limited})
      {:error, _} -> conn |> put_status(:not_found) |> json(%{error: :not_found})
    end
  end

  defp domain(conn), do: conn.assigns.federation_domain
end
