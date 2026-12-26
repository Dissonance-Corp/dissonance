defmodule Dissonance.E2ee.Device do
  @moduledoc """
  One installed app (or browser profile) of one person, as the server knows it for
  end-to-end encryption: the session it is signed in with, and its public signing key.
  """

  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  # Ed25519, the signature scheme of the one ciphersuite the apps use (docs/e2ee.md §4.1).
  @signature_key_bytes 32

  schema "e2ee_devices" do
    field :signature_key, :binary
    # By the account key (docs/e2ee.md §15); nil until a device of the account signs it.
    field :account_signature, :binary

    belongs_to :user, Dissonance.Accounts.User
    belongs_to :session, Dissonance.Accounts.Session

    timestamps(updated_at: false)
  end

  def changeset(device, attrs) do
    device
    |> cast(attrs, [:user_id, :session_id, :signature_key])
    |> validate_required([:user_id, :session_id, :signature_key])
    |> validate_change(:signature_key, fn :signature_key, key ->
      if byte_size(key) == @signature_key_bytes, do: [], else: [signature_key: "must be 32 bytes"]
    end)
    |> unique_constraint(:session_id)
    |> unique_constraint(:id, name: :e2ee_devices_pkey)
    |> assoc_constraint(:session)
  end

  @doc """
  A device of someone of another instance, as their home instance lists it: a row of their
  card account, without a session here (docs/federation.md 9.3).
  """
  def mirror_changeset(device, attrs) do
    device
    |> cast(attrs, [:user_id, :signature_key, :account_signature])
    |> validate_required([:user_id, :signature_key])
    |> validate_change(:signature_key, fn :signature_key, key ->
      if byte_size(key) == @signature_key_bytes, do: [], else: [signature_key: "must be 32 bytes"]
    end)
    |> unique_constraint(:id, name: :e2ee_devices_pkey)
  end
end
