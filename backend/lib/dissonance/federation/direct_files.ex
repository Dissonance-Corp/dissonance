defmodule Dissonance.Federation.DirectFiles do
  @moduledoc """
  The files of encrypted messages in conversations across instances (docs/federation.md
  9.4). The sender's app seals a file and uploads it to its own instance, as within one
  instance (`Dissonance.E2ee.Attachments`): opaque bytes that no server can read.

    * **To the hub.** A follower that passes on a message with files first offers them to the
      hub (`send_to_hub/3`). The hub fetches each one from it (`receive_files/3`, through
      `GET /api/federation/v1/dm/:id/uploads/:upload_id`, which serves only what was offered
      to that hub, for a few minutes) and answers with the paths it stored them under. The
      message then goes to the hub naming those paths, as an app names its uploads.
    * **To the followers.** Each item of the hub's sequence lists its message's files, by
      size only (`wire/1`). A follower fetches them from the hub before keeping the item
      (`fetch/2`, through `GET /api/federation/v1/dm/:id/messages/:message_id/files/:index`)
      and serves them to its own people with its own links. That happens off the request
      that delivered the item, one run at a time per conversation (`schedule/2`); the items
      after it wait, so the order holds.

  So an app never fetches from an instance that is not its own, and two followers never
  talk. A copy is ciphertext of at most the upload limit, and goes with its message
  (`Dissonance.UploadSweeper`).
  """

  use GenServer
  require Logger

  alias Dissonance.{AttachmentLinks, DirectMessaging, Repo, Storage, UploadLimits}
  alias Dissonance.Accounts.User
  alias Dissonance.DirectMessaging.{Conversation, DirectMessage}
  alias Dissonance.E2ee.Attachments
  alias Dissonance.Federation.{Cards, Client, Direct}

  @offers :federation_dm_file_offers
  @runs :federation_dm_catch_up
  # How long the hub may fetch what was offered to it.
  @offer_seconds 600
  # Moving a file between instances: a home upload of a few Mbit/s, 25 MB.
  @timeout 300_000
  # A run that could not fetch a file tries again this many times, waiting longer each time;
  # after that, the next item the hub delivers starts it again.
  @retries 5
  @retry_ms 5_000
  @upload_dir Path.expand("priv/static/uploads")
  @stored ~r|\A/uploads/((?:a/)?[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\.bin)\z|

  def start_link(_opts), do: GenServer.start_link(__MODULE__, nil, name: __MODULE__)

  @impl true
  def init(nil) do
    :ets.new(@offers, [:named_table, :public, :set])
    :ets.new(@runs, [:named_table, :public, :set])
    {:ok, nil}
  end

  # ---------------------------------------------------------------------------
  # To the hub
  # ---------------------------------------------------------------------------

  @doc """
  The follower side: `files` (`Attachments.from_paths/1` of uploads here) go to the hub of
  `c`, for a message of `user`'s. `{:ok, paths on the hub}` in the same order, or
  `{:error, :not_friends | :invalid | :unreachable}`. A file the hub already took (the message
  sent again, after a new epoch) is not sent twice.
  """
  def send_to_hub(%Conversation{hub_domain: hub} = c, %User{} = user, files)
      when is_binary(hub) do
    now = System.system_time(:second)
    known = Enum.map(files, &taken(c.id, &1["id"], hub, now))
    missing = for {file, nil} <- Enum.zip(files, known), do: file

    with {:ok, stored} <- offer(c, user, missing, now) do
      {:ok,
       Enum.zip_with(files, known, fn file, path -> path || Map.fetch!(stored, file["id"]) end)}
    end
  end

  defp taken(conversation_id, upload_id, hub, now) do
    case :ets.lookup(@offers, {conversation_id, upload_id}) do
      [{_, ^hub, expires, path}] when expires > now -> path
      _ -> nil
    end
  end

  defp offer(_c, _user, [], _now), do: {:ok, %{}}

  defp offer(c, user, files, now) do
    for file <- files,
        do: :ets.insert(@offers, {{c.id, file["id"]}, c.hub_domain, now + @offer_seconds, nil})

    body = %{
      "as" => user.id,
      "files" => Enum.map(files, &%{"id" => &1["id"], "size" => &1["size"]})
    }

    case Client.request(c.hub_domain, "POST", "/api/federation/v1/dm/#{c.id}/files", body,
           timeout: @timeout
         ) do
      {:ok, 200, %{"paths" => paths}} when length(paths) == length(files) ->
        for {file, path} <- Enum.zip(files, paths),
            do:
              :ets.insert(@offers, {{c.id, file["id"]}, c.hub_domain, now + @offer_seconds, path})

        {:ok, Map.new(Enum.zip(files, paths), fn {file, path} -> {file["id"], path} end)}

      {:ok, 403, _} ->
        {:error, :not_friends}

      {:ok, status, _} when status in [413, 422] ->
        {:error, :invalid}

      other ->
        Logger.info("[Federation] files to #{c.hub_domain}: #{inspect(other, limit: 3)}")
        {:error, :unreachable}
    end
  end

  @doc false
  # GET /api/federation/v1/dm/:id/uploads/:upload_id: the hub `domain` fetches a file this
  # instance offered it. `{:ok, path on disk}` or `{:error, :not_found}`.
  def upload_for(domain, conversation_id, upload_id) do
    now = System.system_time(:second)

    with {:ok, conversation_id} <- Ecto.UUID.cast(conversation_id),
         {:ok, upload_id} <- Ecto.UUID.cast(upload_id),
         [{_, ^domain, expires, _}] when expires > now <-
           :ets.lookup(@offers, {conversation_id, upload_id}),
         path = Path.join(@upload_dir, upload_id <> ".bin"),
         true <- File.regular?(path) do
      {:ok, path}
    else
      _ -> {:error, :not_found}
    end
  end

  @doc false
  # POST /api/federation/v1/dm/:id/files {as, files: [{id, size}]}: the hub takes the files of
  # a message one of `domain`'s people is about to send, from their instance. `{:ok, paths}`.
  def receive_files(domain, conversation_id, %{"as" => as, "files" => files})
      when is_list(files) do
    with {:ok, c} <- Direct.related_conversation(domain, conversation_id),
         nil <- c.hub_domain,
         %User{} = card <- Cards.get(domain, as),
         true <- DirectMessaging.can_send?(c.id, card.id) || {:error, :not_friends},
         {:ok, wanted} <- wanted(files),
         :ok <- limited(Dissonance.RateLimit.check(:upload, card.id)),
         :ok <- peer_files(domain, length(wanted)) do
      take_all(
        wanted,
        fn {id, _size} -> "/api/federation/v1/dm/#{c.id}/uploads/#{id}" end,
        domain
      )
    else
      {:error, _} = error -> error
      _ -> {:error, :not_found}
    end
  end

  def receive_files(_domain, _conversation_id, _body), do: {:error, :invalid}

  # Files to or from `domain` count against its budget, one by one.
  defp peer_files(domain, count) do
    if Enum.all?(1..count//1, fn _ ->
         Dissonance.RateLimit.check(:federation_files, "peer:" <> domain) == :ok
       end),
       do: :ok,
       else: {:error, :rate_limited}
  end

  defp wanted([_ | _] = files) do
    max = UploadLimits.file_max_bytes()

    list =
      for %{"id" => id, "size" => size} <- files,
          {:ok, id} <- [Ecto.UUID.cast(id)],
          is_integer(size) and size > 0 and size <= max,
          do: {id, size}

    if length(list) == length(files) and length(list) <= Attachments.max(),
      do: {:ok, list},
      else: {:error, :invalid}
  end

  defp wanted(_files), do: {:error, :invalid}

  defp limited(:ok), do: :ok
  defp limited({:error, _}), do: {:error, :rate_limited}

  # Each `{id, size}` fetched from `domain` (`path_of` gives its route) into a new upload here,
  # of exactly that size. All of them, or none (what was taken is removed).
  defp take_all(wanted, path_of, domain) do
    Enum.reduce_while(wanted, {:ok, []}, fn {_id, size} = file, {:ok, taken} ->
      case take(domain, path_of.(file), size) do
        {:ok, path} ->
          {:cont, {:ok, taken ++ [path]}}

        error ->
          Enum.each(taken, &File.rm(Path.join(@upload_dir, Path.basename(&1))))
          {:halt, error}
      end
    end)
  end

  defp take(domain, route, size) do
    id = Ecto.UUID.generate()
    File.mkdir_p!(@upload_dir)
    dest = Path.join(@upload_dir, id <> ".bin")

    case Client.download(domain, route, dest, size, @timeout) do
      {:ok, ^size} ->
        Storage.mirror_to_s3("uploads/#{id}.bin", dest, "application/octet-stream")
        {:ok, "/uploads/#{id}.bin"}

      other ->
        File.rm(dest)
        Logger.info("[Federation] a file from #{domain} was not taken: #{inspect(other)}")
        {:error, :unreachable}
    end
  end

  # ---------------------------------------------------------------------------
  # To the followers
  # ---------------------------------------------------------------------------

  @doc "A message's files as an item of the hub's sequence lists them: their sizes, in order."
  def wire(%DirectMessage{attachments: attachments}) do
    for %{"size" => size} <- attachments || [], do: %{"size" => size}
  end

  @doc false
  # GET /api/federation/v1/dm/:id/messages/:message_id/files/:index: a follower `domain`
  # fetches a file of a message of a conversation hosted here. `{:ok, path on disk}`.
  def file_for(domain, conversation_id, message_id, index) do
    with {:ok, c} <- Direct.related_conversation(domain, conversation_id),
         nil <- c.hub_domain,
         {:ok, message_id} <- Ecto.UUID.cast(message_id),
         %DirectMessage{deleted: false} = msg <- Repo.get(DirectMessage, message_id),
         true <- msg.conversation_id == c.id,
         {index, ""} when index >= 0 <- Integer.parse(index),
         %{"url" => url} <- Enum.at(msg.attachments || [], index),
         [_, name] <- Regex.run(@stored, AttachmentLinks.path_of(url)),
         path = Path.join(@upload_dir, name),
         true <- File.regular?(path) do
      {:ok, path}
    else
      _ -> {:error, :not_found}
    end
  end

  @doc """
  The follower side: the files of `message` (as an item of the hub's sequence carries it),
  fetched from the hub of `c` into uploads here. `{:ok, attachments}` as
  `Attachments.from_paths/1` gives them (none for a message without files), or `:error`.
  """
  def fetch(%Conversation{hub_domain: hub} = c, %{"id" => message_id, "files" => [_ | _] = files})
      when is_binary(hub) do
    max = UploadLimits.file_max_bytes()

    with {:ok, message_id} <- Ecto.UUID.cast(message_id),
         true <- length(files) <= Attachments.max(),
         sizes = for(%{"size" => s} <- files, is_integer(s) and s > 0 and s <= max, do: s),
         true <- length(sizes) == length(files),
         wanted = Enum.with_index(sizes, fn size, index -> {index, size} end),
         :ok <- peer_files(hub, length(wanted)),
         route = fn {index, _} ->
           "/api/federation/v1/dm/#{c.id}/messages/#{message_id}/files/#{index}"
         end,
         {:ok, paths} <- take_all(wanted, route, hub),
         {:ok, attachments} <- Attachments.from_paths(paths) do
      {:ok, attachments}
    else
      _ -> :error
    end
  end

  def fetch(_c, _message), do: {:ok, []}

  @doc "Whether an item of the hub's sequence holds files."
  def files?(%{"message" => %{"files" => [_ | _]}}), do: true
  def files?(_event), do: false

  @doc """
  Runs `fun` (a mirror reading the hub's sequence; `:ok` or `:error`) off the caller, one run
  at a time for each conversation: asked again while one runs, it runs once more after.
  `:error` (a file that could not be fetched) is tried again a few times. In tests
  (`config :dissonance, :federation_files_async, false`) it runs at once.
  """
  def schedule(conversation_id, fun) do
    cond do
      not Application.get_env(:dissonance, :federation_files_async, true) ->
        fun.()

      :ets.insert_new(@runs, {conversation_id, :running}) ->
        Task.Supervisor.start_child(Dissonance.TaskSupervisor, fn ->
          run(conversation_id, fun, 0)
        end)

      true ->
        :ets.insert(@runs, {conversation_id, :again})
    end

    :ok
  end

  defp run(id, fun, failures) do
    result =
      try do
        fun.()
      rescue
        e ->
          Logger.error("[Federation] reading conversation #{id}: #{Exception.message(e)}")
          :error
      end

    cond do
      result == :error and failures < @retries ->
        Process.sleep(@retry_ms * (failures + 1))
        :ets.insert(@runs, {id, :running})
        run(id, fun, failures + 1)

      result == :error ->
        :ets.delete(@runs, id)

      # Nobody asked again meanwhile: done.
      :ets.select_delete(@runs, [{{id, :running}, [], [true]}]) == 1 ->
        :ok

      true ->
        :ets.insert(@runs, {id, :running})
        run(id, fun, 0)
    end
  end
end
