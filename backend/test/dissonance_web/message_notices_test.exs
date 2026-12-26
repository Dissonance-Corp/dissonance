defmodule DissonanceWeb.MessageNoticesTest do
  @moduledoc "`new_server_message` says, to each person, whether it mentions them or replies to them."
  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User

  defp user!(name) do
    n = System.unique_integer([:positive])

    Repo.insert!(%User{
      username: "#{name}#{n}",
      email: "#{name}#{n}@example.com",
      display_name: String.capitalize(name)
    })
  end

  defp as(user) do
    {:ok, {token, _}} = Accounts.create_session(user)
    build_conn() |> init_test_session(%{token: token})
  end

  defp notice_for(user) do
    id = user.id

    assert_receive %Phoenix.Socket.Broadcast{
      topic: "user:" <> ^id,
      event: "new_server_message",
      payload: payload
    }

    payload
  end

  setup do
    bruno = user!("bruno")
    ana = user!("ana")
    carla = user!("carla")
    {:ok, server} = Dissonance.Servers.create_server(bruno, %{name: "Shared"})
    channel = hd(Dissonance.Channels.list_channels(server))
    {:ok, _} = Dissonance.Servers.add_member(server, ana)
    {:ok, _} = Dissonance.Servers.add_member(server, carla)
    DissonanceWeb.Endpoint.subscribe("user:#{ana.id}")
    DissonanceWeb.Endpoint.subscribe("user:#{carla.id}")
    %{bruno: bruno, ana: ana, carla: carla, channel: channel}
  end

  test "a mention is flagged only for the person mentioned", %{
    bruno: bruno,
    ana: ana,
    carla: carla,
    channel: channel
  } do
    as(bruno)
    |> post("/api/channels/#{channel.id}/messages", %{content: "@Ana olha isso"})
    |> json_response(201)

    assert %{mentioned: true, repliedTo: false} = notice_for(ana)
    assert %{mentioned: false, repliedTo: false} = notice_for(carla)
  end

  test "@everyone is a mention for everyone", %{
    bruno: bruno,
    ana: ana,
    carla: carla,
    channel: channel
  } do
    as(bruno)
    |> post("/api/channels/#{channel.id}/messages", %{content: "@everyone reunião"})
    |> json_response(201)

    assert %{mentioned: true} = notice_for(ana)
    assert %{mentioned: true} = notice_for(carla)
  end

  test "a reply is flagged for the author of the message replied to", %{
    bruno: bruno,
    ana: ana,
    carla: carla,
    channel: channel
  } do
    %{"message" => %{"id" => original}} =
      as(ana)
      |> post("/api/channels/#{channel.id}/messages", %{content: "alguém?"})
      |> json_response(201)

    # Carla heard Ana's message; start clean.
    assert %{repliedTo: false} = notice_for(carla)

    as(bruno)
    |> post("/api/channels/#{channel.id}/messages", %{content: "eu", reply_to_id: original})
    |> json_response(201)

    assert %{repliedTo: true, mentioned: false} = notice_for(ana)
    assert %{repliedTo: false} = notice_for(carla)
  end

  test "a message without text (only a file) is no mention" do
    assert %{} == Dissonance.MessageNotices.flags([], %{content: nil, reply_to_id: nil})
    ana = user!("ana")

    assert %{mentioned: false, repliedTo: false} =
             Dissonance.MessageNotices.flags([ana.id], %{content: nil, reply_to_id: nil})
             |> Dissonance.MessageNotices.for_user(ana.id)
  end
end
