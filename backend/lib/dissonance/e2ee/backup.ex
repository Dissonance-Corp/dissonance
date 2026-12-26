defmodule Dissonance.E2ee.Backup do
  @moduledoc """
  A person's backup of their end-to-end encrypted conversations (docs/e2ee.md §15).

  The server keeps it and reads none of it:

    * the **root key**, wrapped under the recovery key the person wrote down (which the
      server never sees), for a new device to unwrap;
    * **records**, each sealed with the root key under an id the app chose. Writing a
      record again replaces it; writing it with no data removes it (a message deleted).

  Records are numbered in the order they are written (`seq`), so a device reads what was
  written after the last one it saw. The operator sets how much one account may keep
  (`E2EE_BACKUP_MAX_BYTES`, 100 MB by default); nothing expires.
  """

  import Ecto.Query

  alias Dissonance.Accounts.User
  alias Dissonance.Repo

  @mb 1_048_576
  @default_max 100 * @mb
  # A record holds one message (4000 characters, 10 files' keys and names) and its padding.
  @max_record 64 * 1024
  @max_wrapped 1024
  # Ed25519.
  @account_key_bytes 32
  @max_batch 100
  @max_page 500
  @id ~r/\A[\x21-\x7e]{1,200}\z/

  defmodule State do
    @moduledoc false
    use Ecto.Schema

    @primary_key {:user_id, :binary_id, autogenerate: false}
    schema "e2ee_backups" do
      field :version, :integer
      field :wrapped_root, :binary
      # The account key's public half (docs/e2ee.md §15), derived from the root key.
      field :account_key, :binary
      timestamps(type: :utc_datetime_usec)
    end
  end

  defmodule Record do
    @moduledoc false
    use Ecto.Schema

    @primary_key false
    schema "e2ee_backup_records" do
      field :user_id, :binary_id, primary_key: true
      field :record_id, :string, primary_key: true
      field :data, :binary
      field :seq, :integer
      timestamps(type: :utc_datetime_usec)
    end
  end

  @doc "How much one account may keep, in bytes (`E2EE_BACKUP_MAX_BYTES`)."
  def max_bytes do
    with value when is_binary(value) <- System.get_env("E2EE_BACKUP_MAX_BYTES"),
         {n, ""} when n > 0 <- Integer.parse(value) do
      n
    else
      _ -> @default_max
    end
  end

  def max_batch, do: @max_batch

  @doc "The account's backup, with how many records and bytes it holds; nil when it has none."
  def get(%User{id: user_id}) do
    case Repo.get(State, user_id) do
      nil ->
        nil

      state ->
        {count, bytes} =
          Repo.one(
            from r in Record,
              where: r.user_id == ^user_id,
              select: {count(r.record_id), coalesce(sum(fragment("octet_length(?)", r.data)), 0)}
          )

        %{state: state, records: count, bytes: to_integer(bytes)}
    end
  end

  defp to_integer(%Decimal{} = d), do: Decimal.to_integer(d)
  defp to_integer(n), do: n

  @doc """
  Starts the backup, or keeps its records and stores the root key wrapped anew (a new
  recovery key). `account_key` is the public half of the account key (32 bytes) or nil
  to keep the one there. A different account key makes every signature of the account's
  devices void: they were made by the other one. `{:error, :invalid}` for something that
  cannot be a wrapped key or an account key.
  """
  def put(user, version, wrapped, account_key \\ nil)

  def put(%User{id: user_id}, version, wrapped, account_key)
      when is_integer(version) and version > 0 and is_binary(wrapped) and
             (is_nil(account_key) or byte_size(account_key) == @account_key_bytes) do
    if byte_size(wrapped) in 1..@max_wrapped do
      Repo.transaction(fn ->
        before = Repo.one(from s in State, where: s.user_id == ^user_id, lock: "FOR UPDATE")
        keep = if before, do: before.account_key
        key = account_key || keep
        now = DateTime.utc_now()

        state =
          %State{user_id: user_id, version: version, wrapped_root: wrapped, account_key: key}
          |> Repo.insert!(
            on_conflict: [
              set: [version: version, wrapped_root: wrapped, account_key: key, updated_at: now]
            ],
            conflict_target: :user_id
          )

        if keep && key != keep, do: void_signatures(user_id)
        state
      end)
    else
      {:error, :invalid}
    end
  end

  def put(_user, _version, _wrapped, _account_key), do: {:error, :invalid}

  @doc "Deletes the backup and every record of it, and the account key with it."
  def delete(%User{id: user_id}) do
    Repo.transaction(fn ->
      Repo.delete_all(from s in State, where: s.user_id == ^user_id)
      void_signatures(user_id)
    end)

    :ok
  end

  @doc "The account keys of these people that have one: `%{user_id => public key}`."
  def account_keys(user_ids) when is_list(user_ids) do
    Repo.all(
      from s in State,
        where: s.user_id in ^user_ids and not is_nil(s.account_key),
        select: {s.user_id, s.account_key}
    )
    |> Map.new()
  end

  defp void_signatures(user_id) do
    Repo.update_all(
      from(d in Dissonance.E2ee.Device, where: d.user_id == ^user_id),
      set: [account_signature: nil]
    )
  end

  @doc """
  Writes records: `[{id, data}]`, where `data` nil removes the record. All or nothing.

    * `{:ok, written}`
    * `{:error, :no_backup}`: the account has no backup (turned off on another device)
    * `{:error, :full}`: it would hold more than `max_bytes/0`
    * `{:error, :invalid}`: too many, an id or a record that cannot be
  """
  def write(%User{id: user_id}, records) when is_list(records) do
    with true <- length(records) in 1..@max_batch,
         true <- Enum.all?(records, &valid_record?/1),
         true <- records |> Enum.map(&elem(&1, 0)) |> Enum.uniq() |> length() == length(records) do
      Repo.transaction(fn ->
        # One writer per account at a time, so the size check holds.
        state =
          Repo.one(from s in State, where: s.user_id == ^user_id, lock: "FOR UPDATE") ||
            Repo.rollback(:no_backup)

        {gone, kept} = Enum.split_with(records, fn {_id, data} -> is_nil(data) end)
        ids = Enum.map(records, &elem(&1, 0))

        current =
          Repo.one(
            from r in Record,
              where: r.user_id == ^user_id and r.record_id not in ^ids,
              select: coalesce(sum(fragment("octet_length(?)", r.data)), 0)
          )

        incoming = kept |> Enum.map(fn {_id, data} -> byte_size(data) end) |> Enum.sum()
        if to_integer(current) + incoming > max_bytes(), do: Repo.rollback(:full)

        gone_ids = Enum.map(gone, &elem(&1, 0))

        Repo.delete_all(
          from r in Record, where: r.user_id == ^user_id and r.record_id in ^gone_ids
        )

        now = DateTime.utc_now()

        for {id, data} <- kept do
          seq =
            Repo.one!(
              from(f in fragment("SELECT nextval('e2ee_backup_record_seq') AS n"), select: f.n)
            )

          Repo.insert!(
            %Record{
              user_id: state.user_id,
              record_id: id,
              data: data,
              seq: seq,
              inserted_at: now,
              updated_at: now
            },
            on_conflict: [set: [data: data, seq: seq, updated_at: now]],
            conflict_target: [:user_id, :record_id]
          )
        end

        length(records)
      end)
    else
      _ -> {:error, :invalid}
    end
  end

  def write(_user, _records), do: {:error, :invalid}

  defp valid_record?({id, nil}) when is_binary(id), do: Regex.match?(@id, id)

  defp valid_record?({id, data}) when is_binary(id) and is_binary(data),
    do: Regex.match?(@id, id) and byte_size(data) in 1..@max_record

  defp valid_record?(_), do: false

  @doc """
  The records written after `seq` `after_seq`, in the order they were written:
  `%{records: [%Record{}], has_more: boolean}`. nil when the account has no backup.
  """
  def list(%User{id: user_id}, after_seq, limit \\ @max_page) do
    if Repo.exists?(from s in State, where: s.user_id == ^user_id) do
      limit = limit |> max(1) |> min(@max_page)

      rows =
        Repo.all(
          from r in Record,
            where: r.user_id == ^user_id and r.seq > ^after_seq,
            order_by: r.seq,
            limit: ^(limit + 1)
        )

      %{records: Enum.take(rows, limit), has_more: length(rows) > limit}
    end
  end
end
