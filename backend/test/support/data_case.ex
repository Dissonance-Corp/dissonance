defmodule Dissonance.DataCase do
  @moduledoc """
  This module defines the setup for tests requiring access to the
  application's data layer.
  """

  use ExUnit.CaseTemplate

  using do
    quote do
      alias Dissonance.Repo
      import Ecto
      import Ecto.Changeset
      import Ecto.Query
      import Dissonance.DataCase
    end
  end

  setup tags do
    setup_sandbox(tags)
    :ok
  end

  def setup_sandbox(tags) do
    pid = Ecto.Adapters.SQL.Sandbox.start_owner!(Dissonance.Repo, shared: not tags[:async])
    on_exit(fn -> Ecto.Adapters.SQL.Sandbox.stop_owner(pid) end)
  end

  @doc """
  A server owned by `owner` with a voice channel (`id` when given), for presence tests:
  the room in `update_voice_channel` must be one the user may join. Returns the channel.
  """
  def voice_room(owner, id \\ nil) do
    {:ok, server} = Dissonance.Servers.create_server(owner, %{name: "Sala #{System.unique_integer([:positive])}"})

    %Dissonance.Channels.Channel{id: id || Ecto.UUID.generate(), server_id: server.id, name: "voz", type: "voice"}
    |> Dissonance.Repo.insert!()
  end

  @doc "Makes two users friends (direct messages need it)."
  def befriend(a, b) do
    {:ok, request} = Dissonance.Friendships.send_request(a, b.id)
    {:ok, _} = Dissonance.Friendships.accept_request(b, request.id)
    :ok
  end
end
