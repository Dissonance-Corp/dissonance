defmodule Dissonance.Repo.Migrations.CreateFederation do
  use Ecto.Migration

  # Federation between instances (docs/federation.md, step 2: the base).
  def change do
    # This instance's signing keys (Ed25519). The private half is encrypted with
    # DATA_ENCRYPTION_KEY (Dissonance.DataEncryption). One is current; a replaced one stays
    # listed for a while, retired, so requests signed just before the change still verify.
    create table(:federation_keys, primary_key: false) do
      add :id, :binary_id, primary_key: true
      # Short id other instances name it by (`keyid`): from the public key's hash.
      add :key_id, :string, null: false
      add :public_key, :binary, null: false
      add :private_key, :binary, null: false
      # The previous key's signature over this one, so peers accept the change.
      add :signed_by, :string
      add :signature, :binary
      add :retired_at, :utc_datetime

      timestamps()
    end

    create unique_index(:federation_keys, [:key_id])

    # Other instances this one knows: those the team added, blocked or paused, and (in
    # `open` mode) those that came by themselves.
    create table(:federation_peers, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :domain, :string, null: false
      # "allowed" (added by the team), "seen" (came in `open` mode), "blocked", "paused".
      add :status, :string, null: false
      # Why it is paused: "key_changed" or "unreachable" (nil when the team paused it).
      add :paused_reason, :string
      # Fingerprint the team pasted when adding it: the first key must match.
      add :pinned_fingerprint, :string
      # The keys remembered from its card: [%{"id", "publicKey"}].
      add :keys, {:array, :map}, null: false, default: []
      # Last card read, as it came (name, versions, what it accepts).
      add :card, :map
      add :card_fetched_at, :utc_datetime
      add :last_seen_at, :utc_datetime
      add :last_error, :string
      add :unreachable_since, :utc_datetime
      add :added_by_id, references(:users, type: :binary_id, on_delete: :nilify_all)

      timestamps()
    end

    create unique_index(:federation_peers, [:domain])

    # What must reach another instance, delivered in order per peer with retries.
    create table(:federation_outbox, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :domain, :string, null: false
      add :kind, :string, null: false
      add :body, :map, null: false, default: %{}
      # "pending", then deleted when delivered; "rejected" (the peer refused it) or
      # "expired" (seven days without delivery) are kept for the team to see.
      add :status, :string, null: false, default: "pending"
      add :attempts, :integer, null: false, default: 0
      add :next_attempt_at, :utc_datetime_usec, null: false
      add :last_error, :string

      timestamps(type: :utc_datetime_usec)
    end

    create index(:federation_outbox, [:domain, :status, :inserted_at])
    create index(:federation_outbox, [:status, :next_attempt_at])

    # Items already received from each peer, so a repeated delivery changes nothing.
    create table(:federation_inbox_seen, primary_key: false) do
      add :domain, :string, null: false, primary_key: true
      add :item_id, :string, null: false, primary_key: true
      add :inserted_at, :utc_datetime, null: false
    end

    create index(:federation_inbox_seen, [:inserted_at])

    # Random numbers of signed requests already seen (five minutes): a copied request
    # cannot be sent again.
    create table(:federation_nonces, primary_key: false) do
      add :domain, :string, null: false, primary_key: true
      add :nonce, :string, null: false, primary_key: true
      add :inserted_at, :utc_datetime, null: false
    end

    create index(:federation_nonces, [:inserted_at])
  end
end
