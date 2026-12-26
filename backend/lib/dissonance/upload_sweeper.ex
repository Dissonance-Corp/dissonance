defmodule Dissonance.UploadSweeper do
  @moduledoc """
  Removes uploaded files that nothing refers to any more.

  `/uploads` is public: anyone with a link opens the file. Deleting a message drops its
  attachments (`Messaging.soft_delete_message/1`, `DirectMessaging.soft_delete_message/1`),
  but the file stayed on disk, and so did uploads that were never sent. This worker deletes
  them.

  What counts as "referred to" is found by looking, not by a list of fields: every text,
  JSON and array column of every table is searched for `uploads/<name>`. A new feature that
  stores an upload's address anywhere in the database is covered without touching this
  module; the cost is a full scan, once per run.

  Only files with a server-made name (`<uuid>.<ext>`, `Dissonance.Storage`) directly in the
  uploads folder or in its private attachment folder (`a/`, `Dissonance.PrivateAttachments`)
  are considered, and only when older than `@grace_days`: a file just uploaded may not be
  attached to anything yet. Other sub-folders (`desktop/`, the app builds) are never touched.

  `UPLOAD_SWEEP` picks what a run does:

    * `report` (default): logs how many files and bytes would go, deletes nothing;
    * `delete`: deletes them (and their S3 copies, best effort);
    * `off`: nothing.

  Only one node works at a time (a Postgres advisory lock), like `Analytics.RollupWorker`.
  """

  use GenServer

  require Logger

  alias Dissonance.Repo

  @interval_ms 6 * 60 * 60_000
  @grace_days 7
  @lock_key 7_314_220_552
  @upload_dir Path.expand("priv/static/uploads")
  @server_name ~r/\A[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\.[a-z0-9]{1,5}\z/
  @reference ~S"uploads/((?:a/)?[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\.[a-z0-9]{1,5})"
  # A name `referenced/1` may be asked about: a server-made one, in the folder or in `a/`.
  @wanted ~r/\A(?:a\/)?[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\.[a-z0-9]{1,5}\z/

  def start_link(opts \\ []) do
    GenServer.start_link(__MODULE__, opts, name: Keyword.get(opts, :name, __MODULE__))
  end

  @doc "`:report`, `:delete` or `:off`, from `UPLOAD_SWEEP` (`:report` when unset or unknown)."
  def mode do
    case System.get_env("UPLOAD_SWEEP", "") |> String.trim() |> String.downcase() do
      "delete" -> :delete
      "off" -> :off
      _ -> :report
    end
  end

  @doc """
  One run. Options (for tests): `:dir`, `:mode`, `:grace_days`, `:now` (unix seconds).
  `{:ok, %{orphans: n, bytes: n, deleted: n}}`, `:off`, or `:busy` (another node is running).
  """
  def run_once(opts \\ []) do
    mode = Keyword.get(opts, :mode, mode())
    dir = Keyword.get(opts, :dir, @upload_dir)
    grace = Keyword.get(opts, :grace_days, @grace_days)
    now = Keyword.get(opts, :now, System.os_time(:second))

    if mode == :off do
      :off
    else
      Repo.transaction(
        fn ->
          case Repo.query!("SELECT pg_try_advisory_xact_lock($1)", [@lock_key]) do
            %{rows: [[true]]} -> sweep(dir, mode, now - grace * 86_400)
            _ -> Repo.rollback(:busy)
          end
        end,
        timeout: :timer.minutes(10)
      )
      |> case do
        {:ok, result} -> {:ok, result}
        {:error, :busy} -> :busy
      end
    end
  end

  defp sweep(dir, mode, cutoff) do
    referenced = referenced_names()

    orphans =
      (old_server_files(dir, "", cutoff) ++ old_server_files(Path.join(dir, "a"), "a/", cutoff))
      |> Enum.reject(fn {name, _size} -> MapSet.member?(referenced, name) end)

    bytes = orphans |> Enum.map(&elem(&1, 1)) |> Enum.sum()
    deleted = if mode == :delete, do: Enum.count(orphans, &delete(dir, &1)), else: 0

    Logger.info(
      "[UploadSweeper] mode=#{mode} orphans=#{length(orphans)} bytes=#{bytes} deleted=#{deleted} " <>
        "referenced=#{MapSet.size(referenced)}"
    )

    %{orphans: length(orphans), bytes: bytes, deleted: deleted}
  end

  @doc false
  # Every `uploads/<name>` mentioned anywhere in the database.
  def referenced_names do
    Enum.reduce(text_columns(), MapSet.new(), fn [table, column], acc ->
      col = ~s(#{quote_ident(table)}.#{quote_ident(column)})

      %{rows: rows} =
        Repo.query!(
          "SELECT DISTINCT (regexp_matches(#{col}::text, $1, 'g'))[1] FROM #{quote_ident(table)} " <>
            "WHERE #{col}::text LIKE '%uploads/%'",
          [@reference]
        )

      Enum.reduce(rows, acc, fn [name], acc -> MapSet.put(acc, name) end)
    end)
  end

  @doc """
  Which of `names` the database mentions anywhere, as a set. A name is a file's path under
  the uploads folder, as server-made names go: `<uuid>.<ext>` or `a/<uuid>.<ext>`.

  The same look at every column as a run's, but only for these files: for whoever is about to
  delete a file for another reason (`Dissonance.ClipExpiry`) and must leave it when something
  else still uses it. A name of any other shape cannot be looked for, so it counts as in use.
  """
  def referenced(names) when is_list(names) do
    {known, unknown} = Enum.split_with(names, &(is_binary(&1) and Regex.match?(@wanted, &1)))
    wanted = MapSet.new(known)
    unknown = MapSet.new(unknown)

    if MapSet.size(wanted) == 0 do
      unknown
    else
      # No `%` or `_` in a server-made name: it goes into the pattern as it is.
      patterns = Enum.map(wanted, &("%uploads/" <> &1 <> "%"))

      Enum.reduce(text_columns(), unknown, fn [table, column], acc ->
        col = ~s(#{quote_ident(table)}.#{quote_ident(column)})

        %{rows: rows} =
          Repo.query!(
            "SELECT DISTINCT (regexp_matches(#{col}::text, $1, 'g'))[1] FROM #{quote_ident(table)} " <>
              "WHERE #{col}::text LIKE ANY($2)",
            [@reference, patterns]
          )

        # The pattern also finds a longer name that starts the same (`.web` in `.webm`).
        Enum.reduce(rows, acc, fn [name], acc ->
          if MapSet.member?(wanted, name), do: MapSet.put(acc, name), else: acc
        end)
      end)
    end
  end

  # Every column a file's address could be written in: text, JSON and arrays.
  defp text_columns do
    %{rows: columns} =
      Repo.query!("""
      SELECT table_name, column_name
      FROM information_schema.columns
      WHERE table_schema = 'public'
        AND table_name <> 'schema_migrations'
        AND (data_type IN ('text', 'character varying', 'json', 'jsonb') OR data_type = 'ARRAY')
      """)

    columns
  end

  defp quote_ident(name), do: ~s(") <> String.replace(name, ~s("), ~s("")) <> ~s(")

  # `{prefix <> name, size}` of the server-named files directly in `dir`, last changed before
  # `cutoff`. The names are relative to the uploads folder, like the references.
  defp old_server_files(dir, prefix, cutoff) do
    case File.ls(dir) do
      {:ok, names} ->
        for name <- names,
            Regex.match?(@server_name, name),
            {:ok, %File.Stat{type: :regular, mtime: mtime, size: size}} <-
              [File.stat(Path.join(dir, name), time: :posix)],
            mtime < cutoff,
            do: {prefix <> name, size}

      {:error, _} ->
        []
    end
  end

  defp delete(dir, {name, _size}) do
    case File.rm(Path.join(dir, name)) do
      :ok ->
        Dissonance.Storage.delete_s3_copy("uploads/" <> name)
        true

      {:error, reason} ->
        Logger.warning("[UploadSweeper] could not delete #{name}: #{inspect(reason)}")
        false
    end
  end

  # -- GenServer ---------------------------------------------------------------------

  @impl true
  def init(opts) do
    config = Application.get_env(:dissonance, __MODULE__, [])
    interval = Keyword.get(opts, :interval_ms) || Keyword.get(config, :interval_ms, @interval_ms)
    # `:manual` (tests) never schedules runs. The first one comes a few minutes after boot.
    if interval != :manual, do: Process.send_after(self(), :tick, 5 * 60_000)
    {:ok, %{interval: interval}}
  end

  @impl true
  def handle_info(:tick, %{interval: interval} = state) do
    try do
      run_once()
    rescue
      e -> Logger.error("[UploadSweeper] run failed: #{Exception.message(e)}")
    end

    Process.send_after(self(), :tick, interval)
    {:noreply, state}
  end
end
