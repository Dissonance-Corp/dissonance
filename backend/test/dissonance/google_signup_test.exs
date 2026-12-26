defmodule Dissonance.GoogleSignupTest do
  @moduledoc """
  A new Google account follows the same rule as a new password account.

  Before, any Google account got in even when registration was by invite only (the
  password form asked for an invite; the Google button didn't).
  """
  # Not async: cases flip the REGISTRATION env var.
  use Dissonance.DataCase, async: false

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User

  setup do
    System.delete_env("REGISTRATION")
    on_exit(fn -> System.delete_env("REGISTRATION") end)

    # Someone already signed up: no longer the very first account.
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "first_#{n}@example.com", google_sub: "first_sub_#{n}", display_name: "First"})
    |> Repo.insert!()

    :ok
  end

  defp profile(email), do: %{google_sub: "sub_#{System.unique_integer([:positive])}", email: email, display_name: "Nova"}

  test "by invite (the default), a stranger's Google account is refused" do
    assert {:error, :registration_closed} = Accounts.find_or_create_user(profile("stranger@example.com"))
    refute Accounts.get_user_by_email("stranger@example.com")
  end

  test "closed, too" do
    System.put_env("REGISTRATION", "closed")
    assert {:error, :registration_closed} = Accounts.find_or_create_user(profile("stranger@example.com"))
  end

  test "an email the admins allowed gets in" do
    Accounts.allow_email("Convidada@Example.com")
    assert {:ok, %User{email: "convidada@example.com"}} = Accounts.find_or_create_user(profile("convidada@example.com"))
  end

  test "open registration lets anyone in" do
    System.put_env("REGISTRATION", "open")
    assert {:ok, %User{}} = Accounts.find_or_create_user(profile("anyone@example.com"))
  end

  # The first account is the server's owner: it comes with the setup code from the log (a
  # password account) or is FIRST_ADMIN_EMAIL, in every mode.
  test "open registration still keeps a Google account from being the very first" do
    System.put_env("REGISTRATION", "open")
    Repo.delete_all(User)

    assert {:error, :registration_closed} = Accounts.find_or_create_user(profile("anyone@example.com"))
    assert Accounts.bootstrap?()
  end

  test "an existing account always signs in" do
    {:ok, user} =
      %User{}
      |> User.changeset(%{email: "velha@example.com", google_sub: "velha_sub", display_name: "Velha"})
      |> Repo.insert()

    assert {:ok, %User{id: id}} = Accounts.find_or_create_user(%{profile(user.email) | google_sub: "velha_sub"})
    assert id == user.id
  end
end
