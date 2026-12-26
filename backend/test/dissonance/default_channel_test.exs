defmodule Dissonance.DefaultChannelTest do
  use Dissonance.DataCase, async: true

  alias Dissonance.Accounts.User
  alias Dissonance.{Channels, Servers}

  defp insert_user do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "default_#{n}@example.com",
      google_sub: "default_sub_#{n}",
      display_name: "Dono"
    })
    |> Repo.insert!()
  end

  setup do
    {:ok, server} = Servers.create_server(insert_user(), %{name: "Casa"})
    [geral] = Channels.list_channels(server)
    %{server: server, geral: geral}
  end

  test "a new server starts with the default geral text channel", %{geral: geral} do
    assert %{name: "geral", type: "text", is_default: true} = geral
  end

  test "the default channel cannot be deleted", %{server: server, geral: geral} do
    assert {:error, :default_channel} = Channels.delete_channel(geral)
    assert [_] = Channels.list_channels(server)
  end

  test "the default channel cannot be renamed but keeps other settings editable", %{geral: geral} do
    assert {:error, changeset} = Channels.update_channel(geral, %{"name" => "outro"})
    assert {"default_channel", _} = changeset.errors[:name]

    assert {:ok, %{topic: "boas-vindas"}} = Channels.update_channel(geral, %{"topic" => "boas-vindas"})
  end

  test "other channels are never default and can be deleted", %{server: server} do
    {:ok, other} = Channels.create_channel(server, %{name: "musica", type: "text"})
    refute other.is_default
    assert {:ok, _} = Channels.delete_channel(other)
  end
end
