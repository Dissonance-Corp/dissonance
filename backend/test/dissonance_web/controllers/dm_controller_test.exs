defmodule DissonanceWeb.DmControllerTest do
  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.DirectMessaging

  defp insert_user(overrides \\ %{}) do
    attrs =
      %{
        email: "user_#{System.unique_integer([:positive])}@example.com",
        google_sub: "sub_#{System.unique_integer([:positive])}",
        display_name: "User #{System.unique_integer([:positive])}"
      }
      |> Map.merge(overrides)

    %User{}
    |> User.changeset(attrs)
    |> Repo.insert!()
  end

  defp authenticated_conn(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)

    conn
    |> init_test_session(%{token: token})
  end

  describe "DM endpoints" do
    test "POST /api/dm opens conversation and GET /api/dm lists it", %{conn: conn} do
      u1 = insert_user()
      u2 = insert_user(%{display_name: "Bob"})
      :ok = Dissonance.DataCase.befriend(u1, u2)

      conn1 =
        conn
        |> authenticated_conn(u1)
        |> post(~p"/api/dm", %{userId: u2.id})

      assert json = json_response(conn1, 201)
      conv_id = json["data"]["id"]
      assert json["data"]["recipient"]["displayName"] == "Bob"
      refute Map.has_key?(json["data"]["recipient"], "email")

      conn2 =
        conn
        |> authenticated_conn(u1)
        |> get(~p"/api/dm")

      assert list_json = json_response(conn2, 200)
      assert length(list_json["data"]) == 1
      assert hd(list_json["data"])["id"] == conv_id
      refute Map.has_key?(hd(list_json["data"])["recipient"], "email")
    end

    test "GET /api/dm/:id/messages and POST /api/dm/:id/messages", %{conn: conn} do
      u1 = insert_user()
      u2 = insert_user()
      :ok = Dissonance.DataCase.befriend(u1, u2)

      {:ok, conv} = DirectMessaging.get_or_create_conversation(u1.id, u2.id)

      conn1 =
        conn
        |> authenticated_conn(u1)
        |> post(~p"/api/dm/#{conv.id}/messages", %{content: "Hello from test"})

      assert json = json_response(conn1, 201)
      assert json["data"]["content"] == "Hello from test"

      conn2 =
        conn
        |> authenticated_conn(u2)
        |> get(~p"/api/dm/#{conv.id}/messages")

      assert list_json = json_response(conn2, 200)
      assert length(list_json["messages"]) == 1
    end

    test "POST /api/dm/:id/messages with reply_to_id returns replyToId, also when listing", %{conn: conn} do
      u1 = insert_user()
      u2 = insert_user()
      :ok = Dissonance.DataCase.befriend(u1, u2)
      {:ok, conv} = DirectMessaging.get_or_create_conversation(u1.id, u2.id)
      {:ok, original} = DirectMessaging.create_message(conv.id, u2, %{content: "Lunch?"})

      sent =
        conn
        |> authenticated_conn(u1)
        |> post(~p"/api/dm/#{conv.id}/messages", %{content: "Sure", reply_to_id: original.id})
        |> json_response(201)

      assert sent["data"]["replyToId"] == original.id

      listed =
        conn
        |> authenticated_conn(u2)
        |> get(~p"/api/dm/#{conv.id}/messages")
        |> json_response(200)

      reply = Enum.find(listed["messages"], &(&1["id"] == sent["data"]["id"]))
      assert reply["replyToId"] == original.id
      assert Enum.find(listed["messages"], &(&1["id"] == original.id))["replyToId"] == nil
    end

    test "POST /api/dm/:id/messages refuses a reply to another conversation's message", %{conn: conn} do
      u1 = insert_user()
      u2 = insert_user()
      u3 = insert_user()
      :ok = Dissonance.DataCase.befriend(u1, u2)
      {:ok, theirs} = DirectMessaging.get_or_create_conversation(u2.id, u3.id)
      {:ok, private} = DirectMessaging.create_message(theirs.id, u2, %{content: "secret"})
      {:ok, mine} = DirectMessaging.get_or_create_conversation(u1.id, u2.id)

      resp =
        conn
        |> authenticated_conn(u1)
        |> post(~p"/api/dm/#{mine.id}/messages", %{content: "hi", reply_to_id: private.id})
        |> json_response(422)

      assert resp["errors"]["reply_to_id"]
    end

    test "POST /api/dm/:id/messages with attachments", %{conn: conn} do
      u1 = insert_user()
      u2 = insert_user()
      :ok = Dissonance.DataCase.befriend(u1, u2)

      {:ok, conv} = DirectMessaging.get_or_create_conversation(u1.id, u2.id)

      attachment = %{
        "id" => Ecto.UUID.generate(),
        "url" => "/uploads/test.png",
        "filename" => "test.png",
        "size" => 1234,
        "contentType" => "image/png"
      }

      conn1 =
        conn
        |> authenticated_conn(u1)
        |> post(~p"/api/dm/#{conv.id}/messages", %{
          content: "Image attachment test",
          attachments: [attachment]
        })

      assert json = json_response(conn1, 201)
      assert json["data"]["content"] == "Image attachment test"
      assert length(json["data"]["attachments"]) == 1

      conn2 =
        conn
        |> authenticated_conn(u2)
        |> get(~p"/api/dm/#{conv.id}/messages")

      assert list_json = json_response(conn2, 200)
      assert length(list_json["messages"]) == 1
      assert length(hd(list_json["messages"])["attachments"]) == 1
    end

    test "POST /api/dm opens by id only: an e-mail says nothing about whether it has an account", %{conn: conn} do
      me = insert_user()
      friend = insert_user()
      stranger = insert_user()
      :ok = Dissonance.DataCase.befriend(me, friend)

      for target <- [friend.email, stranger.email, "nobody_#{System.unique_integer([:positive])}@example.com"] do
        assert %{"error" => "User not found"} =
                 conn |> authenticated_conn(me) |> post(~p"/api/dm", %{email: target}) |> json_response(404)

        assert %{"error" => "User not found"} =
                 build_conn() |> authenticated_conn(me) |> post(~p"/api/dm", %{target: target}) |> json_response(404)
      end

      assert build_conn() |> authenticated_conn(me) |> post(~p"/api/dm", %{userId: "not-an-id"}) |> json_response(404)
      assert build_conn() |> authenticated_conn(me) |> post(~p"/api/dm", %{userId: friend.id}) |> json_response(201)
    end

    test "stranger cannot read DM messages", %{conn: conn} do
      u1 = insert_user()
      u2 = insert_user()
      stranger = insert_user()

      {:ok, conv} = DirectMessaging.get_or_create_conversation(u1.id, u2.id)

      conn =
        conn
        |> authenticated_conn(stranger)
        |> get(~p"/api/dm/#{conv.id}/messages")

      assert json_response(conn, 403)
    end
  end
end
