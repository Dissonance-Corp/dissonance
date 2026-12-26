defmodule Dissonance.ClipExpiry do
  @moduledoc """
  Clips of a live ("Clipar") are kept for a day: then their file goes (the private copy the
  message points to, the public upload it came from, and their S3 copies) and so does the
  attachment. The message stays, with its text.

  Until then anyone who sees the message can watch and download the clip; the apps show
  until when (`expiresAt`). Every few minutes; one node at a time (a Postgres advisory lock).

  Whoever sends a message decides that an attachment expires and which file it points to, and
  any upload can be attached (someone's avatar, a file of another message). So a file goes
  only when nothing else in the database mentions it (`Dissonance.UploadSweeper.referenced/1`),
  asked once the expired attachments are gone: a clip takes its own file with it, never one
  that something else uses.
  """

  use GenServer

  import Ecto.Query
  require Logger

  alias Dissonance.Messaging.Attachment
  alias Dissonance.Repo

  @interval_ms 10 * 60_000
  @lock_key 7_314_220_554
  @upload_dir Path.expand("priv/static/uploads")
  @batch 200
  # A server-made name, in the folder or in `a/`: the only shape `UploadSweeper.referenced/1`
  # answers about, so nothing it cannot check is ever deleted here.
  @server_file ~r|\A/uploads/((?:a/)?[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\.[a-z0-9]{1,5})\z|

  def start_link(opts \\ []) do
    GenServer.start_link(__MODULE__, opts, name: Keyword.get(opts, :name, __MODULE__))
  end

  @doc """
  One run: deletes every clip past its time. Options (tests): `:now`, `:dir`.
  `{:ok, deleted}` or `:busy` (another node is running).
  """
  def run_once(opts \\ []) do
    now = Keyword.get(opts, :now, DateTime.utc_now())
    dir = Keyword.get(opts, :dir, @upload_dir)

    Repo.transaction(
      fn ->
        case Repo.query!("SELECT pg_try_advisory_xact_lock($1)", [@lock_key]) do
          %{rows: [[true]]} -> expire(now, dir)
          _ -> Repo.rollback(:busy)
        end
      end,
      # With clips to delete, every column is searched for their files (like a sweep).
      timeout: :timer.minutes(10)
    )
    |> case do
      {:ok, n} -> {:ok, n}
      {:error, :busy} -> :busy
    end
  end

  defp expire(now, dir) do
    expired =
      Repo.all(from a in Attachment, where: not is_nil(a.expires_at) and a.expires_at <= ^now, limit: @batch)

    # The attachments first: what still mentions a file after that is someone else's use of it.
    {n, _} = Repo.delete_all(from a in Attachment, where: a.id in ^Enum.map(expired, & &1.id))

    names = expired |> Enum.flat_map(&file_names/1) |> Enum.uniq()
    in_use = Dissonance.UploadSweeper.referenced(names)

    for name <- names, not MapSet.member?(in_use, name) do
      File.rm(Path.join(dir, name))
      Dissonance.Storage.delete_s3_copy("uploads/" <> name)
    end

    if n > 0 do
      Logger.info("[ClipExpiry] #{n} clip(s) past their day deleted, #{MapSet.size(in_use)} file(s) still in use left")
    end

    n
  end

  # The file the message points to (`a/<name>` when private) and the upload it came from
  # (`<attachment id>.<ext>`: the app sends the upload's id, and no other id is accepted,
  # `Attachment.own_id/1`). Only server-made names; `expire/2` leaves the ones still in use.
  defp file_names(%Attachment{url: url, id: id}) do
    own =
      case Regex.run(@server_file, url || "") do
        [_, name] -> [name]
        _ -> []
      end

    original =
      case own do
        [name] -> ["#{id}#{Path.extname(name)}"]
        _ -> []
      end

    Enum.uniq(own ++ original)
  end

  # -- GenServer ---------------------------------------------------------------------

  @impl true
  def init(opts) do
    config = Application.get_env(:dissonance, __MODULE__, [])
    interval = Keyword.get(opts, :interval_ms) || Keyword.get(config, :interval_ms, @interval_ms)
    if interval != :manual, do: Process.send_after(self(), :tick, 60_000)
    {:ok, %{interval: interval}}
  end

  @impl true
  def handle_info(:tick, %{interval: interval} = state) do
    try do
      run_once()
    rescue
      e -> Logger.error("[ClipExpiry] run failed: #{Exception.message(e)}")
    end

    Process.send_after(self(), :tick, interval)
    {:noreply, state}
  end
end
