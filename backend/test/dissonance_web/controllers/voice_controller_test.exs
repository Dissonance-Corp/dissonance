defmodule DissonanceWeb.VoiceControllerTest do
  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.Servers
  alias Dissonance.Channels
  alias Dissonance.Push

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

  describe "POST /api/channels/:channel_id/voice/token" do
    test "returns token for authorized member", %{conn: conn} do
      owner = insert_user()
      {:ok, server} = Servers.create_server(owner, %{name: "Voice Server"})
      {:ok, channel} = Channels.create_channel(server, %{name: "Lounge", type: "voice"})

      conn =
        conn
        |> authenticated_conn(owner)
        |> post(~p"/api/channels/#{channel.id}/voice/token")

      assert json = json_response(conn, 200)
      assert is_binary(json["data"]["token"])
      assert json["data"]["room"] == channel.id
    end

    test "returns 400 for text channel", %{conn: conn} do
      owner = insert_user()
      {:ok, server} = Servers.create_server(owner, %{name: "Text Server"})
      {:ok, channel} = Channels.create_channel(server, %{name: "general", type: "text"})

      conn =
        conn
        |> authenticated_conn(owner)
        |> post(~p"/api/channels/#{channel.id}/voice/token")

      assert json_response(conn, 400)
    end
  end

  describe "joining a voice channel" do
    test "tells nobody: no voice_started, no push", %{conn: conn} do
      owner = insert_user(%{display_name: "Dona"})
      friend = insert_user(%{display_name: "Amigo"})
      {:ok, server} = Servers.create_server(owner, %{name: "Servidor"})
      {:ok, channel} = Channels.create_channel(server, %{name: "Sala", type: "voice"})
      {:ok, _} = Servers.add_member(server, friend)
      {:ok, _} = Push.register_token(friend, "fcm-token-voice-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
      DissonanceWeb.Endpoint.subscribe("user:#{friend.id}")

      conn |> authenticated_conn(owner) |> post(~p"/api/channels/#{channel.id}/voice/token") |> json_response(200)

      refute_receive %Phoenix.Socket.Broadcast{event: "voice_started"}, 100
      refute_received {:push, _}
    end
  end
end
