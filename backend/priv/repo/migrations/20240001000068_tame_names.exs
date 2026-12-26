defmodule Dissonance.Repo.Migrations.TameNames do
  use Ecto.Migration

  # Names saved before Dissonance.Names cleaned them: stacked accents ("Zalgo" text) drew
  # over the messages and the voice list. Each name is cleaned with the same function the
  # changesets now use. A name that would end up too short is left alone, and so is a role
  # whose cleaned name another role of its server already has (names are unique there).

  def up do
    tame("users", "display_name", 1)
    tame("servers", "name", 2)
    tame("channels", "name", 1)
    tame_roles()
  end

  # The original names are gone; nothing to put back.
  def down, do: :ok

  defp tame(table, column, min_length) do
    %{rows: rows} = repo().query!("SELECT id, #{column} FROM #{table}")

    Enum.each(rows, fn [id, name] ->
      clean = changed(name)

      if clean != nil and String.length(clean) >= min_length do
        repo().query!("UPDATE #{table} SET #{column} = $1 WHERE id = $2", [clean, id])
      end
    end)
  end

  defp tame_roles do
    %{rows: rows} = repo().query!("SELECT id, server_id, name FROM roles")

    Enum.each(rows, fn [id, server_id, name] ->
      clean = changed(name)

      if clean != nil and clean != "" do
        %{rows: [[taken]]} =
          repo().query!("SELECT count(*) FROM roles WHERE server_id = $1 AND name = $2", [server_id, clean])

        if taken == 0 do
          repo().query!("UPDATE roles SET name = $1 WHERE id = $2", [clean, id])
        end
      end
    end)
  end

  # The cleaned name, or nil when cleaning changes nothing.
  defp changed(name) when is_binary(name) do
    clean = Dissonance.Names.tame(name)
    if clean != name, do: clean
  end

  defp changed(_), do: nil
end
