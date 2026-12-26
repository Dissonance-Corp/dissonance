defmodule Dissonance.Repo.Migrations.CreateUserWowCharacters do
  use Ecto.Migration

  # Os personagens de World of Warcraft que o addon já informou, um por linha, para o perfil
  # listar todos (e não só o último). Só é preenchido se o usuário ligou a atividade de jogos;
  # limpar o histórico apaga as linhas. `key` identifica o personagem (nome + reino).
  def change do
    create table(:user_wow_characters, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :user_id, references(:users, type: :binary_id, on_delete: :delete_all), null: false
      add :key, :string, null: false
      add :details, :map, null: false
      add :last_seen_at, :utc_datetime, null: false

      timestamps()
    end

    create unique_index(:user_wow_characters, [:user_id, :key])
  end
end
