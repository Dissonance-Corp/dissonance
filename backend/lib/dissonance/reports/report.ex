defmodule Dissonance.Reports.Report do
  @moduledoc "A report of a direct message, with a copy of the conversation up to it (see `Dissonance.Reports`)."
  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  @max_reason 1000

  schema "reports" do
    field :message_id, :binary_id
    field :reason, :string
    field :messages, {:array, :map}, default: []
    field :status, :string, default: "open"
    field :resolved_at, :utc_datetime
    # Across instances (docs/federation.md section 11): where it came from, and where it went.
    field :source_domain, :string
    field :source_report_id, :binary_id
    field :passed_to, :string
    field :passed_at, :utc_datetime

    belongs_to :reporter, Dissonance.Accounts.User
    belongs_to :reported, Dissonance.Accounts.User
    belongs_to :conversation, Dissonance.DirectMessaging.Conversation
    belongs_to :resolved_by, Dissonance.Accounts.User

    timestamps(type: :utc_datetime_usec)
  end

  def max_reason, do: @max_reason

  @doc "A new report. Only server code builds one: nothing here comes straight from the request but the reason."
  def create_changeset(report, attrs) do
    report
    |> cast(attrs, [:reporter_id, :reported_id, :conversation_id, :message_id, :reason, :messages])
    |> validate_required([:reporter_id, :reported_id, :conversation_id, :message_id])
    |> validate_length(:reason, max: @max_reason)
    |> unique_constraint([:reporter_id, :message_id], name: :reports_open_per_message)
  end

  @doc """
  A report another instance's team passed on: about one of this instance's people, without
  who made it (that stays there) and without a conversation here.
  """
  def received_changeset(report, attrs) do
    report
    |> cast(attrs, [:reported_id, :message_id, :reason, :messages, :source_domain, :source_report_id])
    |> validate_required([:reported_id, :message_id, :source_domain, :source_report_id])
    |> validate_length(:reason, max: @max_reason)
    |> unique_constraint([:source_domain, :source_report_id], name: :reports_one_per_source)
  end

  def resolve_changeset(report, resolved_by_id) do
    change(report,
      status: "resolved",
      resolved_by_id: resolved_by_id,
      resolved_at: DateTime.utc_now() |> DateTime.truncate(:second)
    )
  end
end
