defmodule DissonanceWeb.DesktopReleaseController do
  @moduledoc """
  Desktop app builds served by this server (the apps' updaters read these).

    GET  /api/desktop/releases/:client               — every file, newest first
    GET  /api/desktop/releases/:client/latest        — ?platform=&kind=&channel=
    GET  /api/desktop/feed/:client/:file             — electron-updater feed: latest*.yml, or a build file by name
    POST /api/desktop/releases                       — publish a file (release token or admin)
  """
  use DissonanceWeb, :controller
  require Logger

  alias Dissonance.DesktopReleases
  alias Dissonance.DesktopReleases.Release

  def index(conn, %{"client" => client}) do
    with :ok <- check(client in Release.clients(), :not_found) do
      json(conn, %{data: Enum.map(DesktopReleases.list(client), &serialize/1)})
    else
      {:error, :not_found} -> conn |> put_status(404) |> json(%{error: "unknown client"})
    end
  end

  def latest(conn, %{"client" => client} = params) do
    platform = params["platform"] || ""
    kind = params["kind"] || "installer"
    channel = params["channel"] || "stable"

    cond do
      client not in Release.clients() -> conn |> put_status(404) |> json(%{error: "unknown client"})
      platform not in Release.platforms() -> conn |> put_status(422) |> json(%{error: "unknown platform"})
      kind not in Release.kinds() -> conn |> put_status(422) |> json(%{error: "unknown kind"})
      true ->
        case DesktopReleases.latest(client, platform, kind, channel) do
          nil -> conn |> put_status(404) |> json(%{error: "no release"})
          release -> json(conn, serialize(release))
        end
    end
  end

  # electron-updater's `generic` provider: it reads `<feed>/latest.yml` and then
  # downloads each `url` in it relative to the feed. Everything is served as
  # published (the manifest's sha512 must match the installer, byte for byte).
  def feed(conn, %{"client" => client, "file" => file} = params) do
    channel = if params["channel"] == "testing", do: "testing", else: "stable"

    with true <- client in Release.clients(),
         %Release{} = release <- DesktopReleases.feed_file(client, file, channel) do
      path = DesktopReleases.path(release)

      if File.regular?(path) do
        conn
        |> put_resp_content_type(if release.kind == "manifest", do: "text/yaml", else: "application/octet-stream")
        |> put_resp_header("cache-control", "no-cache")
        |> send_file(200, path)
      else
        conn |> put_status(404) |> json(%{error: "no release"})
      end
    else
      _ -> conn |> put_status(404) |> json(%{error: "no release"})
    end
  end

  def create(conn, %{"file" => %Plug.Upload{} = upload} = params) do
    attrs = Map.take(params, ["client", "version", "platform", "kind", "sha256", "signature", "notes"])

    case DesktopReleases.publish(attrs, upload) do
      {:ok, release} ->
        conn |> put_status(201) |> json(serialize(release))

      {:error, %Ecto.Changeset{} = cs} ->
        conn |> put_status(422) |> json(%{error: "invalid release", errors: Ecto.Changeset.traverse_errors(cs, fn {m, _} -> m end)})

      {:error, reason} ->
        conn |> put_status(422) |> json(%{error: to_string(reason)})
    end
  end

  def create(conn, _params) do
    conn |> put_status(400) |> json(%{error: "missing file"})
  end

  defp check(true, _), do: :ok
  defp check(false, reason), do: {:error, reason}

  defp serialize(%Release{} = r) do
    %{
      client: r.client,
      version: r.version,
      platform: r.platform,
      kind: r.kind,
      filename: r.filename,
      url: r.url,
      size: r.size,
      sha256: r.sha256,
      # The release job's signature of this build: the native app takes no update without it.
      signature: r.signature,
      notes: r.notes,
      publishedAt: r.inserted_at
    }
  end
end
