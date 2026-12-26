defmodule Dissonance.Repo.Migrations.MultipleMemberRoles do
  use Ecto.Migration

  # Bit 10 = MANAGE_ROLES (1024), see Dissonance.Servers.Permissions.
  @manage_roles 1024

  def up do
    # A member can hold any number of roles. The default role (is_default, shown as
    # @everyone) applies to every member implicitly and is never stored here.
    create table(:member_roles, primary_key: false) do
      add :member_id, references(:server_members, type: :binary_id, on_delete: :delete_all), null: false
      add :role_id, references(:roles, type: :binary_id, on_delete: :delete_all), null: false
    end

    create unique_index(:member_roles, [:member_id, :role_id])
    create index(:member_roles, [:role_id])

    alter table(:roles) do
      # "#RRGGBB"; nil = no color (the name keeps the default color).
      add :color, :string
      # Show members with this role in their own group in the member list.
      add :hoist, :boolean, null: false, default: false
    end

    # Carry over each member's single role (except the implicit default one).
    execute """
    INSERT INTO member_roles (member_id, role_id)
    SELECT sm.id, sm.role_id
    FROM server_members sm
    JOIN roles r ON r.id = sm.role_id
    WHERE NOT r.is_default
    """

    # The seeded Owner and Admin roles had every permission that existed; give them the new one too.
    execute """
    UPDATE roles SET permissions = permissions | #{@manage_roles}
    WHERE NOT is_default AND name IN ('Owner', 'Admin')
    """

    alter table(:server_members) do
      remove :role_id
    end
  end

  def down do
    alter table(:server_members) do
      add :role_id, references(:roles, type: :binary_id, on_delete: :nilify_all)
    end

    # Keep the highest (lowest position) role of each member; members without one get the default.
    execute """
    UPDATE server_members sm SET role_id = COALESCE(
      (SELECT r.id FROM member_roles mr JOIN roles r ON r.id = mr.role_id
       WHERE mr.member_id = sm.id ORDER BY r.position LIMIT 1),
      (SELECT r.id FROM roles r WHERE r.server_id = sm.server_id AND r.is_default LIMIT 1)
    )
    """

    execute "UPDATE roles SET permissions = permissions & ~#{@manage_roles}"

    alter table(:roles) do
      remove :color
      remove :hoist
    end

    drop table(:member_roles)
  end
end
