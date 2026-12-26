defmodule Dissonance.DesktopReleases do
  @moduledoc """
  Desktop app builds this server hands out. Installed apps don't read GitHub:
  the release workflow uploads every built file here, and the apps ask the
  server they are connected to for the latest version.

  **This server keeps the builds; it does not vouch for them.** The release
  job signs each build and the native app checks that signature against a key
  it carries (docs/desktop-code-signing.md), so what is stored here, and the
  token that publishes it, can't make an app install something else.

  Versions are `X.Y.Z` or `X.Y.Z-pre`; a suffix marks a testing build, which
  only the "testing" channel sees. Files live under
  `priv/static/uploads/desktop/<client>/<version>/` (mirrored to S3 when
  configured) and are served by `Plug.Static` at `/uploads/...`.
  """

  import Ecto.Query, warn: false
  require Logger

  alias Dissonance.DesktopReleases.{Release, Version}
  alias Dissonance.Repo

  @upload_root Path.expand("priv/static/uploads")

  # electron-updater asks for these names; each is the manifest of one platform.
  @manifest_platforms %{
    "latest.yml" => "windows-x86_64",
    "latest-linux.yml" => "linux-x86_64",
    "latest-mac.yml" => "macos-aarch64"
  }

  @doc "Every file of `client`, newest version first."
  def list(client) do
    Release
    |> where([r], r.client == ^client)
    |> Repo.all()
    |> Enum.sort_by(&Version.parse(&1.version), {:desc, Version})
  end

  @doc """
  The newest file of `client` for `platform` and `kind`. `channel` "stable"
  skips versions with a pre-release suffix; "testing" takes everything.
  """
  def latest(client, platform, kind, channel \\ "stable") do
    Release
    |> where([r], r.client == ^client and r.platform == ^platform and r.kind == ^kind)
    |> Repo.all()
    |> Enum.map(&{Version.parse(&1.version), &1})
    |> Enum.reject(fn {v, _} -> is_nil(v) or (channel != "testing" and v.pre != nil) end)
    |> Enum.max_by(fn {v, _} -> v end, Version, fn -> nil end)
    |> case do
      nil -> nil
      {_, release} -> release
    end
  end

  @doc """
  What the electron-updater feed answers for `name`: the newest manifest for
  `latest*.yml` names, otherwise the newest file called `name` (installer,
  package...). `channel` works as in `latest/4`.
  """
  def feed_file(client, name, channel \\ "stable") do
    case Map.fetch(@manifest_platforms, name) do
      {:ok, platform} ->
        latest(client, platform, "manifest", channel)

      :error ->
        Release
        |> where([r], r.client == ^client and r.filename == ^name and r.kind != "manifest")
        |> Repo.all()
        |> Enum.sort_by(&Version.parse(&1.version), {:desc, Version})
        |> List.first()
    end
  end

  @doc "Where the stored file of `release` lives on disk."
  def path(%Release{url: url}), do: Path.join(@upload_root, String.replace_prefix(url, "/uploads/", ""))

  @doc """
  Stores `upload` and records it. `attrs`: client, version, platform, kind,
  optional sha256 (checked against the file) and notes. Publishing the same
  file again replaces it.
  """
  def publish(attrs, %Plug.Upload{} = upload) do
    with {:ok, size} <- file_size(upload.path),
         {:ok, sha256} <- checksum(upload.path, attrs["sha256"] || attrs[:sha256]),
         {:ok, filename} <- safe_filename(upload.filename),
         {:ok, release} <- insert(attrs, filename, size, sha256) do
      store(release, upload)
    end
  end

  defp file_size(path) do
    case File.stat(path) do
      {:ok, %{size: size}} when size > 0 -> {:ok, size}
      _ -> {:error, :empty_file}
    end
  end

  defp checksum(path, expected) do
    actual =
      File.stream!(path, 1_048_576)
      |> Enum.reduce(:crypto.hash_init(:sha256), &:crypto.hash_update(&2, &1))
      |> :crypto.hash_final()
      |> Base.encode16(case: :lower)

    case expected do
      nil -> {:ok, actual}
      ^actual -> {:ok, actual}
      _ -> {:error, :checksum_mismatch}
    end
  end

  # Only the base name, and only the characters release files use.
  defp safe_filename(name) do
    base = Path.basename(name || "")

    if base != "" and Regex.match?(~r/^[A-Za-z0-9][A-Za-z0-9._+-]*$/, base) do
      {:ok, base}
    else
      {:error, :invalid_filename}
    end
  end

  defp insert(attrs, filename, size, sha256) do
    attrs = Map.new(attrs, fn {k, v} -> {to_string(k), v} end)
    url = "/uploads/desktop/#{attrs["client"]}/#{attrs["version"]}/#{filename}"

    changeset =
      Release.changeset(
        %Release{},
        Map.merge(attrs, %{"filename" => filename, "url" => url, "size" => size, "sha256" => sha256})
      )

    Repo.insert(changeset,
      # The signature too: it is of that file, and a file published again without one has none.
      on_conflict: {:replace, [:filename, :url, :size, :sha256, :signature, :notes, :inserted_at]},
      conflict_target: [:client, :version, :platform, :kind],
      returning: true
    )
  end

  defp store(%Release{} = release, %Plug.Upload{path: src}) do
    dest = Path.join(@upload_root, String.replace_prefix(release.url, "/uploads/", ""))
    File.mkdir_p!(Path.dirname(dest))
    File.cp!(src, dest)
    Dissonance.Storage.mirror_to_s3(String.replace_prefix(release.url, "/", ""), dest, "application/octet-stream")
    Logger.info("[DesktopReleases] published #{release.client} #{release.version} #{release.platform} #{release.kind} (#{release.size} bytes)")
    {:ok, release}
  end

end
