defmodule Dissonance.PrivateAttachments do
  @moduledoc """
  Puts message attachments in the private folder (`/uploads/a/`, served only with a signed
  link, see `Dissonance.AttachmentLinks`). On while `SIGNED_ATTACHMENTS` is `true`.

  **When a message is sent** (`claim/1`): an attachment `/uploads/<file>` gets a new private
  name, `/uploads/a/<new uuid>.<ext>`, as a hard link to the same bytes (instant, no extra
  space; a copy where links don't work). The file is never moved: anyone can attach any public
  upload, someone's avatar included, and moving it would break it for everyone. Once the
  message is saved, `drop_originals/1` deletes the public original if nothing else refers to
  it: every reader gets the attachment's id, which is the original's name.

  **Messages sent before** (`backfill/0`, started once at boot): every attachment of channel
  messages, DMs and DM report copies gets its private name the same way. Done through the
  Ecto schemas, in batches, so each column keeps its real type.

  **GIFs** (`publicize/1`): a signed private link that leaves a message's attachments, a
  favorite or a GIF sent from the server's library, becomes a public copy, so it keeps
  working after the link expires (the design agreed for the GIF library).
  """

  import Ecto.Query

  require Logger

  alias Dissonance.{AttachmentLinks, ChatAccess, Repo, UploadSweeper}
  alias Dissonance.Accounts.User
  alias Dissonance.DirectMessaging.DirectMessage
  alias Dissonance.Messaging.{Attachment, Message}
  alias Dissonance.Reports.Report

  @upload_dir Path.expand("priv/static/uploads")
  @public ~r|\A/uploads/([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})(\.[a-z0-9]{1,5})\z|
  @signed_in_text ~r{(https?://[^\s/]+)?(/uploads/a/[A-Za-z0-9][A-Za-z0-9._-]*)\?e=(\d+)&s=([A-Za-z0-9_-]+)}
  @batch 500
  @lock_key 7_314_220_553

  @doc "Whether new attachments go to the private folder (`SIGNED_ATTACHMENTS=true`)."
  def enabled? do
    value = System.get_env("SIGNED_ATTACHMENTS", "") |> String.trim() |> String.downcase()
    value in ["1", "true"]
  end

  @doc """
  The path to store for an attachment the client sent:

    * a private path (signed or not) → the plain path (a client re-sending what it got;
      `claim_attachments/2` has already dropped the ones the sender cannot read);
    * a server-made public upload, with the feature on and the file there → a new private
      name linked to it;
    * anything else → unchanged (the changeset decides whether it is acceptable).
  """
  def claim(url, dir \\ @upload_dir)

  def claim(url, dir) when is_binary(url) do
    path = AttachmentLinks.path_of(url)

    cond do
      AttachmentLinks.private?(path) -> path
      enabled?() -> private_copy(path, dir) || url
      true -> url
    end
  end

  def claim(other, _dir), do: other

  @doc """
  A message's attrs before saving (atom or string keys): its attachments through
  `claim_attachments/2` for `sender`, and signed private links in the text through
  `publicize/1` (a GIF sent from the server's library).
  """
  def prepare_message(attrs, %User{} = sender) when is_map(attrs) do
    attrs
    |> update_key([:attachments, "attachments"], fn
      list when is_list(list) -> claim_attachments(list, sender)
      other -> other
    end)
    |> update_key([:content, "content"], &publicize/1)
  end

  @doc """
  The attachments (maps with a `url`, atom or string key) as they are stored on a message
  `sender` sends, each `url` through `claim/1`.

  A private file goes along only when `sender` can already read it: it is on a message of a
  chat they are in (forwarding, re-sending). Any other private path is dropped. Knowing a
  file's name is not access to it: without this, someone who once saw a link (a member
  kicked since, say) could attach it to a message of their own and keep getting fresh
  links to it.
  """
  def claim_attachments(list, %User{} = sender, dir \\ @upload_dir) when is_list(list) do
    private =
      for att <- list, url = url_of(att), is_binary(url), AttachmentLinks.private?(url), uniq: true,
        do: AttachmentLinks.path_of(url)

    readable = readable_paths(sender, private)

    list
    |> Enum.filter(fn att ->
      case url_of(att) do
        url when is_binary(url) ->
          not AttachmentLinks.private?(url) or MapSet.member?(readable, AttachmentLinks.path_of(url))

        _ ->
          true
      end
    end)
    |> Enum.map(&claim_attachment(&1, dir))
  end

  @doc """
  After a message is saved: deletes the public originals among `sent` (its attachments as the
  client sent them, or attrs holding them) that `claim/1` gave a private name and that nothing
  refers to any more (`Dissonance.UploadSweeper.referenced/1`; an avatar, an earlier message).

  The attachment's id, sent to every reader, is the original's name (`Attachment.own_id/1`):
  while the original stayed, someone who lost access could still open `/uploads/<id>.<ext>`
  without a signed link. Not done in `claim/1`: a message refused after it would lose its
  file for the next try. In the background, as the check reads every text column.
  """
  def drop_originals(%{} = attrs), do: drop_originals(attrs[:attachments] || attrs["attachments"])

  def drop_originals(sent) when is_list(sent) do
    paths =
      for att <- sent, url = url_of(att), is_binary(url), path = AttachmentLinks.path_of(url),
          Regex.match?(@public, path), uniq: true,
          do: path

    if enabled?() and paths != [] do
      in_background(fn ->
        in_use = paths |> Enum.map(&String.replace_prefix(&1, "/uploads/", "")) |> UploadSweeper.referenced()

        for path <- paths, not MapSet.member?(in_use, String.replace_prefix(path, "/uploads/", "")),
            do: Dissonance.Storage.delete_upload(path)
      end)
    end

    :ok
  end

  def drop_originals(_), do: :ok

  defp in_background(fun) do
    if Application.get_env(:dissonance, :private_attachments_async, true) do
      {:ok, _} = Task.Supervisor.start_child(Dissonance.TaskSupervisor, fun)
    else
      # Tests: inline, so nothing runs after the test (and its DB sandbox) is gone.
      fun.()
    end
  end

  defp url_of(%{"url" => url}), do: url
  defp url_of(%{url: url}), do: url
  defp url_of(_), do: nil

  @doc """
  The private paths among `paths` that `user` can read now: each is a file of a live message
  (channel or DM) in a chat they can read (`Dissonance.ChatAccess`).
  """
  def readable_paths(_user, []), do: MapSet.new()

  def readable_paths(%User{} = user, paths) when is_list(paths) do
    channel_rows =
      Repo.all(
        from a in Attachment,
          join: m in Message,
          on: m.id == a.message_id,
          where: a.url in ^paths and m.deleted == false,
          distinct: true,
          select: {a.url, "channel", m.channel_id}
      )

    %{rows: dm_rows} =
      Repo.query!(
        """
        SELECT DISTINCT att->>'url', d.conversation_id
        FROM direct_messages d, jsonb_array_elements(d.attachments) AS att
        WHERE NOT d.deleted AND jsonb_typeof(d.attachments) = 'array' AND att->>'url' = ANY($1)
        """,
        [paths]
      )

    rows = channel_rows ++ Enum.map(dm_rows, fn [url, conv] -> {url, "dm", Ecto.UUID.cast!(conv)} end)

    # One access check per chat, however many files it has.
    allowed =
      rows
      |> Enum.map(fn {_url, scope, id} -> {scope, id} end)
      |> Enum.uniq()
      |> Enum.filter(fn {scope, id} -> ChatAccess.can_access?(user, scope, id) end)
      |> MapSet.new()

    for {url, scope, id} <- rows, MapSet.member?(allowed, {scope, id}), into: MapSet.new(), do: url
  end

  defp update_key(map, keys, fun) do
    Enum.reduce(keys, map, fn key, acc ->
      if is_map_key(acc, key), do: Map.update!(acc, key, fun), else: acc
    end)
  end

  defp claim_attachment(%{} = att, dir) do
    Enum.reduce([:url, "url"], att, fn key, acc ->
      if is_map_key(acc, key), do: Map.update!(acc, key, &claim(&1, dir)), else: acc
    end)
  end

  defp claim_attachment(other, _dir), do: other

  @doc """
  Replaces each validly signed private link in `text` (relative or with a host) by a public
  copy of the file. Links that are not ours, expired or tampered with stay as they are.
  """
  def publicize(text, dir \\ @upload_dir)

  def publicize(text, dir) when is_binary(text) do
    if String.contains?(text, "/uploads/a/") do
      Regex.replace(@signed_in_text, text, fn whole, host, path, e, s ->
        with true <- AttachmentLinks.valid?(path, e, s),
             public when is_binary(public) <- public_copy(path, dir) do
          host <> public
        else
          _ -> whole
        end
      end)
    else
      text
    end
  end

  def publicize(other, _dir), do: other

  # -- links -----------------------------------------------------------------------

  defp private_copy(path, dir) do
    with [_, _uuid, ext] <- Regex.run(@public, path),
         source = Path.join(dir, String.replace_prefix(path, "/uploads/", "")),
         true <- File.regular?(source) do
      name = Ecto.UUID.generate() <> ext
      link!(source, Path.join([dir, "a", name]), dir)
      "/uploads/a/" <> name
    else
      _ -> nil
    end
  end

  defp public_copy(path, dir) do
    source = Path.join(dir, String.replace_prefix(path, "/uploads/", ""))

    if File.regular?(source) do
      name = Ecto.UUID.generate() <> Path.extname(path)
      link!(source, Path.join(dir, name), dir)
      "/uploads/" <> name
    end
  end

  defp link!(source, dest, dir) do
    File.mkdir_p!(Path.dirname(dest))

    case File.ln(source, dest) do
      :ok -> :ok
      {:error, _} -> File.cp!(source, dest)
    end

    key = "uploads/" <> Path.relative_to(dest, dir)
    Dissonance.Storage.mirror_to_s3(key, dest, MIME.from_path(dest))
  end

  # -- messages sent before -----------------------------------------------------------

  @doc false
  # Boot task. Off in tests (`config :dissonance, :private_attachments_backfill, false`).
  def maybe_backfill do
    if enabled?() and Application.get_env(:dissonance, :private_attachments_backfill, true),
      do: backfill(),
      else: :ok
  end

  @doc """
  Gives every attachment of earlier messages its private name. Idempotent (private paths are
  skipped), one node at a time. `{:ok, %{attachments: n, dms: n, reports: n}}` or `:busy`.
  """
  def backfill(dir \\ @upload_dir) do
    Repo.transaction(
      fn ->
        case Repo.query!("SELECT pg_try_advisory_xact_lock($1)", [@lock_key]) do
          %{rows: [[true]]} ->
            result = %{
              attachments: backfill_attachments(dir),
              dms: backfill_dms(dir),
              reports: backfill_reports(dir)
            }

            Logger.info("[PrivateAttachments] backfill #{inspect(result)}")
            result

          _ ->
            Repo.rollback(:busy)
        end
      end,
      timeout: :infinity
    )
    |> case do
      {:ok, result} -> {:ok, result}
      {:error, :busy} -> :busy
    end
  end

  defp backfill_attachments(dir) do
    from(a in Attachment, where: not like(a.url, "/uploads/a/%"), select: [:id, :url])
    |> Repo.all()
    |> Enum.chunk_every(@batch)
    |> Enum.reduce(0, fn batch, count ->
      Enum.reduce(batch, count, fn att, count ->
        case private_copy(att.url, dir) do
          nil ->
            count

          new ->
            Repo.update_all(from(a in Attachment, where: a.id == ^att.id), set: [url: new])
            count + 1
        end
      end)
    end)
  end

  # DMs: `attachments` is a single jsonb holding a list of maps.
  defp backfill_dms(dir) do
    from(d in DirectMessage, where: d.attachments != ^[], select: struct(d, [:id, :attachments]))
    |> Repo.all()
    |> Enum.reduce(0, fn dm, count ->
      {updated, changed} = rewrite_list(dm.attachments || [], dir)

      if changed > 0 do
        Repo.update_all(from(d in DirectMessage, where: d.id == ^dm.id), set: [attachments: updated])
      end

      count + changed
    end)
  end

  # Report copies: `messages` is a jsonb[] of messages, each with its `attachments` list.
  defp backfill_reports(dir) do
    from(r in Report, select: struct(r, [:id, :messages]))
    |> Repo.all()
    |> Enum.reduce(0, fn report, count ->
      {messages, changed} =
        Enum.map_reduce(report.messages || [], 0, fn
          %{"attachments" => atts} = m, acc when is_list(atts) ->
            {atts, n} = rewrite_list(atts, dir)
            {Map.put(m, "attachments", atts), acc + n}

          m, acc ->
            {m, acc}
        end)

      if changed > 0 do
        Repo.update_all(from(r in Report, where: r.id == ^report.id), set: [messages: messages])
      end

      count + changed
    end)
  end

  defp rewrite_list(list, dir) when is_list(list) do
    Enum.map_reduce(list, 0, fn
      %{"url" => url} = att, n when is_binary(url) ->
        case private_copy(url, dir) do
          nil -> {att, n}
          new -> {Map.put(att, "url", new), n + 1}
        end

      att, n ->
        {att, n}
    end)
  end

  defp rewrite_list(other, _dir), do: {other, 0}
end
