defmodule Dissonance.Repo.Migrations.DesktopReleaseSignature do
  use Ecto.Migration

  # Who made a build of the desktop app: the release job's signature of it (Ed25519, base64),
  # published with the file and handed to the app, which checks it against a key it carries
  # (docs/desktop-code-signing.md). This server only keeps it. Null for builds from before:
  # an app that checks signatures does not take those.
  def change do
    alter table(:desktop_releases) do
      add :signature, :string
    end
  end
end
