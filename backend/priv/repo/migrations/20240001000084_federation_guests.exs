defmodule Dissonance.Repo.Migrations.FederationGuests do
  use Ecto.Migration

  # Guests from other instances (docs/federation.md section 7, step 3).
  def change do
    # A guest is an account row whose home is another instance: (home_domain, home_user_id)
    # says who they are there. Local accounts have both null.
    alter table(:users) do
      add :home_domain, :string
      add :home_user_id, :string
      # The picture's address at home, to copy it again only when it changes.
      add :home_avatar_source, :string
    end

    create unique_index(:users, [:home_domain, :home_user_id], where: "home_domain IS NOT NULL")

    # A server's owner can keep people from other instances out.
    alter table(:servers) do
      add :allow_guests, :boolean, null: false, default: true
    end

    # Home side: the instances this instance gave each of its people an identity token for.
    # Their apps' list of connected instances, and where to send "end this person's
    # sessions".
    create table(:federation_guest_grants, primary_key: false) do
      add :user_id, references(:users, type: :binary_id, on_delete: :delete_all),
        null: false,
        primary_key: true

      add :domain, :string, null: false, primary_key: true
      add :last_issued_at, :utc_datetime, null: false
    end
  end
end
