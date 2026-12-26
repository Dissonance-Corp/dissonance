defmodule Dissonance.Accounts.AccountInvite do
  @moduledoc "A code that lets someone create an account on this server."
  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "account_invites" do
    field :code, :string
    field :max_uses, :integer, default: 1
    field :uses, :integer, default: 0
    field :expires_at, :utc_datetime
    field :note, :string
    field :used_at, :utc_datetime
    belongs_to :created_by, Dissonance.Accounts.User
    # Who used it last (the only one, for a single-use invite).
    belongs_to :used_by, Dissonance.Accounts.User

    timestamps()
  end

  def changeset(invite, attrs) do
    invite
    |> cast(attrs, [:code, :max_uses, :expires_at, :note, :created_by_id])
    |> validate_required([:code, :max_uses])
    |> validate_number(:max_uses, greater_than: 0, less_than_or_equal_to: 1000)
    |> validate_length(:note, max: 200)
    |> unique_constraint(:code)
    |> check_constraint(:uses, name: :uses_within_max)
  end

  @doc "The invite taken by someone: one more use, and who/when."
  def use_changeset(%__MODULE__{} = invite, user_id) do
    change(invite,
      uses: invite.uses + 1,
      used_by_id: user_id,
      used_at: DateTime.utc_now() |> DateTime.truncate(:second)
    )
  end

  @doc "Codes are shown upper-case in groups; people type them any way."
  def normalize_code(code) when is_binary(code), do: code |> String.trim() |> String.upcase()

  def usable?(%__MODULE__{} = i, now \\ DateTime.utc_now()) do
    i.uses < i.max_uses and (is_nil(i.expires_at) or DateTime.compare(i.expires_at, now) == :gt)
  end
end
