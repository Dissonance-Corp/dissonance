defmodule Dissonance.Federation.Reports do
  @moduledoc """
  Passing a report on to another instance (docs/federation.md section 11). A report about
  someone of another instance (their card) goes to this instance's team, as any report. The
  team can pass it on to the team of the person's home (`pass_on/2`), which decides what to do
  with it; nothing here waits for an answer.

  **What goes:** the reason and the copy of the conversation (with the text the reporter's app
  gave for encrypted messages, marked as such), the reported person by their id at home, and
  each author by their id there when they are of that instance. **What stays:** who made the
  report, and the files (their links only open here).

  **What arrives** (`receive_report/2`, `POST /api/federation/v1/reports`) is a report like any
  other in the admin panel, about one of this instance's people, marked with the instance it
  came from, without a reporter or a conversation. The same report passed on twice is one;
  an instance passes on at most 20 an hour.
  """

  import Ecto.Query

  alias Dissonance.Repo
  alias Dissonance.Accounts.User
  alias Dissonance.Federation
  alias Dissonance.Federation.{Client, Peers}
  alias Dissonance.Reports.Report

  @max_messages 50
  @max_text 4000

  @doc """
  Where `report` can be passed on now (the home of the person it is about, an instance this
  one talks to), or nil.
  """
  def pass_on_to(%Report{source_domain: nil, passed_to: nil} = report) do
    case Repo.preload(report, :reported).reported do
      %User{home_domain: domain} when is_binary(domain) ->
        if Federation.enabled?() and Peers.allowed?(domain), do: domain

      _ ->
        nil
    end
  end

  def pass_on_to(_report), do: nil

  @doc """
  Passes `report` on to the home of the person it is about. `{:ok, report}` (marked as passed
  on), or `{:error, :not_possible | :unreachable}`.
  """
  def pass_on(%Report{} = report) do
    report = Repo.preload(report, :reported)

    if pass_on_to(report) do
      card = report.reported
      body = wire(report, card)

      case Client.request(card.home_domain, "POST", "/api/federation/v1/reports", body) do
        {:ok, status, _} when status in 200..299 ->
          report
          |> Ecto.Changeset.change(
            passed_to: card.home_domain,
            passed_at: DateTime.utc_now() |> DateTime.truncate(:second)
          )
          |> Repo.update()

        _ ->
          {:error, :unreachable}
      end
    else
      {:error, :not_possible}
    end
  end

  # The report as the other instance gets it: never who made it.
  defp wire(%Report{} = report, %User{} = card) do
    ids =
      for %{"authorId" => id} <- report.messages, {:ok, id} <- [Ecto.UUID.cast(id)], do: id

    authors = Repo.all(from u in User, where: u.id in ^ids) |> Map.new(&{&1.id, &1})

    %{
      "report" => report.id,
      "person" => card.home_user_id,
      "messageId" => report.message_id,
      "reason" => report.reason,
      "messages" =>
        Enum.map(report.messages, fn m ->
          author = authors[m["authorId"]]
          theirs? = author && author.home_domain == card.home_domain

          m
          |> Map.take(~w(id content deleted editedAt insertedAt encrypted provided))
          # Who wrote it, for that instance's own people; nobody else's id or name (the one
          # who reported would be one of them).
          |> Map.put("authorId", if(theirs?, do: author.home_user_id))
          |> Map.put("authorName", if(theirs?, do: m["authorName"]))
          |> Map.put("attachments", [])
        end)
    }
  end

  @doc false
  # POST /api/federation/v1/reports: `domain`'s team passed on a report about one of this
  # instance's people. `{:ok, report}` or `{:error, :not_found | :invalid | :rate_limited}`.
  def receive_report(domain, %{"report" => source_id, "person" => person} = body) do
    with {:ok, source_id} <- Ecto.UUID.cast(source_id),
         {:ok, person} <- Ecto.UUID.cast(person),
         %User{home_domain: nil} = user <- Repo.get(User, person),
         {:ok, message_id} <- Ecto.UUID.cast(body["messageId"]),
         :ok <- limited(Dissonance.RateLimit.check(:federation_reports, domain)) do
      %Report{}
      |> Report.received_changeset(%{
        reported_id: user.id,
        message_id: message_id,
        reason: text(body["reason"], Report.max_reason()),
        messages: messages(body["messages"], user),
        source_domain: domain,
        source_report_id: source_id
      })
      |> Repo.insert()
      |> case do
        {:ok, report} ->
          {:ok, report}

        # Passed on again: the one already here.
        {:error, %{errors: [{:source_domain, _} | _]}} ->
          {:ok, Repo.get_by!(Report, source_domain: domain, source_report_id: source_id)}

        {:error, _} ->
          {:error, :invalid}
      end
    else
      {:error, :rate_limited} = error -> error
      nil -> {:error, :not_found}
      _ -> {:error, :invalid}
    end
  end

  def receive_report(_domain, _body), do: {:error, :invalid}

  defp limited(:ok), do: :ok
  defp limited({:error, _}), do: {:error, :rate_limited}

  # The copy, as plain maps of known keys and sizes. An author named by their id here is this
  # instance's person.
  defp messages(list, %User{} = reported) when is_list(list) do
    list
    |> Enum.take(@max_messages)
    |> Enum.filter(&is_map/1)
    |> Enum.map(fn m ->
      %{
        "id" => text(m["id"], 64),
        "authorId" => if(m["authorId"] == reported.id, do: reported.id),
        "authorName" => text(m["authorName"], 100),
        "content" => text(m["content"], @max_text),
        "attachments" => [],
        "deleted" => m["deleted"] == true,
        "editedAt" => text(m["editedAt"], 40),
        "insertedAt" => text(m["insertedAt"], 40),
        "encrypted" => m["encrypted"] == true,
        "provided" => m["provided"] == true
      }
    end)
  end

  defp messages(_list, _reported), do: []

  defp text(value, max) when is_binary(value), do: String.slice(value, 0, max)
  defp text(_value, _max), do: nil
end
