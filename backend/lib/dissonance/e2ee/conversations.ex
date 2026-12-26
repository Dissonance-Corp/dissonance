defmodule Dissonance.E2ee.Conversations do
  @moduledoc """
  Encrypted conversations (docs/e2ee.md §4): the server stores ciphertext and puts
  everything a conversation receives in **one sequence**.

  An encrypted conversation is one MLS group. Its devices read the sequence in order, so
  the server keeps two rules, and nothing else about MLS:

    * a message, edit or proposal is accepted only if it was made in the group's current
      epoch (after a commit, nobody could read what was encrypted before it);
    * one commit per epoch: the first is accepted and starts the next epoch, the others
      are told to catch up.

  The bytes are opaque. The epoch is the one the app declares: an app that lies about it
  can only break a conversation it is in, and for that there is the reset (`enable/3` on
  a conversation already encrypted starts a new group).
  """

  import Ecto.Query, warn: false

  alias Dissonance.Accounts.User
  alias Dissonance.DirectMessaging
  alias Dissonance.DirectMessaging.{Conversation, ConversationMember, DirectMessage}
  alias Dissonance.E2ee
  alias Dissonance.E2ee.{Device, Event, Welcome}
  alias Dissonance.Repo

  @protocol "mls1"

  # Largest sizes accepted, in bytes. A message's content is at most 64 KiB before
  # encryption (the apps' envelope); the rest was measured with 20 devices and left room.
  @max_bytes %{
    "message" => 72 * 1024,
    "edit" => 72 * 1024,
    "commit" => 128 * 1024,
    "proposal" => 16 * 1024
  }
  @max_group_info 128 * 1024
  @max_welcome 256 * 1024

  # What apps from before encryption show in place of a message they cannot read.
  @placeholder "Mensagem criptografada. Atualize o Dissonance para ler."

  def protocol, do: @protocol
  def placeholder, do: @placeholder

  @doc "The id of the conversation's MLS group: a reset starts another one."
  def group_id(%Conversation{id: id, e2ee_generation: generation}), do: "#{id}:#{generation}"

  @doc "Whether the conversation is encrypted."
  def encrypted?(conversation_id) do
    match?({:ok, _}, Ecto.UUID.cast(conversation_id)) and
      Repo.exists?(from c in Conversation, where: c.id == ^conversation_id and not is_nil(c.e2ee))
  end

  @doc """
  Whether plain text is refused in the conversation: it is encrypted, or it spans instances
  (encrypted from its first message, docs/federation.md 9.1).
  """
  def plain_text_refused?(conversation_id),
    do: encrypted?(conversation_id) or Dissonance.Federation.Direct.federated?(conversation_id)

  @doc "The conversation's encryption as its members read it, or nil when it has none."
  def state(conversation_id) do
    case Repo.get(Conversation, conversation_id) do
      %Conversation{e2ee: protocol} = c when is_binary(protocol) -> state_view(c)
      _ -> nil
    end
  end

  def state_view(%Conversation{} = c) do
    %{
      protocol: c.e2ee,
      generation: c.e2ee_generation,
      group: group_id(c),
      epoch: c.e2ee_epoch,
      seq: c.e2ee_seq,
      since: c.e2ee_since,
      groupInfo: c.e2ee_group_info && Base.encode64(c.e2ee_group_info)
    }
  end

  @doc "What a conversation's summary says about its encryption (no moving parts)."
  def summary(%Conversation{e2ee: nil}), do: nil

  def summary(%Conversation{} = c),
    do: %{
      protocol: c.e2ee,
      generation: c.e2ee_generation,
      group: group_id(c),
      since: c.e2ee_since
    }

  # ---------------------------------------------------------------------------
  # Turning encryption on, and resetting it
  # ---------------------------------------------------------------------------

  @doc """
  Turns encryption on: `device`'s app created the group and added the other devices.

  `attrs`: `generation` (0 the first time; the current one + 1 to reset), `epoch` (the
  group's epoch after adding them), `group_info`, `welcome` and `devices` (who the welcome
  is for).

    * `{:ok, %{conversation: c, welcomes: [{welcome, device}]}}`
    * `{:error, {:conflict, state}}`: someone else did it first (`state` is nil when the
      conversation is not encrypted and the generation asked for is not 0)
    * `{:error, {:members_without_devices, user_ids}}`: these people have no app that
      can read encrypted messages, and would be locked out
    * `{:error, :unknown_devices}`: a device that is not of this conversation's people
    * `{:error, :invalid}`
  """
  def enable(conversation_id, %Device{} = device, attrs) do
    with {:ok, generation} <- non_negative(attrs[:generation]),
         {:ok, epoch} when epoch >= 1 <- non_negative(attrs[:epoch]),
         :ok <- within(attrs[:group_info], @max_group_info),
         :ok <- within(attrs[:welcome], @max_welcome),
         targets when is_list(targets) and targets != [] <- attrs[:devices] do
      Repo.transaction(fn ->
        conversation =
          Repo.one!(from c in Conversation, where: c.id == ^conversation_id, lock: "FOR UPDATE")

        expected =
          if conversation.e2ee,
            do: conversation.e2ee_generation + 1,
            else: conversation.e2ee_generation

        devices = E2ee.conversation_devices(conversation_id)
        without = members_without_devices(conversation_id, devices)

        cond do
          generation != expected ->
            Repo.rollback({:conflict, conversation.e2ee && state_view(conversation)})

          without != [] ->
            Repo.rollback({:members_without_devices, without})

          true ->
            :ok
        end

        targets = pick_devices(devices, targets) || Repo.rollback(:unknown_devices)
        now = DateTime.utc_now() |> DateTime.truncate(:second)

        conversation =
          conversation
          |> Ecto.Changeset.change(
            e2ee: @protocol,
            e2ee_generation: generation,
            e2ee_epoch: epoch,
            e2ee_group_info: attrs[:group_info],
            e2ee_since: conversation.e2ee_since || now
          )
          |> Repo.update!()

        # Welcomes of the group that is being replaced are for nothing now.
        Repo.delete_all(from w in Welcome, where: w.conversation_id == ^conversation_id)
        welcomes = insert_welcomes(conversation, targets -- [device], attrs[:welcome])
        %{conversation: conversation, welcomes: welcomes}
      end)
    else
      _ -> {:error, :invalid}
    end
  end

  defp members_without_devices(conversation_id, devices) do
    with_device = MapSet.new(devices, & &1.user_id)

    from(m in ConversationMember, where: m.conversation_id == ^conversation_id, select: m.user_id)
    |> Repo.all()
    |> Enum.reject(&MapSet.member?(with_device, &1))
  end

  # The devices with these ids, or nil if one of them is not a device of the conversation.
  defp pick_devices(devices, ids) do
    by_id = Map.new(devices, &{&1.id, &1})
    ids = Enum.uniq(ids)
    if Enum.all?(ids, &Map.has_key?(by_id, &1)), do: Enum.map(ids, &by_id[&1])
  end

  defp insert_welcomes(_conversation, [], _data), do: []

  defp insert_welcomes(%Conversation{} = c, devices, data) do
    Enum.map(devices, fn device ->
      welcome =
        Repo.insert!(%Welcome{
          conversation_id: c.id,
          device_id: device.id,
          generation: c.e2ee_generation,
          seq: c.e2ee_seq,
          data: data
        })

      {welcome, device}
    end)
  end

  # ---------------------------------------------------------------------------
  # The sequence
  # ---------------------------------------------------------------------------

  @doc """
  Adds to the conversation's sequence what `device` (of `user`) sends.

  `kind` and what `attrs` holds besides `generation`, `epoch` and `data`:

    * `"message"`: optionally `reply_to_id`, and `attachments`: the paths of the uploads
      it holds (`Dissonance.E2ee.Attachments`). Creates the message it carries.
    * `"edit"`: `message_id`, a message of the sender's.
    * `"proposal"`: a request to leave.
    * `"commit"`: `group_info` (of the epoch it starts), and when it adds devices,
      `welcome` and `devices`.

  Answers:

    * `{:ok, %{event: event, welcomes: [{welcome, device}]}}` (the event with its message
      loaded)
    * `{:error, {:wrong_epoch, state}}`: not made in the current epoch (or another commit
      won it), or for a group that was reset. The app catches up and tries again.
    * `{:error, :not_encrypted | :not_found | :not_author | :unknown_devices | :invalid}`,
      or a changeset (a reply to a message of another conversation)
  """
  def append(conversation_id, %User{} = user, %Device{} = device, kind, attrs) do
    with true <- Map.has_key?(@max_bytes, kind),
         {:ok, generation} <- non_negative(attrs[:generation]),
         {:ok, epoch} <- non_negative(attrs[:epoch]),
         :ok <- within(attrs[:data], @max_bytes[kind]),
         :ok <- valid_commit_parts(kind, attrs),
         {:ok, files} <- files(kind, attrs[:attachments]) do
      Repo.transaction(fn ->
        message =
          if kind == "edit", do: editable_message(conversation_id, user, attrs[:message_id])

        targets = commit_targets(conversation_id, kind, attrs)

        conversation =
          bump(conversation_id, kind, generation, epoch, attrs) ||
            Repo.rollback(not_current(conversation_id))

        message =
          case kind do
            "message" -> create_message(conversation_id, user, attrs[:reply_to_id], files)
            "edit" -> mark_edited(message)
            _ -> nil
          end

        event =
          Repo.insert!(%Event{
            conversation_id: conversation_id,
            generation: generation,
            seq: conversation.e2ee_seq,
            kind: kind,
            epoch: epoch,
            data: attrs[:data],
            sender_id: user.id,
            sender_device_id: device.id,
            message_id: message && message.id
          })

        %{
          event: %{event | message: message},
          welcomes: insert_welcomes(conversation, targets, attrs[:welcome])
        }
      end)
      # After the commit: a message rolled back keeps its uploads for the next try.
      |> tap(fn
        {:ok, _} -> Dissonance.PrivateAttachments.drop_originals(files)
        _ -> :ok
      end)
    else
      _ -> {:error, :invalid}
    end
  end

  # A commit carries the group information of the epoch it starts; a welcome and who it
  # is for go together or not at all.
  defp valid_commit_parts("commit", attrs) do
    devices = attrs[:devices] || []

    cond do
      within(attrs[:group_info], @max_group_info) != :ok -> :error
      not (is_list(devices) and Enum.all?(devices, &is_binary/1)) -> :error
      devices == [] and is_nil(attrs[:welcome]) -> :ok
      devices != [] -> within(attrs[:welcome], @max_welcome)
      true -> :error
    end
  end

  defp valid_commit_parts(_kind, _attrs), do: :ok

  # Only a message holds files. An edit changes the text; the rest is about the group.
  defp files(_kind, none) when none in [nil, []], do: {:ok, []}
  defp files("message", paths), do: Dissonance.E2ee.Attachments.from_paths(paths)
  defp files(_kind, _paths), do: :error

  defp commit_targets(conversation_id, "commit", %{devices: [_ | _] = ids}) do
    conversation_id |> E2ee.conversation_devices() |> pick_devices(ids) ||
      Repo.rollback(:unknown_devices)
  end

  defp commit_targets(_conversation_id, _kind, _attrs), do: []

  # Takes the next number of the sequence, if what is being sent was made in the group's
  # current generation and epoch. A commit also starts the next epoch. One statement: of
  # two sent at the same moment the second waits for the first, and then sees its result.
  defp bump(conversation_id, kind, generation, epoch, attrs) do
    current =
      from c in Conversation,
        where:
          c.id == ^conversation_id and c.e2ee == ^@protocol and c.e2ee_generation == ^generation and
            c.e2ee_epoch == ^epoch,
        select: c

    updates =
      if kind == "commit",
        do: [inc: [e2ee_seq: 1, e2ee_epoch: 1], set: [e2ee_group_info: attrs[:group_info]]],
        else: [inc: [e2ee_seq: 1]]

    case Repo.update_all(current, updates) do
      {1, [conversation]} -> conversation
      _ -> nil
    end
  end

  defp not_current(conversation_id) do
    case state(conversation_id) do
      nil -> :not_encrypted
      state -> {:wrong_epoch, state}
    end
  end

  defp editable_message(conversation_id, %User{id: user_id}, message_id) do
    with {:ok, id} <- Ecto.UUID.cast(message_id),
         %DirectMessage{
           conversation_id: ^conversation_id,
           encrypted: true,
           deleted: false,
           kind: "default"
         } = message <-
           Repo.get(DirectMessage, id) do
      if message.author_id == user_id, do: message, else: Repo.rollback(:not_author)
    else
      _ -> Repo.rollback(:not_found)
    end
  end

  defp create_message(conversation_id, user, reply_to_id, files) do
    case DirectMessaging.create_encrypted_message(conversation_id, user, reply_to_id, files) do
      {:ok, message} -> message
      {:error, changeset} -> Repo.rollback(changeset)
    end
  end

  defp mark_edited(%DirectMessage{} = message) do
    message
    |> Ecto.Changeset.change(edited_at: DateTime.utc_now() |> DateTime.truncate(:second))
    |> Repo.update!()
    |> Repo.preload(:author)
  end

  @doc """
  The conversation's sequence after number `after_seq`, in order, at most `limit` items of
  the current group. `%{events: [...], has_more: boolean, state: state}`; nil when the
  conversation is not encrypted.
  """
  def list_events(conversation_id, after_seq, limit) do
    with %Conversation{e2ee: protocol} = c when is_binary(protocol) <-
           Repo.get(Conversation, conversation_id) do
      events =
        Repo.all(
          from e in Event,
            where:
              e.conversation_id == ^c.id and e.generation == ^c.e2ee_generation and
                e.seq > ^after_seq,
            order_by: [asc: e.seq],
            limit: ^(limit + 1),
            preload: [
              message: [author: ^from(u in User, select: [:id, :display_name, :avatar_url])]
            ]
        )

      %{events: Enum.take(events, limit), has_more: length(events) > limit, state: state_view(c)}
    else
      _ -> nil
    end
  end

  @doc "A message was deleted: the ciphertext of it and of its edits goes too."
  def blank_message(message_id) do
    Repo.update_all(from(e in Event, where: e.message_id == ^message_id), set: [data: nil])
    :ok
  end

  # ---------------------------------------------------------------------------
  # Welcomes
  # ---------------------------------------------------------------------------

  @doc """
  The welcomes waiting for a device, oldest first: only of conversations its person is
  still in, and of their current group.
  """
  def list_welcomes(%Device{id: device_id, user_id: user_id}) do
    Repo.all(
      from w in Welcome,
        join: c in Conversation,
        on:
          c.id == w.conversation_id and c.e2ee_generation == w.generation and not is_nil(c.e2ee),
        join: m in ConversationMember,
        on: m.conversation_id == c.id and m.user_id == ^user_id,
        where: w.device_id == ^device_id,
        order_by: [asc: w.inserted_at, asc: w.id]
    )
  end

  @doc "The device has this welcome: the server drops it."
  def delete_welcome(%Device{id: device_id}, welcome_id) do
    with {:ok, id} <- Ecto.UUID.cast(welcome_id) do
      Repo.delete_all(from w in Welcome, where: w.id == ^id and w.device_id == ^device_id)
    end

    :ok
  end

  # ---------------------------------------------------------------------------

  defp non_negative(n) when is_integer(n) and n >= 0, do: {:ok, n}
  defp non_negative(_), do: :error

  defp within(data, max) when is_binary(data) and byte_size(data) >= 1 and byte_size(data) <= max,
    do: :ok

  defp within(_data, _max), do: :error
end
