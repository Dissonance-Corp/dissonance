defmodule Dissonance.Mail.Delivery do
  @moduledoc """
  A message the provider accepted, and how far it got (see the migration). `status`
  follows the provider's webhooks; `status_rank` keeps it from going backwards when
  events arrive out of order.
  """
  use Ecto.Schema

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "mail_deliveries" do
    field :provider_id, :string
    field :kind, :string
    field :status, :string, default: "accepted"
    field :status_rank, :integer, default: 0
    field :detail, :string

    belongs_to :user, Dissonance.Accounts.User

    timestamps(type: :utc_datetime)
  end
end
