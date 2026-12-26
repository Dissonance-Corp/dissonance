defmodule DissonanceWeb.LogFilterTest do
  # Not async: changes and captures the global logger.
  use DissonanceWeb.ConnCase, async: false

  import ExUnit.CaptureLog
  require Phoenix.ChannelTest

  require Logger

  alias Dissonance.{Accounts, Repo}
  alias Dissonance.Accounts.User

  test "secrets in request and socket params are filtered" do
    filtered =
      Phoenix.Logger.filter_values(%{
        "token" => "t",
        "launch_token" => "lt",
        "password" => "p",
        "code" => "c",
        "code_verifier" => "v",
        "challenge" => "ch",
        "device" => "d",
        "vsn" => "2.0.0"
      })

    assert filtered["vsn"] == "2.0.0"

    for {key, value} <- filtered, key != "vsn" do
      assert value == "[FILTERED]", "#{key} is not filtered"
    end
  end

  test "a native socket connection does not log its session token" do
    n = System.unique_integer([:positive])

    user =
      %User{}
      |> User.changeset(%{
        email: "log#{n}@example.com",
        google_sub: "log_sub_#{n}",
        display_name: "Ana"
      })
      |> Repo.insert!()

    {:ok, {token, _}} = Accounts.create_session(user)

    # Tests log at :warning; the connection line is :info, as in production.
    previous = Logger.level()
    Logger.configure(level: :info)
    on_exit(fn -> Logger.configure(level: previous) end)

    log =
      capture_log([level: :info], fn ->
        assert {:ok, _} =
                 Phoenix.ChannelTest.connect(DissonanceWeb.UserSocket, %{"token" => token})
      end)

    # The line is there (so the check below means something), without the token.
    assert log =~ "CONNECTED TO DissonanceWeb.UserSocket"
    assert log =~ "[FILTERED]"
    refute log =~ token
  end
end
