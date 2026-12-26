defmodule DissonanceWeb.AppSoundControllerTest do
  @moduledoc "HTTP checks for the person's app sounds (`Dissonance.AppSounds`)."

  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "sndhttp_#{n}@example.com",
      google_sub: "sndhttp_sub_#{n}",
      display_name: name
    })
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  defp upload(head, bytes \\ 2048) do
    path = Path.join(System.tmp_dir!(), "app_sound_http_#{System.unique_integer([:positive])}")
    File.write!(path, head <> :binary.copy(<<0>>, bytes - byte_size(head)))
    on_exit(fn -> File.rm(path) end)
    %Plug.Upload{path: path, filename: "som.wav", content_type: "audio/wav"}
  end

  test "every route rejects anonymous users", %{conn: conn} do
    assert get(conn, "/api/me/sounds").status in [401, 403]
    assert put(conn, "/api/me/sounds/settings", %{settings: %{}}).status in [401, 403]
    assert post(conn, "/api/me/sounds", %{name: "x"}).status in [401, 403]

    assert patch(conn, "/api/me/sounds/#{Ecto.UUID.generate()}", %{name: "x"}).status in [
             401,
             403
           ]

    assert delete(conn, "/api/me/sounds/#{Ecto.UUID.generate()}").status in [401, 403]
  end

  test "settings: save and read back; a malformed one is refused", %{conn: conn} do
    me = insert_user("Ana")

    settings = %{
      "pack" => "ocean",
      "events" => %{"mention" => %{"sound" => "builtin:an-titan", "volume" => 0.5}}
    }

    assert %{"settings" => ^settings} =
             conn
             |> as(me)
             |> put("/api/me/sounds/settings", %{settings: settings})
             |> json_response(200)

    assert %{"settings" => ^settings, "sounds" => [], "limits" => %{"maxSounds" => 32}} =
             conn |> as(me) |> get("/api/me/sounds") |> json_response(200)

    assert %{"error" => "invalid_settings"} =
             conn
             |> as(me)
             |> put("/api/me/sounds/settings", %{settings: %{"volume" => 7}})
             |> json_response(422)

    assert conn |> as(me) |> put("/api/me/sounds/settings", %{}) |> json_response(422)
  end

  test "a sound of their own: upload, use, rename, delete", %{conn: conn} do
    me = insert_user("Ana")

    assert %{
             "sound" => %{
               "id" => id,
               "name" => "Sino",
               "contentType" => "audio/wav",
               "url" => url
             },
             "sounds" => [_]
           } =
             conn
             |> as(me)
             |> post("/api/me/sounds", %{
               name: "Sino",
               file: upload("RIFF" <> <<36, 0, 0, 0>> <> "WAVE")
             })
             |> json_response(201)

    on_exit(fn -> Dissonance.Storage.delete_upload(url) end)

    ref = "custom:#{id}"

    assert %{"settings" => %{"events" => %{"dm" => %{"sound" => ^ref}}}} =
             conn
             |> as(me)
             |> put("/api/me/sounds/settings", %{settings: %{events: %{dm: %{sound: ref}}}})
             |> json_response(200)

    assert %{"sounds" => [%{"name" => "Badalo"}]} =
             conn
             |> as(me)
             |> patch("/api/me/sounds/#{id}", %{name: "Badalo"})
             |> json_response(200)

    other = insert_user("Bruno")
    assert conn |> as(other) |> delete("/api/me/sounds/#{id}") |> json_response(404)

    assert %{"sounds" => [], "settings" => settings} =
             conn |> as(me) |> delete("/api/me/sounds/#{id}") |> json_response(200)

    assert settings == %{}
  end

  test "uploads that aren't a short audio file are refused", %{conn: conn} do
    me = insert_user("Ana")

    assert %{"error" => "not_audio"} =
             conn
             |> as(me)
             |> post("/api/me/sounds", %{name: "x", file: upload("<html>")})
             |> json_response(422)

    assert %{"error" => "sound_too_large", "maxBytes" => 1_048_576} =
             conn
             |> as(me)
             |> post("/api/me/sounds", %{name: "x", file: upload("ID3", 1_048_577)})
             |> json_response(413)

    assert %{"error" => "missing_file"} =
             conn |> as(me) |> post("/api/me/sounds", %{name: "x"}) |> json_response(400)
  end
end
