defmodule DissonanceWeb.ClipPlanTest do
  @moduledoc """
  A clip of a live sent through the channel's socket is refused where the server's plan has
  no clips, by the plan the server has at that moment (docs/hosting-plans.md).
  """
  use ExUnit.Case, async: false

  import Phoenix.ChannelTest
  alias Dissonance.Repo
  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.{Channels, Plans, Servers}
  alias DissonanceWeb.UserSocket

  @endpoint DissonanceWeb.Endpoint

  setup do
    :ok = Ecto.Adapters.SQL.Sandbox.checkout(Repo)
    Ecto.Adapters.SQL.Sandbox.mode(Repo, {:shared, self()})

    before = Application.get_env(:dissonance, Plans)
    Application.put_env(:dissonance, Plans, billing: true)

    on_exit(fn ->
      if before,
        do: Application.put_env(:dissonance, Plans, before),
        else: Application.delete_env(:dissonance, Plans)
    end)

    n = System.unique_integer([:positive])

    owner =
      %User{}
      |> User.changeset(%{
        email: "clip_#{n}@example.com",
        google_sub: "clip_sub_#{n}",
        display_name: "Dona"
      })
      |> Repo.insert!()

    {:ok, server} = Servers.create_server(owner, %{name: "Casa"})
    [channel] = Channels.list_channels(server)

    {:ok, {token, _}} = Accounts.create_session(owner)
    {:ok, socket} = connect(UserSocket, %{"token" => token})
    {:ok, _, joined} = subscribe_and_join(socket, "channel:#{channel.id}", %{})

    %{server: server, socket: joined}
  end

  defp clip do
    id = Ecto.UUID.generate()

    %{
      "id" => id,
      "url" => "/uploads/#{id}.webm",
      "filename" => "clipe.webm",
      "size" => 4,
      "content_type" => "video/webm",
      "expires" => "1d"
    }
  end

  test "refused on the free plan, accepted once the server is paid", %{
    server: server,
    socket: socket
  } do
    ref = push(socket, "new_message", %{"content" => "🎬 Clipe", "attachments" => [clip()]})
    assert_reply ref, :error, %{reason: "plan_limit", limit: "clips", max: nil}

    # The socket was joined while the server was free: the plan is read again.
    {:ok, _} = Plans.set_plan(server, "paid", 5)

    ref = push(socket, "new_message", %{"content" => "🎬 Clipe", "attachments" => [clip()]})
    assert_reply ref, :ok, _
  end
end
