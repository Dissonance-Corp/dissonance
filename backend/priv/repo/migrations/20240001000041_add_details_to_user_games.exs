defmodule Dissonance.Repo.Migrations.AddDetailsToUserGames do
  use Ecto.Migration

  def change do
    # Detalhes opcionais do último jogo visto (ex.: o personagem de World of Warcraft:
    # nome, raça, classe, nível e o mapa). Só é preenchido se o usuário ligou a atividade
    # de jogos; limpar o histórico apaga a linha inteira.
    alter table(:user_games) do
      add :details, :map
    end
  end
end
