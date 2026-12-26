defmodule Dissonance.LiveKit.Credentials do
  @moduledoc """
  The LiveKit API key and secret (`LIVEKIT_API_KEY`, `LIVEKIT_API_SECRET`): every token the
  backend signs for a call (voice, Cast viewer, room admin) uses them.

  In development they fall back to LiveKit's own dev pair (`devkey` / `secret`, the same
  `compose.yaml` gives the LiveKit container). In production that fallback would let anyone
  sign a token and join any call unseen (`/rtc` and `/twirp` are public), so
  `check!/0` stops the backend from starting with a missing, default or short secret
  (`config :dissonance, :require_livekit_credentials, true` in `config/prod.exs`).
  """

  @dev_key "devkey"
  @dev_secret "secret"
  @min_secret_bytes 32

  @doc "The API key (`devkey` when unset)."
  def key, do: env("LIVEKIT_API_KEY") || @dev_key

  @doc "The API secret (`secret` when unset)."
  def secret, do: env("LIVEKIT_API_SECRET") || @dev_secret

  @doc """
  What is wrong with a key/secret pair for production, as sentences (empty when nothing is).
  Never includes the values themselves.
  """
  def problems(key, secret) do
    [
      key in [nil, ""] && "LIVEKIT_API_KEY is not set",
      key == @dev_key && "LIVEKIT_API_KEY is LiveKit's development key (devkey)",
      secret in [nil, ""] && "LIVEKIT_API_SECRET is not set",
      secret == @dev_secret && "LIVEKIT_API_SECRET is LiveKit's development secret",
      is_binary(secret) and secret not in ["", @dev_secret] and byte_size(secret) < @min_secret_bytes &&
        "LIVEKIT_API_SECRET is shorter than #{@min_secret_bytes} bytes"
    ]
    |> Enum.filter(&is_binary/1)
  end

  @doc """
  Raises when production requires real credentials and these are not. Called once when the
  application starts.
  """
  def check! do
    if Application.get_env(:dissonance, :require_livekit_credentials, false) do
      case problems(env("LIVEKIT_API_KEY"), env("LIVEKIT_API_SECRET")) do
        [] ->
          :ok

        problems ->
          raise """
          LiveKit credentials are not safe for production: #{Enum.join(problems, "; ")}.
          Set LIVEKIT_API_KEY and LIVEKIT_API_SECRET to a pair of this server's own (the same pair
          LiveKit gets in LIVEKIT_KEYS). Generate the secret with: openssl rand -hex 32
          """
      end
    else
      :ok
    end
  end

  defp env(name) do
    case System.get_env(name) do
      value when value in [nil, ""] -> nil
      value -> value
    end
  end
end
