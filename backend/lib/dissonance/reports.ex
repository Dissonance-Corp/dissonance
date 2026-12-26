defmodule Dissonance.Reports do
  @moduledoc """
  Reports of direct messages.

  Nobody on the Dissonance team reads DMs. Someone who received a message can report it:
  the report keeps a copy of that message and of the ones before it in the conversation
  (`@context` of them), taken at that moment, so deleting or editing them later changes
  nothing. The team sees the copy in the admin panel; opening and resolving a report go to
  the admin log (the admin controller records them).

  An end-to-end encrypted message has no text here. For those, the reporter's app sends the
  text it decrypted (`texts`, docs/e2ee.md section 9): the copy keeps it marked `provided`, said
  by the reporter, not by the server. An encrypted message without it stays `encrypted` and
  empty.
  """

  import Ecto.Query, warn: false

  alias Dissonance.Repo
  alias Dissonance.Accounts.User
  alias Dissonance.DirectMessaging
  alias Dissonance.DirectMessaging.DirectMessage
  alias Dissonance.Reports.Report

  # How many messages the copy keeps: the reported one and the ones just before it.
  @context 50
  # The longest text the reporter's app may give for one encrypted message.
  @max_text 4000

  @doc """
  `reporter` reports the message `message_id` of the conversation `conversation_id`.

  `{:error, :not_found}` when they aren't in the conversation or the message isn't in it,
  `{:error, :own_message}` for their own message. Reporting a message they already reported
  (still open) returns that report. `texts`: `[%{"id", "content"}]`, what the reporter's app
  read of the encrypted messages of the copy.
  """
  def report_dm(%User{id: reporter_id}, conversation_id, message_id, reason, texts \\ []) do
    with {:ok, conversation_id} <- Ecto.UUID.cast(conversation_id),
         {:ok, message_id} <- Ecto.UUID.cast(message_id),
         true <- DirectMessaging.member?(conversation_id, reporter_id),
         %DirectMessage{conversation_id: ^conversation_id} = message <- Repo.get(DirectMessage, message_id) do
      cond do
        message.author_id == reporter_id ->
          {:error, :own_message}

        report = open_report(reporter_id, message.id) ->
          {:ok, report}

        true ->
          %Report{}
          |> Report.create_changeset(%{
            reporter_id: reporter_id,
            reported_id: message.author_id,
            conversation_id: conversation_id,
            message_id: message.id,
            reason: clean_reason(reason),
            messages: copy_before(message, provided(texts))
          })
          |> Repo.insert()
          |> case do
            {:ok, report} -> {:ok, report}
            # Two reports at the same time: the other one won.
            {:error, %{errors: [{:reporter_id, _} | _]}} -> {:ok, open_report(reporter_id, message.id)}
            {:error, _} = error -> error
          end
      end
    else
      _ -> {:error, :not_found}
    end
  end

  defp open_report(reporter_id, message_id) do
    Repo.one(from r in Report, where: r.reporter_id == ^reporter_id and r.message_id == ^message_id and r.status == "open")
  end

  defp clean_reason(reason) when is_binary(reason) do
    case String.trim(reason) do
      "" -> nil
      text -> String.slice(text, 0, Report.max_reason())
    end
  end

  defp clean_reason(_), do: nil

  # `%{message id => text}` from what the reporter's app sent: at most one per message of the
  # copy, each cut to `@max_text`. Anything else is left out.
  defp provided(texts) when is_list(texts) do
    for %{"id" => id, "content" => content} <- Enum.take(texts, @context),
        is_binary(id) and is_binary(content) and content != "",
        into: %{},
        do: {id, String.slice(content, 0, @max_text)}
  end

  defp provided(_), do: %{}

  # The reported message and the ones before it, oldest first, as plain maps, at most
  # `@context`. Times have whole seconds, so others sent in the same second come along.
  defp copy_before(%DirectMessage{} = message, provided) do
    Repo.all(
      from m in DirectMessage,
        where: m.conversation_id == ^message.conversation_id and m.inserted_at <= ^message.inserted_at,
        order_by: [desc: m.inserted_at, desc: m.id],
        limit: @context,
        preload: [:author]
    )
    |> Enum.reverse()
    |> Enum.map(fn m ->
      %{
        "id" => m.id,
        "authorId" => m.author_id,
        "authorName" => m.author && m.author.display_name,
        "content" => if(m.encrypted, do: provided[m.id], else: m.content),
        # Encrypted: the text, if any, is the reporter's app's word for it.
        "encrypted" => m.encrypted == true,
        "provided" => m.encrypted == true and Map.has_key?(provided, m.id),
        "attachments" => Enum.map(m.attachments || [], &DirectMessage.clean_attachment/1),
        "deleted" => m.deleted,
        "editedAt" => m.edited_at,
        "insertedAt" => m.inserted_at
      }
    end)
  end

  @doc "Reports, newest first (`status`: \"open\", \"resolved\" or nil for all), at most 200."
  def list_reports(status \\ nil) do
    base =
      from r in Report,
        order_by: [desc: r.inserted_at],
        limit: 200,
        preload: [:reporter, :reported, :resolved_by]

    query = if status in ["open", "resolved"], do: from(r in base, where: r.status == ^status), else: base
    Repo.all(query)
  end

  @doc "A report by id, with the people in it (nil when it doesn't exist)."
  def get_report(id) do
    case Ecto.UUID.cast(id) do
      {:ok, id} -> Report |> Repo.get(id) |> Repo.preload([:reporter, :reported, :resolved_by])
      :error -> nil
    end
  end

  @doc "Marks the report resolved by `admin`. Already resolved: unchanged."
  def resolve(%Report{status: "resolved"} = report, _admin), do: {:ok, report}

  def resolve(%Report{} = report, %User{id: admin_id}) do
    report
    |> Report.resolve_changeset(admin_id)
    |> Repo.update()
    |> case do
      {:ok, report} -> {:ok, Repo.preload(report, [:reporter, :reported, :resolved_by], force: true)}
      error -> error
    end
  end
end
