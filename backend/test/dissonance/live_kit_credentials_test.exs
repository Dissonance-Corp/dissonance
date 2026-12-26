defmodule Dissonance.LiveKit.CredentialsTest do
  # Not async: reads and changes environment variables and application config.
  use ExUnit.Case, async: false

  alias Dissonance.LiveKit.Credentials

  @good_secret String.duplicate("a1", 16)
  @vars ~w(LIVEKIT_API_KEY LIVEKIT_API_SECRET)

  setup do
    saved = Map.new(@vars, &{&1, System.get_env(&1)})
    required = Application.get_env(:dissonance, :require_livekit_credentials)

    on_exit(fn ->
      Enum.each(saved, fn
        {k, nil} -> System.delete_env(k)
        {k, v} -> System.put_env(k, v)
      end)

      if is_nil(required),
        do: Application.delete_env(:dissonance, :require_livekit_credentials),
        else: Application.put_env(:dissonance, :require_livekit_credentials, required)
    end)

    :ok
  end

  describe "problems/2" do
    test "a server's own pair with a long secret is fine" do
      assert Credentials.problems("APIabc123", @good_secret) == []
    end

    test "missing, development or short values are each named, never shown" do
      assert ["LIVEKIT_API_KEY is not set", "LIVEKIT_API_SECRET is not set"] = Credentials.problems(nil, "")
      assert [msg] = Credentials.problems("devkey", @good_secret)
      assert msg =~ "development key"
      assert [msg] = Credentials.problems("APIabc123", "secret")
      assert msg =~ "development secret"
      assert [msg] = Credentials.problems("APIabc123", "short-but-not-default")
      assert msg =~ "shorter than 32 bytes"
      refute msg =~ "short-but-not-default"
    end
  end

  describe "check!/0" do
    test "in production, the development pair stops the start" do
      Application.put_env(:dissonance, :require_livekit_credentials, true)
      System.delete_env("LIVEKIT_API_KEY")
      System.delete_env("LIVEKIT_API_SECRET")
      assert_raise RuntimeError, ~r/LIVEKIT_API_KEY is not set/, &Credentials.check!/0

      System.put_env("LIVEKIT_API_KEY", "devkey")
      System.put_env("LIVEKIT_API_SECRET", "secret")
      assert_raise RuntimeError, ~r/development key.*development secret/s, &Credentials.check!/0
    end

    test "in production, a real pair starts" do
      Application.put_env(:dissonance, :require_livekit_credentials, true)
      System.put_env("LIVEKIT_API_KEY", "APIabc123")
      System.put_env("LIVEKIT_API_SECRET", @good_secret)
      assert Credentials.check!() == :ok
    end

    test "outside production the development pair is the fallback" do
      Application.delete_env(:dissonance, :require_livekit_credentials)
      System.delete_env("LIVEKIT_API_KEY")
      System.delete_env("LIVEKIT_API_SECRET")
      assert Credentials.check!() == :ok
      assert {Credentials.key(), Credentials.secret()} == {"devkey", "secret"}
    end
  end
end
