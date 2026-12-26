defmodule Dissonance.Push.Token do
  @moduledoc """
  Token FCM de um aparelho, ligado à conta que entrou nele por último e à sessão que o
  registrou (`session_id`): quando a sessão acaba, o token vai junto (`Dissonance.Push`).
  """

  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "push_tokens" do
    field :token, :string
    field :platform, :string, default: "android"

    belongs_to :user, Dissonance.Accounts.User
    # Null: registrado antes de existir a ligação com a sessão.
    belongs_to :session, Dissonance.Accounts.Session

    timestamps()
  end

  def changeset(push_token, attrs) do
    push_token
    |> cast(attrs, [:user_id, :token, :platform, :session_id])
    |> validate_required([:user_id, :token, :platform])
    |> validate_inclusion(:platform, ~w(android))
    |> validate_length(:token, min: 20, max: 4096)
    |> assoc_constraint(:user)
    |> unique_constraint(:token)
  end
end
