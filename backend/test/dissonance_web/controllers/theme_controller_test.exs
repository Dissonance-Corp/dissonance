defmodule DissonanceWeb.ThemeControllerTest do
  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User

  defp insert_user(name) do
    %User{}
    |> User.changeset(%{
      email: "theme_#{System.unique_integer([:positive])}@example.com",
      google_sub: "sub_#{System.unique_integer([:positive])}",
      display_name: name
    })
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  defp theme(overrides \\ %{}) do
    Map.merge(
      %{
        "name" => "Meia-noite",
        "description" => "Azul escuro com destaque ciano",
        "base" => "dark",
        "colors" => %{
          "bg-primary" => "#0a1723",
          "accent" => "#007E9C",
          "text-primary" => "#F2F3F5"
        },
        "radius" => 12,
        "source" => %{"hue" => 245, "chroma" => 0.03, "accentHue" => 215, "accentChroma" => 0.13},
        "overrides" => ["accent"]
      },
      overrides
    )
  end

  setup %{conn: conn} do
    ana = insert_user("Ana")
    bruno = insert_user("Bruno")
    %{ana: ana, bruno: bruno, conn: conn}
  end

  test "a theme is saved with the account, private, and can be changed", %{conn: conn, ana: ana} do
    body = conn |> as(ana) |> post("/api/themes", theme()) |> json_response(201)

    assert %{"name" => "Meia-noite", "published" => false, "mine" => true, "radius" => 12} =
             body["theme"]

    # Colors are stored the same way whatever case they came in.
    assert body["theme"]["colors"]["bg-primary"] == "#0A1723"
    id = body["theme"]["id"]

    assert [%{"id" => ^id}] =
             conn
             |> as(ana)
             |> get("/api/themes/mine")
             |> json_response(200)
             |> Map.fetch!("themes")

    changed =
      conn
      |> as(ana)
      |> patch("/api/themes/#{id}", %{"name" => "Meia-noite 2", "radius" => 4, "font" => "nunito"})
      |> json_response(200)

    assert changed["theme"]["name"] == "Meia-noite 2"
    assert changed["theme"]["radius"] == 4
    assert changed["theme"]["font"] == "nunito"
    assert changed["theme"]["style"] == "default"

    pixel =
      conn |> as(ana) |> patch("/api/themes/#{id}", %{"style" => "pixel"}) |> json_response(200)

    assert pixel["theme"]["style"] == "pixel"

    # The elements' own colors (send key, my messages, sidebar, header) are tokens too.
    elements = %{
      "colors" => %{
        "el-send" => "#FF3366",
        "el-mine" => "#1A2B3C",
        "overlay" => "#000000",
        "moderation" => "#E67E22"
      }
    }

    sent = conn |> as(ana) |> patch("/api/themes/#{id}", elements) |> json_response(200)
    assert sent["theme"]["colors"]["el-send"] == "#FF3366"
  end

  test "only colors of known tokens, as #RRGGBB, get through", %{conn: conn, ana: ana} do
    for bad <- [
          %{"colors" => %{"bg-primary" => "red"}},
          %{"colors" => %{"bg-primary" => "#000; background: url(x)"}},
          %{"colors" => %{"--evil" => "#000000"}},
          %{"colors" => %{}},
          %{"radius" => 99},
          %{"source" => %{"hue" => 999}},
          %{"overrides" => ["nope"]},
          %{"font" => "comic-sans"},
          %{"style" => "neon"},
          %{"base" => "neon"},
          %{"name" => ""}
        ] do
      assert %{"error" => "invalid_theme"} =
               conn |> as(ana) |> post("/api/themes", theme(bad)) |> json_response(422),
             "accepted #{inspect(bad)}"
    end

    # Other fields of the body are ignored (never stored).
    assert conn
           |> as(ana)
           |> post(
             "/api/themes",
             Map.put(theme(), "colors", %{"accent" => "#FFFFFF"}) |> Map.put("css", "x")
           )
           |> json_response(201)
  end

  test "private until published; then the gallery shows it with its author", %{
    conn: conn,
    ana: ana,
    bruno: bruno
  } do
    id =
      conn
      |> as(ana)
      |> post("/api/themes", theme())
      |> json_response(201)
      |> get_in(["theme", "id"])

    assert %{"themes" => []} = conn |> as(bruno) |> get("/api/themes") |> json_response(200)
    assert conn |> as(bruno) |> get("/api/themes/#{id}") |> json_response(404)
    # Someone else's private theme doesn't exist for me.
    assert conn
           |> as(bruno)
           |> patch("/api/themes/#{id}", %{"published" => true})
           |> json_response(404)

    published =
      conn |> as(ana) |> patch("/api/themes/#{id}", %{"published" => true}) |> json_response(200)

    assert published["theme"]["published"]

    assert %{"themes" => [seen], "more" => false} =
             conn |> as(bruno) |> get("/api/themes") |> json_response(200)

    assert seen["author"]["name"] == "Ana"
    assert seen["mine"] == false

    # Back to private: out of the gallery.
    conn |> as(ana) |> patch("/api/themes/#{id}", %{"published" => false}) |> json_response(200)
    assert %{"themes" => []} = conn |> as(bruno) |> get("/api/themes") |> json_response(200)
  end

  test "using a theme counts once per person, not for its author; most used first", %{
    conn: conn,
    ana: ana,
    bruno: bruno
  } do
    carla = insert_user("Carla")

    a =
      conn
      |> as(ana)
      |> post("/api/themes", theme(%{"name" => "Aurora"}))
      |> json_response(201)
      |> get_in(["theme", "id"])

    b =
      conn
      |> as(bruno)
      |> post("/api/themes", theme(%{"name" => "Brasa viva", "base" => "light"}))
      |> json_response(201)
      |> get_in(["theme", "id"])

    for {who, id} <- [{ana, a}, {bruno, b}],
        do: conn |> as(who) |> patch("/api/themes/#{id}", %{"published" => true})

    # Using my own theme doesn't count.
    assert conn
           |> as(ana)
           |> post("/api/themes/#{a}/use")
           |> json_response(200)
           |> get_in(["theme", "uses"]) == 0

    assert conn
           |> as(bruno)
           |> post("/api/themes/#{a}/use")
           |> json_response(200)
           |> get_in(["theme", "uses"]) == 1

    assert conn
           |> as(bruno)
           |> post("/api/themes/#{a}/use")
           |> json_response(200)
           |> get_in(["theme", "uses"]) == 1

    assert conn
           |> as(carla)
           |> post("/api/themes/#{a}/use")
           |> json_response(200)
           |> get_in(["theme", "uses"]) == 2

    names = fn params ->
      conn
      |> as(carla)
      |> get("/api/themes", params)
      |> json_response(200)
      |> Map.fetch!("themes")
      |> Enum.map(& &1["name"])
    end

    assert names.(%{"sort" => "popular"}) == ["Aurora", "Brasa viva"]
    assert names.(%{"sort" => "new"}) |> Enum.sort() == ["Aurora", "Brasa viva"]
    assert names.(%{"base" => "light"}) == ["Brasa viva"]
    assert names.(%{"q" => "brasa"}) == ["Brasa viva"]
    # By the author's name too.
    assert names.(%{"q" => "ana"}) == ["Aurora"]
  end

  test "only the author deletes; a platform admin can remove a published one", %{
    conn: conn,
    ana: ana,
    bruno: bruno
  } do
    id =
      conn
      |> as(ana)
      |> post("/api/themes", theme())
      |> json_response(201)
      |> get_in(["theme", "id"])

    conn |> as(ana) |> patch("/api/themes/#{id}", %{"published" => true})
    assert conn |> as(bruno) |> delete("/api/themes/#{id}") |> json_response(403)

    # A platform admin (with two-factor on, as the platform requires).
    bruno
    |> Ecto.Changeset.change(
      role: "admin",
      totp_secret: "JBSWY3DPEHPK3PXP",
      totp_enabled_at: DateTime.utc_now() |> DateTime.truncate(:second)
    )
    |> Repo.update!()

    assert conn |> as(bruno) |> delete("/api/themes/#{id}") |> response(204)

    assert conn
           |> as(ana)
           |> get("/api/themes/mine")
           |> json_response(200)
           |> Map.fetch!("themes") == []
  end
end
