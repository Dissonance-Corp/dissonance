defmodule Dissonance.DesktopReleases.Release do
  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  @clients ~w(native electron)
  @platforms ~w(windows-x86_64 macos-aarch64 macos-x86_64 linux-x86_64)
  # installer: what the app's updater runs (setup.exe, dmg); package: a
  # system package (deb); archive: the portable build (zip, tar.gz);
  # manifest: the latest*.yml electron-updater reads (served by the feed route).
  @kinds ~w(installer package archive manifest)

  schema "desktop_releases" do
    field :client, :string
    field :version, :string
    field :platform, :string
    field :kind, :string
    field :filename, :string
    field :url, :string
    field :size, :integer
    field :sha256, :string
    # The release job's signature of this build (Ed25519, base64): the app checks it against
    # a key it carries, this server only keeps it (docs/desktop-code-signing.md).
    field :signature, :string
    field :notes, :string

    timestamps(updated_at: false)
  end

  def clients, do: @clients
  def platforms, do: @platforms
  def kinds, do: @kinds

  def changeset(release, attrs) do
    release
    |> cast(attrs, [:client, :version, :platform, :kind, :filename, :url, :size, :sha256, :signature, :notes])
    |> validate_required([:client, :version, :platform, :kind, :filename, :url, :size, :sha256])
    |> validate_inclusion(:client, @clients)
    |> validate_inclusion(:platform, @platforms)
    |> validate_inclusion(:kind, @kinds)
    |> validate_format(:version, ~r/^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$/, message: "must be X.Y.Z or X.Y.Z-pre")
    |> validate_format(:sha256, ~r/^[0-9a-f]{64}$/)
    # 64 bytes in base64. Whether it is a good one only the app can tell.
    |> validate_format(:signature, ~r/\A[A-Za-z0-9+\/]{86}==\z/)
    |> validate_length(:notes, max: 4000)
    |> unique_constraint([:client, :version, :platform, :kind])
  end
end
