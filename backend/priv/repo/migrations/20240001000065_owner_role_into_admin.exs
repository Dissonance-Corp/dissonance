defmodule Dissonance.Repo.Migrations.OwnerRoleIntoAdmin do
  use Ecto.Migration

  # R7: the owner's powers come only from servers.owner_id. The seeded "Owner" role gave every
  # permission to whoever held it, owner or not, so it goes away: its holders get the server's
  # "Admin" role instead (role names are unique per server and every server was seeded with
  # one). New servers no longer seed Owner, Admin or Moderator (they are suggestions in the
  # roles screen).
  def up do
    # A server whose "Admin" was renamed: the Owner role simply takes the name.
    execute """
    UPDATE roles o SET name = 'Admin'
    WHERE o.name = 'Owner' AND NOT o.is_default
      AND NOT EXISTS (SELECT 1 FROM roles a WHERE a.server_id = o.server_id AND a.name = 'Admin')
    """

    execute """
    INSERT INTO member_roles (member_id, role_id)
    SELECT mr.member_id, a.id
    FROM member_roles mr
    JOIN roles o ON o.id = mr.role_id AND o.name = 'Owner' AND NOT o.is_default
    JOIN roles a ON a.server_id = o.server_id AND a.name = 'Admin' AND NOT a.is_default
    ON CONFLICT (member_id, role_id) DO NOTHING
    """

    # member_roles rows of the Owner role go with it (on_delete: :delete_all).
    execute "DELETE FROM roles WHERE name = 'Owner' AND NOT is_default"

    # The non-default roles are numbered 0, 1, 2... again: reordering locks the first
    # (top position + 1) roles, so a gap at the top would lock one role too many.
    execute """
    UPDATE roles r SET position = ranked.pos
    FROM (
      SELECT id, ROW_NUMBER() OVER (PARTITION BY server_id ORDER BY position, inserted_at, id) - 1 AS pos
      FROM roles
      WHERE NOT is_default
    ) ranked
    WHERE r.id = ranked.id AND r.position <> ranked.pos
    """
  end

  # The merged roles can't be told apart again.
  def down, do: :ok
end
