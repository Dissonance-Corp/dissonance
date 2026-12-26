defmodule DissonanceWeb.AccountControllerTest do
  @moduledoc "`GET /api/me` and `PATCH /api/me`: every field the settings screens save."
  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User

  setup %{conn: conn} do
    n = System.unique_integer([:positive])

    user =
      %User{}
      |> User.changeset(%{email: "me_#{n}@example.com", google_sub: "me_sub_#{n}", display_name: "Ana"})
      |> Repo.insert!()

    {:ok, {token, _}} = Accounts.create_session(user)
    %{conn: init_test_session(conn, %{token: token}), user: user}
  end

  defp patch_me(conn, params), do: patch(conn, ~p"/api/me", params)

  test "GET /api/me is the signed-in user; without a session, 401", %{conn: conn, user: user} do
    assert %{"data" => %{"id" => id, "displayName" => "Ana"}} = conn |> get(~p"/api/me") |> json_response(200)
    assert id == user.id
    assert build_conn() |> get(~p"/api/me") |> json_response(401)
  end

  test "saves every profile field, camelCase or snake_case", %{conn: conn} do
    data =
      conn
      |> patch_me(%{
        displayName: "Ana Clara",
        bio: "  oi  ",
        bannerColor: "#5865F2",
        allowNudges: false,
        showGameActivity: true,
        avatarUrl: "/uploads/abc.webp"
      })
      |> json_response(200)
      |> Map.get("data")

    assert %{
             "displayName" => "Ana Clara",
             "bio" => "oi",
             "bannerColor" => "#5865F2",
             "allowNudges" => false,
             "showGameActivity" => true,
             "avatarUrl" => "/uploads/abc.webp"
           } = data

    assert %{"data" => %{"displayName" => "Aninha"}} = conn |> patch_me(%{display_name: "Aninha"}) |> json_response(200)
  end

  test "status: the four choices, and offline as invisible", %{conn: conn} do
    for s <- ~w(online away dnd invisible) do
      assert %{"data" => %{"status" => ^s}} = conn |> patch_me(%{status: s}) |> json_response(200)
    end

    assert %{"data" => %{"status" => "invisible"}} = conn |> patch_me(%{status: "offline"}) |> json_response(200)
    assert conn |> patch_me(%{status: "sleeping"}) |> json_response(422)
  end

  test "refuses what doesn't fit", %{conn: conn} do
    assert conn |> patch_me(%{displayName: ""}) |> json_response(422)
    assert conn |> patch_me(%{bio: String.duplicate("a", 301)}) |> json_response(422)
    assert conn |> patch_me(%{bannerColor: "red"}) |> json_response(422)
  end

  test "the avatar is one of our files or the Google picture", %{conn: conn} do
    assert conn |> patch_me(%{avatarUrl: "https://lh3.googleusercontent.com/a/ACg8oc=s96-c"}) |> json_response(200)

    for bad <- ["https://tracker.example/pixel.png", "javascript:alert(1)", "/uploads/../x", "http://lh3.googleusercontent.com/a"] do
      assert conn |> patch_me(%{avatarUrl: bad}) |> json_response(422), bad
    end
  end

  test "flags that aren't booleans are ignored", %{conn: conn} do
    assert %{"data" => %{"allowNudges" => true}} = conn |> patch_me(%{allowNudges: "no"}) |> json_response(200)
  end
end
