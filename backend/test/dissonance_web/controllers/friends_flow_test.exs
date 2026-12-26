defmodule DissonanceWeb.FriendsFlowTest do
  @moduledoc """
  Friend requests, removal and nudges through the API: the refusals as well as the happy path
  (`friends_controller_test.exs` covers listing, sending, accepting and declining).
  """
  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.{Accounts, Friendships}
  alias Dissonance.Accounts.User
  alias Dissonance.Friendships.Friendship

  defp user(name, attrs \\ %{}) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(Map.merge(%{email: "#{name}_#{n}@example.com", google_sub: "#{name}_sub_#{n}", display_name: name}, attrs))
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  defp request(conn, from, target), do: conn |> as(from) |> post(~p"/api/friends/requests", %{target: target})

  setup do
    %{ana: user("ana"), bia: user("bia")}
  end

  describe "sending a request" do
    test "needs a target that exists and isn't me", %{conn: conn, ana: ana} do
      assert conn |> as(ana) |> post(~p"/api/friends/requests", %{}) |> json_response(400)
      assert request(conn, ana, "   ") |> json_response(400)
      assert request(conn, ana, Ecto.UUID.generate()) |> json_response(404)
      assert request(conn, ana, "ninguem@example.com") |> json_response(404)
      assert request(conn, ana, ana.id) |> json_response(422)
    end

    test "twice is a conflict; a request back accepts it", %{conn: conn, ana: ana, bia: bia} do
      assert request(conn, ana, bia.id) |> json_response(201)
      assert request(conn, ana, bia.id) |> json_response(409)

      assert request(conn, bia, ana.id) |> json_response(201)
      assert Friendships.friends?(ana.id, bia.id)
      assert request(conn, ana, bia.id) |> json_response(409)
    end

    test "a blocked pair can't", %{conn: conn, ana: ana, bia: bia} do
      Repo.insert!(%Friendship{requester_id: bia.id, addressee_id: ana.id, status: "blocked"})
      assert request(conn, ana, bia.id) |> json_response(403)
    end
  end

  describe "answering" do
    setup %{ana: ana, bia: bia} do
      {:ok, req} = Friendships.send_request(ana, bia.id)
      %{req: req, carla: user("carla")}
    end

    test "only the addressee accepts", %{conn: conn, ana: ana, bia: bia, carla: carla, req: req} do
      assert conn |> as(ana) |> post(~p"/api/friends/requests/#{req.id}/accept") |> json_response(403)
      assert conn |> as(carla) |> post(~p"/api/friends/requests/#{req.id}/accept") |> json_response(403)
      assert conn |> as(bia) |> post(~p"/api/friends/requests/#{Ecto.UUID.generate()}/accept") |> json_response(404)

      assert %{"data" => %{"status" => "accepted"}} =
               conn |> as(bia) |> post(~p"/api/friends/requests/#{req.id}/accept") |> json_response(200)

      assert conn |> as(bia) |> post(~p"/api/friends/requests/#{req.id}/accept") |> json_response(409)
    end

    test "either side cancels a pending request; a stranger can't", %{conn: conn, ana: ana, carla: carla, req: req} do
      assert conn |> as(carla) |> delete(~p"/api/friends/requests/#{req.id}") |> json_response(403)
      assert conn |> as(ana) |> delete(~p"/api/friends/requests/#{req.id}") |> response(204)
      assert conn |> as(ana) |> delete(~p"/api/friends/requests/#{req.id}") |> json_response(404)
    end
  end

  describe "removing a friend" do
    test "by the friend's id; nobody else can", %{conn: conn, ana: ana, bia: bia} do
      :ok = Dissonance.DataCase.befriend(ana, bia)
      carla = user("carla")
      friendship = Friendships.get_friendship(ana.id, bia.id)

      assert conn |> as(carla) |> delete(~p"/api/friends/#{friendship.id}") |> json_response(403)
      assert conn |> as(ana) |> delete(~p"/api/friends/#{bia.id}") |> response(204)
      refute Friendships.friends?(ana.id, bia.id)
      assert conn |> as(ana) |> delete(~p"/api/friends/#{bia.id}") |> json_response(404)
    end
  end

  describe "nudges" do
    test "only between friends, and not to someone who turned them off", %{conn: conn, ana: ana, bia: bia} do
      assert conn |> as(ana) |> post(~p"/api/friends/#{bia.id}/nudge") |> json_response(403)
      assert conn |> as(ana) |> post(~p"/api/friends/#{ana.id}/nudge") |> json_response(403)

      quiet = user("quieta")
      :ok = Dissonance.DataCase.befriend(ana, quiet)
      {:ok, _} = Accounts.update_user(quiet, %{allow_nudges: false})
      assert %{"error" => "nudges_disabled"} = conn |> as(ana) |> post(~p"/api/friends/#{quiet.id}/nudge") |> json_response(403)
    end

    test "a friend gets it; a second one right away waits (with Redis)", %{conn: conn, ana: ana, bia: bia} do
      :ok = Dissonance.DataCase.befriend(ana, bia)
      DissonanceWeb.Endpoint.subscribe("user:#{bia.id}")

      assert conn |> as(ana) |> post(~p"/api/friends/#{bia.id}/nudge") |> response(204)
      assert_receive %Phoenix.Socket.Broadcast{event: "nudge_received", payload: %{fromId: from}}
      assert from == ana.id

      # The cooldown lives in Redis; CI runs without it, and then every nudge goes through.
      if match?({:ok, "PONG"}, Redix.command(:redix, ["PING"])) do
        assert %{"error" => "cooldown", "retryAfter" => s} = conn |> as(ana) |> post(~p"/api/friends/#{bia.id}/nudge") |> json_response(429)
        assert s > 0
      end
    end
  end
end
