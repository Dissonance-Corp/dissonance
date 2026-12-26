defmodule DissonanceWeb.SessionsTest do
  @moduledoc "Settings › Sessions: list, sign one out, sign out the others."
  use DissonanceWeb.ConnCase, async: true

  import Ecto.Query, only: [from: 2]

  alias Dissonance.Accounts
  alias Dissonance.Accounts.{Session, User, UserAgent}

  @chrome "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36"
  @firefox "Mozilla/5.0 (X11; Linux x86_64; rv:132.0) Gecko/20100101 Firefox/132.0"

  defp user! do
    n = System.unique_integer([:positive])
    Repo.insert!(%User{username: "se#{n}", email: "se#{n}@example.com", display_name: "Ana"})
  end

  defp session!(user, ua) do
    {:ok, {token, session}} = Accounts.create_session(user, user_agent: ua)
    {token, session}
  end

  defp as(token), do: build_conn() |> init_test_session(%{token: token})

  describe "UserAgent.describe/1" do
    test "browsers, the apps and nothing" do
      assert %{kind: "browser", name: "Chrome", os: "Windows"} = UserAgent.describe(@chrome)
      assert %{kind: "browser", name: "Firefox", os: "Linux"} = UserAgent.describe(@firefox)

      assert %{kind: "browser", name: "Edge"} =
               UserAgent.describe(@chrome <> " Edg/130.0.0.0")

      assert %{kind: "browser", name: "Safari", os: "macOS"} =
               UserAgent.describe(
                 "Mozilla/5.0 (Macintosh; Intel Mac OS X 14_5) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Safari/605.1.15"
               )

      assert %{kind: "desktop", name: "Dissonance 0.8.4", os: "Windows"} =
               UserAgent.describe("dissonance-native/0.8.4 (windows)")

      assert %{kind: "desktop", name: "Dissonance 0.8.3", os: nil} =
               UserAgent.describe("dissonance-native/0.8.3")

      assert %{kind: "mobile", os: "Android"} =
               UserAgent.describe(
                 "Mozilla/5.0 (Linux; Android 14; Pixel 8; wv) AppleWebKit/537.36 Chrome/130.0 Mobile Safari/537.36"
               )

      assert %{kind: "unknown"} = UserAgent.describe(nil)
    end
  end

  test "lists the account's sessions, newest use first, marking this one" do
    u = user!()
    other = user!()
    {mine, _} = session!(u, @chrome)
    {_, old} = session!(u, @firefox)
    session!(other, @chrome)

    data = as(mine) |> get("/api/me/sessions") |> json_response(200) |> Map.get("data")
    assert length(data) == 2
    # The request just touched this one: it comes first.
    assert [
             %{
               "current" => true,
               "name" => "Chrome",
               "os" => "Windows",
               "kind" => "browser",
               "lastSeenAt" => seen
             },
             second
           ] = data

    assert seen
    assert second["id"] == old.id and second["current"] == false and second["lastSeenAt"] == nil
    refute Map.has_key?(second, "ipAddress")
  end

  test "last seen is written at most every few minutes" do
    u = user!()
    {token, s} = session!(u, @chrome)
    assert {:ok, _} = Accounts.get_user_by_session_token(token)
    first = Repo.get!(Session, s.id).last_seen_at
    assert first

    # A minute ago: not written again yet.
    earlier = DateTime.add(first, -60, :second)
    Repo.update_all(from(x in Session, where: x.id == ^s.id), set: [last_seen_at: earlier])
    Accounts.get_user_by_session_token(token)
    assert Repo.get!(Session, s.id).last_seen_at == earlier

    # Ten minutes ago: written.
    stale = DateTime.add(first, -600, :second)
    Repo.update_all(from(x in Session, where: x.id == ^s.id), set: [last_seen_at: stale])
    Accounts.get_user_by_session_token(token)
    assert DateTime.compare(Repo.get!(Session, s.id).last_seen_at, stale) == :gt
  end

  test "signs out one session (its socket closes), never another account's or this one" do
    u = user!()
    other = user!()
    {mine, current} = session!(u, @chrome)
    {theirs, old} = session!(u, @firefox)
    {_, foreign} = session!(other, @chrome)

    DissonanceWeb.Endpoint.subscribe(Accounts.session_socket_id(theirs))

    assert as(mine) |> delete("/api/me/sessions/#{foreign.id}") |> json_response(404)
    assert as(mine) |> delete("/api/me/sessions/#{current.id}") |> json_response(422)
    assert as(mine) |> delete("/api/me/sessions/#{old.id}") |> response(204)

    assert_receive %Phoenix.Socket.Broadcast{event: "disconnect"}
    assert {:error, :invalid} = Accounts.get_user_by_session_token(theirs)
    assert {:ok, _} = Accounts.get_user_by_session_token(mine)
    assert Repo.get(Session, foreign.id)
  end

  test "signs out every other session and keeps this one" do
    u = user!()
    {mine, _} = session!(u, @chrome)
    {a, _} = session!(u, @firefox)
    {b, _} = session!(u, "dissonance-native/0.8.4 (linux)")

    assert %{"count" => 2} = as(mine) |> delete("/api/me/sessions") |> json_response(200)
    assert {:ok, _} = Accounts.get_user_by_session_token(mine)
    assert {:error, :invalid} = Accounts.get_user_by_session_token(a)
    assert {:error, :invalid} = Accounts.get_user_by_session_token(b)

    assert [%{"current" => true}] =
             as(mine) |> get("/api/me/sessions") |> json_response(200) |> Map.get("data")
  end

  test "needs a session" do
    assert build_conn() |> get("/api/me/sessions") |> json_response(401)
  end
end
