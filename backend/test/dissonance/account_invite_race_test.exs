defmodule Dissonance.AccountInviteRaceTest do
  @moduledoc """
  A single-use invite under real concurrency. The usual sandbox hands every process
  the same connection, where `FOR UPDATE` can never block; here the sandbox is
  switched off (`:auto`), each task gets its own connection and the rows are
  committed, then deleted at the end.
  """
  use ExUnit.Case, async: false

  import Ecto.Query, only: [from: 2]

  alias Dissonance.{Accounts, Repo, Servers}
  alias Dissonance.Accounts.{AccountInvite, User}

  setup do
    Ecto.Adapters.SQL.Sandbox.mode(Repo, :auto)
    tag = "race#{System.unique_integer([:positive])}"

    on_exit(fn ->
      Repo.delete_all(from(i in AccountInvite, where: like(i.note, ^"#{tag}%")))
      Repo.delete_all(from(u in User, where: like(u.username, ^"#{tag}%")))
      Repo.delete_all(from(u in User, where: like(u.email, ^"#{tag}%")))
      Ecto.Adapters.SQL.Sandbox.mode(Repo, :manual)
    end)

    # Someone already exists, so the first-account exception (no invite) doesn't apply.
    admin =
      %User{}
      |> User.changeset(%{email: "#{tag}@example.com", google_sub: tag, display_name: "Admin"})
      |> Repo.insert!()
      |> Ecto.Changeset.change(role: "admin")
      |> Repo.update!()
      |> Dissonance.TeamFixtures.team_ready()

    %{admin: admin, tag: tag}
  end

  defp attempts(code, tag, n) do
    1..n
    |> Task.async_stream(
      fn i ->
        Accounts.register_with_password(%{
          "username" => "#{tag}_#{i}",
          "password" => "long enough pw",
          "invite_code" => code
        })
      end,
      max_concurrency: n,
      timeout: 60_000
    )
    |> Enum.map(fn {:ok, r} -> r end)
  end

  test "ten simultaneous sign-ups with one single-use code: exactly one account", %{
    admin: admin,
    tag: tag
  } do
    {:ok, invite} = Accounts.create_account_invite(admin, %{"note" => tag})

    results = attempts(invite.code, tag, 10)

    assert Enum.count(results, &match?({:ok, _}, &1)) == 1
    assert Enum.count(results, &(&1 == {:error, :invite_used_up})) == 9

    spent = Repo.get!(AccountInvite, invite.id)
    assert spent.uses == 1
    assert spent.used_by_id
    assert spent.used_at
    assert Repo.aggregate(from(u in User, where: like(u.username, ^"#{tag}_%")), :count) == 1
  end

  test "a server's single-use invite: exactly one account, and nobody else left behind", %{admin: admin, tag: tag} do
    System.put_env("SERVER_INVITE_SIGNUP", "on")
    {:ok, server} = Servers.create_server(admin, %{name: tag})

    on_exit(fn ->
      System.delete_env("SERVER_INVITE_SIGNUP")
      Repo.delete_all(from(s in Servers.Server, where: s.id == ^server.id))
    end)

    {:ok, invite} = Servers.create_invite(server, admin, max_uses: 1)

    results = attempts(invite.code, tag, 10)

    assert Enum.count(results, &match?({:ok, _, _}, &1)) == 1
    assert Enum.count(results, &(&1 == {:error, :invite_used_up})) == 9
    assert Servers.get_invite_by_code(invite.code).uses == 1
    assert Repo.aggregate(from(u in User, where: like(u.username, ^"#{tag}_%")), :count) == 1
  end

  test "ten people already here and a single-use invite: exactly one joins", %{admin: admin, tag: tag} do
    {:ok, server} = Servers.create_server(admin, %{name: tag})
    on_exit(fn -> Repo.delete_all(from(s in Servers.Server, where: s.id == ^server.id)) end)
    {:ok, invite} = Servers.create_invite(server, admin, max_uses: 1)

    people =
      for i <- 1..10 do
        %User{}
        |> User.changeset(%{email: "#{tag}-#{i}@example.com", google_sub: "#{tag}-#{i}", display_name: "P#{i}"})
        |> Repo.insert!()
      end

    results =
      people
      |> Task.async_stream(&Servers.consume_invite(invite.code, &1), max_concurrency: 10, timeout: 60_000)
      |> Enum.map(fn {:ok, r} -> r end)

    assert Enum.count(results, &match?({:ok, _}, &1)) == 1
    assert Servers.get_invite_by_code(invite.code).uses == 1
  end

  test "an invite for three never lets a fourth in", %{admin: admin, tag: tag} do
    {:ok, invite} = Accounts.create_account_invite(admin, %{"max_uses" => 3, "note" => tag})

    results = attempts(invite.code, tag, 8)

    assert Enum.count(results, &match?({:ok, _}, &1)) == 3
    assert Repo.get!(AccountInvite, invite.id).uses == 3
    assert Repo.aggregate(from(u in User, where: like(u.username, ^"#{tag}_%")), :count) == 3
  end
end
