defmodule Dissonance.AutoMod do
  @moduledoc """
  Assisted moderation: messages that look wrong are put in front of the server's moderators,
  who decide. Nothing is ever deleted or punished here by itself.

  Off until the server's owner turns it on (`servers.automod_enabled`; members see that it
  is on). Then every new or edited message in the server's channels, after it is saved and
  without delaying it, goes through:

  1. the rules (`AutoMod.Rules`, local and free): the owner's banned words, scam links, the
     same message over and over, mass mentions. A hit is flagged.
  2. Claude (`AutoMod.Classifier`), only for a message the rules found suspect (insults,
     threats, slurs...), read with the few messages before it. Needs `ANTHROPIC_API_KEY`;
     at most `@ai_per_hour` messages per server an hour.

  Members who can moderate (the owner, "Gerenciar membros", "Apagar mensagens") are not
  checked. A flag keeps a copy of the message and of the ones before it (`AutoMod.Flag`).
  Moderators are told the count of open flags on `user:<id>` (`automod_flags`).
  """

  import Ecto.Query, warn: false
  import Bitwise

  alias Dissonance.Repo
  alias Dissonance.AutoMod.{Classifier, Flag, Rules}
  alias Dissonance.Channels.Channel
  alias Dissonance.Messaging.Message
  alias Dissonance.Servers
  alias Dissonance.Servers.{Permissions, Server, ServerMember}

  # Messages of the channel shown to Claude (and kept with a flag) before the one judged.
  @context 6

  def reviewer_permissions, do: Permissions.manage_members() ||| Permissions.delete_messages()

  # ---------------------------------------------------------------------------
  # Settings
  # ---------------------------------------------------------------------------

  def settings(%Server{} = server) do
    %{
      enabled: server.automod_enabled,
      words: server.automod_words || [],
      ai_available: Classifier.available?(),
      open: open_count(server.id)
    }
  end

  def update_settings(%Server{} = server, attrs) do
    with {:ok, server} <- server |> Server.automod_changeset(attrs) |> Repo.update() do
      # The members' clients show it is on.
      Dissonance.ServerEvents.server_changed(server.id)
      {:ok, server}
    end
  end

  # ---------------------------------------------------------------------------
  # Checking messages
  # ---------------------------------------------------------------------------

  @doc """
  After a message in a server channel is saved (or edited): checks it in the background
  when the server has assisted moderation on. Returns `:ok` at once.
  """
  def schedule(%Message{kind: "user", content: content, channel_id: channel_id} = msg)
      when is_binary(content) and content != "" do
    if server_on?(channel_id) do
      Task.Supervisor.start_child(Dissonance.TaskSupervisor, fn -> check_message(msg.id) end)
    end

    :ok
  end

  def schedule(_), do: :ok

  defp server_on?(channel_id) do
    Repo.exists?(
      from c in Channel,
        join: s in Server,
        on: s.id == c.server_id,
        where: c.id == ^channel_id and s.automod_enabled
    )
  end

  @doc """
  The check itself (`schedule/1` runs it in the background; tests call it directly).
  `{:ok, %Flag{}}` when it flagged the message, `:ok` otherwise.
  """
  def check_message(message_id) do
    with %Message{deleted: false} = msg <- Repo.get(Message, message_id) |> Repo.preload([:author]),
         %Channel{server_id: server_id} = channel when not is_nil(server_id) <- Repo.get(Channel, msg.channel_id),
         %Server{automod_enabled: true} = server <- Repo.get(Server, server_id),
         false <- moderator?(server, msg.author_id),
         false <- Repo.exists?(from f in Flag, where: f.message_id == ^msg.id) do
      rules = Rules.check(msg.content, words: server.automod_words || [], recent: recent(msg, server.id))

      cond do
        rules.flags != [] ->
          flag(msg, channel, %{
            categories: Enum.map(rules.flags, &elem(&1, 0)),
            severity: rules.flags |> Enum.map(&elem(&1, 1)) |> worst(),
            reason: nil,
            source: "rules"
          })

        rules.suspect and Classifier.available?() and ai_allowed?(server.id) ->
          context = context(msg)
          message = %{author: author_name(msg), content: msg.content}

          case Classifier.classify(message, Enum.map(context, &%{author: &1["author"], content: &1["content"]})) do
            {:ok, %{flag: true} = verdict} ->
              flag(msg, channel, %{
                categories: if(verdict.categories == [], do: ["other"], else: verdict.categories),
                severity: verdict.severity,
                reason: verdict.reason,
                source: "ai"
              }, context)

            {:ok, :refused} ->
              flag(msg, channel, %{categories: ["unclassified"], severity: "medium", reason: nil, source: "ai"}, context)

            _ ->
              :ok
          end

        true ->
          :ok
      end
    else
      _ -> :ok
    end
  end

  defp moderator?(%Server{owner_id: owner_id}, owner_id), do: true
  defp moderator?(_server, nil), do: false

  defp moderator?(%Server{id: server_id}, user_id) do
    case Repo.get_by(ServerMember, server_id: server_id, user_id: user_id) do
      nil -> false
      member -> band(Servers.member_permissions(member), reviewer_permissions()) != 0
    end
  end

  # The author's other messages in this server in the last minute, newest first.
  defp recent(%Message{} = msg, server_id) do
    since = DateTime.add(msg.inserted_at |> to_datetime(), -60, :second)

    Repo.all(
      from m in Message,
        join: c in Channel,
        on: c.id == m.channel_id,
        where:
          c.server_id == ^server_id and m.author_id == ^msg.author_id and m.id != ^msg.id and
            m.inserted_at >= ^since and not m.deleted,
        order_by: [desc: m.inserted_at],
        limit: 10,
        select: m.content
    )
    |> Enum.reject(&is_nil/1)
  end

  # The messages before it in the channel, oldest first, as kept with a flag.
  defp context(%Message{} = msg) do
    Repo.all(
      from m in Message,
        where: m.channel_id == ^msg.channel_id and m.inserted_at <= ^msg.inserted_at and m.id != ^msg.id and not m.deleted,
        order_by: [desc: m.inserted_at],
        limit: @context,
        preload: [:author]
    )
    |> Enum.reverse()
    |> Enum.map(&%{"author" => author_name(&1), "content" => &1.content || ""})
  end

  defp author_name(%Message{author: %{display_name: name}}) when is_binary(name), do: name
  defp author_name(_), do: "?"

  defp to_datetime(%NaiveDateTime{} = t), do: DateTime.from_naive!(t, "Etc/UTC")
  defp to_datetime(%DateTime{} = t), do: t

  defp worst(severities) do
    Enum.max_by(severities, &Enum.find_index(Flag.severities(), fn s -> s == &1 end))
  end

  defp ai_allowed?(server_id), do: Dissonance.RateLimit.check(:automod_ai, server_id) == :ok

  defp flag(msg, channel, verdict, context \\ nil) do
    attrs =
      Map.merge(verdict, %{
        server_id: channel.server_id,
        channel_id: channel.id,
        message_id: msg.id,
        author_id: msg.author_id,
        content: msg.content,
        context: context || context(msg)
      })

    case %Flag{} |> Flag.create_changeset(attrs) |> Repo.insert(on_conflict: :nothing, conflict_target: :message_id) do
      {:ok, %Flag{id: id} = flag} when not is_nil(id) ->
        notify(channel.server_id)
        {:ok, flag}

      _ ->
        :ok
    end
  end

  # ---------------------------------------------------------------------------
  # Review
  # ---------------------------------------------------------------------------

  def open_count(server_id) do
    Repo.aggregate(from(f in Flag, where: f.server_id == ^server_id and f.status == "open"), :count)
  end

  @doc "Open flags, newest first (`\"open\"`), or the last reviewed ones (`\"closed\"`)."
  def list_flags(server_id, status \\ "open") do
    query =
      if status == "closed",
        do: from(f in Flag, where: f.server_id == ^server_id and f.status != "open", order_by: [desc: f.reviewed_at], limit: 50),
        else: from(f in Flag, where: f.server_id == ^server_id and f.status == "open", order_by: [desc: f.inserted_at], limit: 100)

    query |> Repo.all() |> Repo.preload([:author, :channel, :reviewed_by])
  end

  def get_flag(server_id, id) do
    with {:ok, id} <- Ecto.UUID.cast(id),
         %Flag{} = flag <- Repo.get_by(Flag, id: id, server_id: server_id) do
      Repo.preload(flag, [:author, :channel, :reviewed_by])
    else
      _ -> nil
    end
  end

  @doc """
  A moderator's decision. `"delete"` also deletes the message (if it is still there);
  `"timeout"`, `"kick"` and `"ban"` are done by the app through their own routes, which keep
  their rank rules, and only recorded here; `"dismiss"` leaves it be.
  """
  def resolve(%Flag{status: "open"} = flag, action, reviewer_id) when is_binary(action) do
    if action in Flag.actions() do
      if action == "delete", do: delete_message(flag)

      with {:ok, flag} <- flag |> Flag.resolve_changeset(action, reviewer_id) |> Repo.update() do
        notify(flag.server_id)
        {:ok, Repo.preload(flag, [:author, :channel, :reviewed_by], force: true)}
      end
    else
      {:error, :invalid_action}
    end
  end

  def resolve(%Flag{}, _action, _reviewer_id), do: {:error, :already_reviewed}

  defp delete_message(%Flag{message_id: nil}), do: :ok

  defp delete_message(%Flag{message_id: id, channel_id: channel_id}) do
    case Repo.get(Message, id) do
      %Message{deleted: false} = msg ->
        {:ok, _} = Dissonance.Messaging.soft_delete_message(msg)
        DissonanceWeb.Endpoint.broadcast("channel:#{channel_id}", "message_deleted", %{id: id})

      _ ->
        :ok
    end
  end

  # The server's moderators hear how many flags are open.
  defp notify(server_id) do
    open = open_count(server_id)

    for user_id <- reviewers(server_id) do
      DissonanceWeb.Endpoint.broadcast("user:#{user_id}", "automod_flags", %{serverId: server_id, open: open})
    end

    :ok
  end

  defp reviewers(server_id) do
    Repo.all(from m in ServerMember, where: m.server_id == ^server_id)
    |> Enum.filter(&(band(Servers.member_permissions(&1), reviewer_permissions()) != 0))
    |> Enum.map(& &1.user_id)
  end
end
