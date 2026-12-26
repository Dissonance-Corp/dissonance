defmodule Dissonance.Repo.Migrations.CreatePushTokens do
  use Ecto.Migration

  def change do
    # Tokens FCM dos aparelhos (app Android) para avisar de mensagens quando o
    # app está fechado. Um aparelho tem um token; ele pode trocar de dono ao
    # entrar com outra conta.
    create table(:push_tokens, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :user_id, references(:users, type: :binary_id, on_delete: :delete_all), null: false
      add :token, :text, null: false
      add :platform, :string, null: false, default: "android"

      timestamps()
    end

    create unique_index(:push_tokens, [:token])
    create index(:push_tokens, [:user_id])
  end
end
