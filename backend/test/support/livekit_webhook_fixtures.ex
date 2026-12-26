defmodule Dissonance.LiveKitWebhookFixtures do
  @moduledoc "Signs a webhook body the way LiveKit does (HS256 token over the body's SHA-256)."

  @doc "Options: `:iss`, `:secret`, `:exp`, `:signed_body` (sign another body: a tampered request)."
  def sign(body, opts \\ []) do
    now = System.system_time(:second)

    claims = %{
      "iss" => Keyword.get(opts, :iss, System.get_env("LIVEKIT_API_KEY", "devkey")),
      "nbf" => now - 5,
      "exp" => Keyword.get(opts, :exp, now + 300),
      "sha256" => Base.encode64(:crypto.hash(:sha256, Keyword.get(opts, :signed_body, body)))
    }

    secret = Keyword.get(opts, :secret, System.get_env("LIVEKIT_API_SECRET", "secret"))
    h = Base.url_encode64(Jason.encode!(%{"alg" => "HS256", "typ" => "JWT"}), padding: false)
    p = Base.url_encode64(Jason.encode!(claims), padding: false)
    sig = :crypto.mac(:hmac, :sha256, secret, h <> "." <> p) |> Base.url_encode64(padding: false)
    h <> "." <> p <> "." <> sig
  end
end
