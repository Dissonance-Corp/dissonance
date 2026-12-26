defmodule Dissonance.E2ee do
  @moduledoc """
  The server's side of end-to-end encrypted messages (docs/e2ee.md): the directory of
  devices and the key packages they publish.

  The server holds public material only and reads none of it. A device is a signed-in
  session that registered a signing key; it stops existing when the session does, which
  is how the other apps learn it must leave their groups.

  What the server cannot promise is that this list is honest: it is the directory, so it
  could list a device of its own. The apps show when someone's devices change, and
  verification (safety numbers) is what settles it (docs/e2ee.md §6).
  """

  import Ecto.Query, warn: false

  alias Dissonance.Accounts.{Session, User}
  alias Dissonance.DirectMessaging.ConversationMember
  alias Dissonance.E2ee.{Device, KeyPackage}
  alias Dissonance.Repo

  # A key package measured 282 bytes; extensions may grow it, not by much.
  @max_key_package_bytes 4096
  # One-time key packages a device may keep on the server, and send in one request.
  @max_key_packages 100

  def max_key_packages, do: @max_key_packages

  # ---------------------------------------------------------------------------
  # Devices
  # ---------------------------------------------------------------------------

  @doc """
  Registers the device of session `session_id` with its public signing key.

  The same key again answers the device already there (an app that retries). Another key
  for the same session is refused: a device keeps its key for as long as it lives, and an
  app that lost it signs in again.

  `id` is the device's id when the app chose it. It has to: a device's identity in its
  groups is `user/device`, and it signs that before it can ask the server for anything.
  An app that signed in again after its session ended registers the same id and key, and
  goes on as the same device. An id another device holds is refused (`:id_taken`).
  """
  def register_device(%User{id: user_id} = user, session_id, signature_key, id \\ nil)
      when is_binary(session_id) and is_binary(signature_key) do
    case device_of_session(session_id) do
      %Device{signature_key: ^signature_key, id: existing} = device
      when is_nil(id) or id == existing ->
        {:ok, device}

      %Device{} ->
        {:error, :key_mismatch}

      nil ->
        %Device{id: id}
        |> Device.changeset(%{
          user_id: user_id,
          session_id: session_id,
          signature_key: signature_key
        })
        |> Repo.insert()
        |> case do
          {:ok, device} ->
            {:ok, device}

          # Two requests of the same session at once: the other one registered it.
          {:error, %{errors: [{:session_id, _} | _]}} ->
            register_device(user, session_id, signature_key, id)

          {:error, %{errors: [{:id, _} | _]}} ->
            {:error, :id_taken}

          {:error, changeset} ->
            {:error, changeset}
        end
    end
  end

  @doc "The device registered by this session, if any."
  def device_of_session(session_id) when is_binary(session_id),
    do: Repo.get_by(Device, session_id: session_id)

  def device_of_session(_), do: nil

  @doc "Removes a device: its key packages go with it, and the server stops listing it."
  def delete_device(%Device{} = device) do
    Repo.delete(device)
    :ok
  end

  @doc """
  The devices of these people whose session is still valid, oldest first. A session that
  expired but was not purged yet does not count. Someone of another instance has no session
  here: their devices are the ones their home instance lists, mirrored
  (`Dissonance.Federation.Direct`).
  """
  def list_devices(user_ids) when is_list(user_ids) do
    now = DateTime.utc_now()

    Repo.all(
      from d in Device,
        join: u in User,
        on: u.id == d.user_id,
        left_join: s in Session,
        on: s.id == d.session_id,
        where:
          d.user_id in ^user_ids and
            ((not is_nil(d.session_id) and s.expires_at > ^now) or
               (is_nil(d.session_id) and not is_nil(u.home_domain))),
        order_by: [asc: d.inserted_at, asc: d.id]
    )
  end

  @doc "The devices of everyone in a conversation: what an app reviews its group against."
  def conversation_devices(conversation_id) do
    conversation_id |> member_ids() |> list_devices()
  end

  defp member_ids(conversation_id) do
    Repo.all(
      from m in ConversationMember,
        where: m.conversation_id == ^conversation_id,
        select: m.user_id
    )
  end

  @doc """
  A device as the apps read it: who, which device, the key it signs with, its signature
  by its account's key (or nil), and that account key (from `account_keys`, or nil when
  the person has none).
  """
  def device_view(%Device{} = d, account_keys \\ %{}) do
    %{
      user: d.user_id,
      device: d.id,
      signatureKey: Base.encode64(d.signature_key),
      accountSignature: d.account_signature && Base.encode64(d.account_signature),
      accountKey: (key = Map.get(account_keys, d.user_id)) && Base.encode64(key)
    }
  end

  @doc "The account keys of the people of these devices (docs/e2ee.md §15)."
  def account_keys_of(devices) when is_list(devices) do
    ids = devices |> Enum.map(& &1.user_id) |> Enum.uniq()

    # Someone of another instance: the key their home lists, kept on their card.
    remote =
      Repo.all(
        from u in User,
          where: u.id in ^ids and not is_nil(u.home_domain) and not is_nil(u.home_account_key),
          select: {u.id, u.home_account_key}
      )
      |> Map.new()

    ids |> Dissonance.E2ee.Backup.account_keys() |> Map.merge(remote)
  end

  # -------------------------------------------------------------------------
  # The account key's signatures (docs/e2ee.md §15)
  # -------------------------------------------------------------------------

  @statement "dissonance-e2ee device v1" <> <<0>>

  @doc """
  What an account key signs for a device: the account id, the device id and the device's
  signing key, each after its length (2 bytes, big endian). The same bytes as
  `dissonance_e2ee::account::statement`.
  """
  def statement(user_id, device_id, signature_key) do
    [user_id, device_id, signature_key]
    |> Enum.reduce(@statement, fn part, acc -> acc <> <<byte_size(part)::16>> <> part end)
  end

  @doc "Whether `signature` is `account_key`'s signature of this device."
  def valid_signature?(account_key, %Device{} = d, signature)
      when is_binary(account_key) and is_binary(signature) do
    byte_size(account_key) == 32 and byte_size(signature) == 64 and
      :crypto.verify(:eddsa, :none, statement(d.user_id, d.id, d.signature_key), signature, [
        account_key,
        :ed25519
      ])
  end

  def valid_signature?(_, _, _), do: false

  @doc """
  Stores signatures of the account's devices by its account key: `[{device_id, signature}]`,
  all of them or none. Each is checked against the account key: the server cannot make
  one, and does not keep one that does not hold.

    * `{:ok, count}`
    * `{:error, :no_account_key}`: the account has no backup with an account key
    * `{:error, :invalid}`: a device that is not the account's, or a signature that does not hold
  """
  def sign_devices(%User{id: user_id}, signatures) when is_list(signatures) do
    account_key = Dissonance.E2ee.Backup.account_keys([user_id])[user_id]
    ids = Enum.map(signatures, &elem(&1, 0))

    devices =
      Repo.all(from d in Device, where: d.user_id == ^user_id and d.id in ^ids)
      |> Map.new(&{&1.id, &1})

    cond do
      is_nil(account_key) ->
        {:error, :no_account_key}

      signatures == [] or length(Enum.uniq(ids)) != length(ids) ->
        {:error, :invalid}

      not Enum.all?(signatures, fn {id, signature} ->
        valid_signature?(account_key, devices[id], signature)
      end) ->
        {:error, :invalid}

      true ->
        Repo.transaction(fn ->
          for {id, signature} <- signatures do
            Repo.update_all(from(d in Device, where: d.id == ^id),
              set: [account_signature: signature]
            )
          end

          length(signatures)
        end)
    end
  end

  # ---------------------------------------------------------------------------
  # Key packages
  # ---------------------------------------------------------------------------

  @doc """
  Stores key packages a device publishes: `packages` are one-time ones, added to the ones
  already there; `last_resort` (optional) replaces the device's last-resort package.

  `{:ok, %{count: one_time_now, last_resort: boolean}}`, or `{:error, :invalid}` (a
  package that is empty or too large) or `{:error, :too_many}` (more than the device may
  keep: nothing is stored). `federated`: the set for conversations hosted by other
  instances, whose credential names this one (docs/federation.md 9.3); each set has its own
  count and last-resort package.
  """
  def put_key_packages(device, packages, last_resort \\ nil, federated \\ false)

  def put_key_packages(%Device{id: device_id} = device, packages, last_resort, federated)
      when is_list(packages) and is_boolean(federated) do
    cond do
      not Enum.all?(packages ++ List.wrap(last_resort), &valid_package?/1) ->
        {:error, :invalid}

      length(packages) + count_key_packages(device, federated) > @max_key_packages ->
        {:error, :too_many}

      true ->
        now = DateTime.utc_now()

        row = fn data, last_resort? ->
          %{
            id: Ecto.UUID.generate(),
            device_id: device_id,
            data: data,
            last_resort: last_resort?,
            federated: federated,
            inserted_at: now
          }
        end

        Repo.transaction(fn ->
          if last_resort do
            Repo.delete_all(
              from k in KeyPackage,
                where: k.device_id == ^device_id and k.last_resort and k.federated == ^federated
            )

            Repo.insert_all(KeyPackage, [row.(last_resort, true)])
          end

          if packages != [], do: Repo.insert_all(KeyPackage, Enum.map(packages, &row.(&1, false)))
          key_package_status(device, federated)
        end)
    end
  end

  defp valid_package?(data),
    do: is_binary(data) and byte_size(data) in 1..@max_key_package_bytes

  @doc "How many one-time key packages the server still holds for a device."
  def count_key_packages(%Device{id: device_id}, federated \\ false) do
    Repo.aggregate(
      from(k in KeyPackage,
        where: k.device_id == ^device_id and not k.last_resort and k.federated == ^federated
      ),
      :count
    )
  end

  @doc "What a device needs to know to top up: `%{count: n, last_resort: boolean}`."
  def key_package_status(%Device{id: device_id} = device, federated \\ false) do
    %{
      count: count_key_packages(device, federated),
      last_resort:
        Repo.exists?(
          from k in KeyPackage,
            where: k.device_id == ^device_id and k.last_resort and k.federated == ^federated
        )
    }
  end

  @doc """
  Hands out one key package for each of `devices`: a one-time package, which is deleted so
  nobody else gets it, or the last-resort one when there is none left.

  Returns `[{device, data, last_resort?}]`; a device with no package at all is left out.
  Two requests at the same time never get the same one-time package. `federated`: from the
  set for conversations hosted by other instances.
  """
  def claim_key_packages(devices, federated \\ false) when is_list(devices) do
    Enum.flat_map(devices, fn %Device{} = device ->
      case take_one_time(device.id, federated) || last_resort(device.id, federated) do
        nil -> []
        {data, last_resort?} -> [{device, data, last_resort?}]
      end
    end)
  end

  # The oldest one-time package, deleted in the same statement. `SKIP LOCKED`: a second
  # request at the same moment takes the next one instead of waiting for this row.
  defp take_one_time(device_id, federated) do
    sql = """
    DELETE FROM e2ee_key_packages
    WHERE id = (
      SELECT id FROM e2ee_key_packages
      WHERE device_id = $1 AND NOT last_resort AND federated = $2
      ORDER BY inserted_at, id
      LIMIT 1
      FOR UPDATE SKIP LOCKED
    )
    RETURNING data
    """

    case Repo.query!(sql, [Ecto.UUID.dump!(device_id), federated]) do
      %{rows: [[data]]} -> {data, false}
      _ -> nil
    end
  end

  defp last_resort(device_id, federated) do
    case Repo.one(
           from k in KeyPackage,
             where: k.device_id == ^device_id and k.last_resort and k.federated == ^federated,
             select: k.data
         ) do
      nil -> nil
      data -> {data, true}
    end
  end
end
