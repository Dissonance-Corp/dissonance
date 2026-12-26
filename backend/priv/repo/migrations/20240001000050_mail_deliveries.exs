defmodule Dissonance.Repo.Migrations.MailDeliveries do
  use Ecto.Migration

  # One row per message the e-mail provider ACCEPTED (its id is `provider_id`). The
  # provider's webhooks then move `status` forward: accepted -> sent -> delivered, or
  # delayed / bounced / complained / failed. "accepted" only means the provider took
  # the message, never that it reached an inbox.
  #
  # The recipient address is deliberately NOT stored: it is not needed to follow a
  # delivery, and `user_id` is enough to find who it was for.
  def change do
    create table(:mail_deliveries, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :provider_id, :string, null: false
      add :kind, :string, null: false
      add :user_id, references(:users, type: :binary_id, on_delete: :nilify_all)
      add :status, :string, null: false, default: "accepted"
      # Lets a late "sent" event never undo a "delivered" one (see Dissonance.Mail.Webhook).
      add :status_rank, :integer, null: false, default: 0
      add :detail, :string

      timestamps(type: :utc_datetime)
    end

    create unique_index(:mail_deliveries, [:provider_id])
    create index(:mail_deliveries, [:user_id])
  end
end
