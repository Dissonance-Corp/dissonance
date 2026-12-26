defmodule Dissonance.Repo.Migrations.DefaultStatusOnline do
  use Ecto.Migration

  # `users.status` é a preferência de status escolhida à mão (online, away, dnd,
  # invisible). "offline" nunca foi uma escolha: era só o default da coluna, e fazia
  # todo usuário novo aparecer cinza (como invisível). Quem ainda está com "offline" nunca
  # escolheu nada, então passa a ficar disponível.
  def up do
    alter table(:users) do
      modify :status, :string, null: false, default: "online"
    end

    execute "UPDATE users SET status = 'online' WHERE status = 'offline'"
  end

  def down do
    alter table(:users) do
      modify :status, :string, null: false, default: "offline"
    end
  end
end
