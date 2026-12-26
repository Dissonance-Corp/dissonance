defmodule DissonanceWeb.E2eeController do
  @moduledoc """
  End-to-end encryption, the part about devices (docs/e2ee.md): an app registers its
  device and publishes key packages; an app in a conversation asks who its devices are
  and takes key packages to add them.

  Bytes travel as base64. The server reads none of them.
  """

  use DissonanceWeb, :controller

  alias Dissonance.{Accounts, DirectMessaging, E2ee}

  plug DissonanceWeb.Throttle, :e2ee_claim when action in [:claim_key_packages]
  plug DissonanceWeb.Throttle, :e2ee_backup when action in [:sign_devices]

  # GET /api/e2ee/device
  # The device of this session, with how many key packages the server still holds for it.
  # 404: this session has none (never registered, or the server lost it), and the app
  # registers again.
  def show_device(conn, _params) do
    case current_device(conn) do
      nil -> not_registered(conn)
      device -> json(conn, %{data: device_json(device)})
    end
  end

  # POST /api/e2ee/device  body: {"id": "<uuid>", "signatureKey": "<base64, 32 bytes>"}
  # Registers this session's device. The same key again answers the same device.
  # `id` is the id the app chose for it (a device signs `user/device` before it can ask
  # for one); without it the server makes one.
  def register_device(conn, params) do
    with {:ok, key} <- decode(params["signatureKey"]),
         {:ok, id} <- device_id(params["id"]),
         session_id when is_binary(session_id) <- Accounts.session_id(conn.assigns[:auth_token]),
         {:ok, device} <- E2ee.register_device(conn.assigns.current_user, session_id, key, id) do
      conn |> put_status(:created) |> json(%{data: device_json(device)})
    else
      # This session already has a device with another key or id, or the id is another
      # device's.
      {:error, reason} when reason in [:key_mismatch, :id_taken] ->
        conn |> put_status(:conflict) |> json(%{error: "device_exists"})

      :bad_id ->
        conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid_device_id"})

      # No session behind the request (it ended between the two plugs).
      nil ->
        conn |> put_status(:unauthorized) |> json(%{error: "unauthenticated"})

      _ ->
        conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid_signature_key"})
    end
  end

  # DELETE /api/e2ee/device
  # This app stops being a device (signing out of encryption): the server no longer lists
  # it and drops its key packages.
  def delete_device(conn, _params) do
    if device = current_device(conn), do: E2ee.delete_device(device)
    send_resp(conn, :no_content, "")
  end

  # POST /api/e2ee/device-signatures  body: {"signatures": [{"device": "<id>", "signature": "<base64, 64 bytes>"}]}
  # Signatures of this account's devices by its account key (docs/e2ee.md §15), all
  # stored or none. 409 `no_account_key`: the account has no backup with an account key;
  # 422 `invalid`: a device that is not the account's, or a signature that does not hold.
  def sign_devices(conn, %{"signatures" => list}) when is_list(list) and length(list) <= 100 do
    with {:ok, signatures} <- decode_signatures(list),
         {:ok, count} <- E2ee.sign_devices(conn.assigns.current_user, signatures) do
      json(conn, %{signed: count})
    else
      {:error, :no_account_key} ->
        conn |> put_status(:conflict) |> json(%{error: "no_account_key"})

      _ ->
        conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid"})
    end
  end

  def sign_devices(conn, _params),
    do: conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid"})

  defp decode_signatures(list) do
    Enum.reduce_while(list, {:ok, []}, fn
      %{"device" => device, "signature" => signature}, {:ok, acc} when is_binary(device) ->
        with {:ok, id} <- Ecto.UUID.cast(device), {:ok, bytes} <- decode(signature) do
          {:cont, {:ok, [{id, bytes} | acc]}}
        else
          _ -> {:halt, :error}
        end

      _, _ ->
        {:halt, :error}
    end)
    |> case do
      {:ok, acc} -> {:ok, Enum.reverse(acc)}
      other -> other
    end
  end

  # GET /api/e2ee/key-packages
  def key_package_status(conn, _params) do
    case current_device(conn) do
      nil -> not_registered(conn)
      device -> json(conn, %{data: device |> E2ee.key_package_status() |> status_json(device)})
    end
  end

  # POST /api/e2ee/key-packages  body: {"keyPackages": ["<base64>", …], "lastResort": "<base64>"}
  # Publishes one-time key packages (added to the ones there) and, optionally, the
  # last-resort one (replaces the one there).
  def put_key_packages(conn, params) do
    with %E2ee.Device{} = device <- current_device(conn),
         {:ok, packages} <- decode_list(params["keyPackages"] || []),
         {:ok, last_resort} <- decode_optional(params["lastResort"]),
         # The set for conversations hosted by other instances (docs/federation.md 9.3).
         federated = params["federated"] == true,
         {:ok, _status} <- E2ee.put_key_packages(device, packages, last_resort, federated) do
      json(conn, %{data: status_json(E2ee.key_package_status(device), device)})
    else
      nil ->
        not_registered(conn)

      {:error, :too_many} ->
        conn
        |> put_status(:unprocessable_entity)
        |> json(%{error: "too_many_key_packages", max: E2ee.max_key_packages()})

      _ ->
        conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid_key_package"})
    end
  end

  # GET /api/dm/:id/e2ee/devices
  # The devices of everyone in the conversation, for its members: what an app compares
  # its group with.
  def conversation_devices(conn, %{"id" => id}) do
    if member?(conn, id) do
      # Across instances: the devices of people of other instances, as their homes list them.
      naming = Dissonance.Federation.Direct.naming(id)
      if naming, do: Dissonance.Federation.Direct.refresh_devices(id)
      devices = E2ee.conversation_devices(id)
      keys = E2ee.account_keys_of(devices)
      json(conn, %{data: Enum.map(devices, &Dissonance.Federation.Direct.device_view(&1, keys, naming))})
    else
      not_a_member(conn)
    end
  end

  # POST /api/dm/:id/e2ee/key-packages  body: {"devices": ["<device id>", …]}
  # Takes one key package for each of these devices of the conversation's people, to add
  # them to its group. `missing` are the ones asked for that got none: not a device of
  # this conversation, or a device with no key package left.
  def claim_key_packages(conn, %{"id" => id} = params) do
    wanted = params["devices"]

    cond do
      not member?(conn, id) ->
        not_a_member(conn)

      not (is_list(wanted) and Enum.all?(wanted, &is_binary/1)) ->
        conn
        |> put_status(:unprocessable_entity)
        |> json(%{error: "devices must be a list of ids"})

      true ->
        naming = Dissonance.Federation.Direct.naming(id)
        if naming, do: Dissonance.Federation.Direct.refresh_devices(id)
        devices = id |> E2ee.conversation_devices() |> Enum.filter(&(&1.id in wanted))

        # Across instances: each device's key package from the set its credential fits.
        claimed =
          if naming,
            do:
              Dissonance.Federation.Direct.claim(
                Dissonance.Repo.get!(Dissonance.DirectMessaging.Conversation, id),
                devices
              ),
            else: E2ee.claim_key_packages(devices)

        keys = E2ee.account_keys_of(devices)
        got = MapSet.new(claimed, fn {device, _, _} -> device.id end)

        json(conn, %{
          data:
            Enum.map(claimed, fn {device, data, last_resort?} ->
              device
              |> Dissonance.Federation.Direct.device_view(keys, naming)
              |> Map.merge(%{keyPackage: Base.encode64(data), lastResort: last_resort?})
            end),
          missing: wanted |> Enum.uniq() |> Enum.reject(&MapSet.member?(got, &1))
        })
    end
  end

  # ---------------------------------------------------------------------------

  defp current_device(conn) do
    conn.assigns[:auth_token] |> Accounts.session_id() |> E2ee.device_of_session()
  end

  defp member?(conn, conversation_id) do
    match?({:ok, _}, Ecto.UUID.cast(conversation_id)) and
      DirectMessaging.member?(conversation_id, conn.assigns.current_user.id)
  end

  defp device_json(device),
    do:
      device
      |> E2ee.device_view()
      |> Map.put(:keyPackages, status_json(E2ee.key_package_status(device), device))

  # While this instance talks to others, also the set for conversations hosted elsewhere,
  # and the domain their credential names (docs/federation.md 9.3).
  defp status_json(%{count: count, last_resort: last_resort?}, device) do
    plain = %{count: count, lastResort: last_resort?, max: E2ee.max_key_packages()}

    if Dissonance.Federation.enabled?() do
      federated = E2ee.key_package_status(device, true)

      Map.put(plain, :federated, %{
        count: federated.count,
        lastResort: federated.last_resort,
        domain: Dissonance.Federation.domain()
      })
    else
      plain
    end
  end

  defp not_registered(conn),
    do: conn |> put_status(:not_found) |> json(%{error: "no_device"})

  defp not_a_member(conn),
    do: conn |> put_status(:forbidden) |> json(%{error: "Not a member of this conversation"})

  defp decode(value) when is_binary(value), do: Base.decode64(value)
  defp decode(_), do: :error

  defp device_id(nil), do: {:ok, nil}

  defp device_id(id) do
    case is_binary(id) and Ecto.UUID.cast(id) do
      {:ok, uuid} -> {:ok, uuid}
      _ -> :bad_id
    end
  end

  defp decode_optional(nil), do: {:ok, nil}
  defp decode_optional(value), do: decode(value)

  defp decode_list(values) when is_list(values) do
    Enum.reduce_while(values, {:ok, []}, fn value, {:ok, acc} ->
      case decode(value) do
        {:ok, bytes} -> {:cont, {:ok, [bytes | acc]}}
        :error -> {:halt, :error}
      end
    end)
    |> case do
      {:ok, list} -> {:ok, Enum.reverse(list)}
      :error -> :error
    end
  end

  defp decode_list(_), do: :error
end
