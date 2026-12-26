defmodule Dissonance.Federation.Guests do
  @moduledoc """
  Guests: a person signs in to a server on another instance with the account they have
  (docs/federation.md section 7).

  **Home side** (`identity_token/2`): the person's own instance signs a small token (a JWT,
  EdDSA with the instance key) that names them and the instance they are going to, valid for two
  minutes and once. It remembers which instances it gave tokens for
  (`federation_guest_grants`): the apps' list of connected instances, and where to send "end
  this person's sessions" (`revoke_remote/1`).

  **Visited side** (`sign_in/2`): checks the token (an instance it talks to, the key it
  remembers, for this instance, recent, never used), finds or creates the guest account of that
  (domain, account id), and opens a session of 24 hours. The app renews it the same way
  before it ends, so an account suspended or signed out at home loses its guest sessions within
  a day even if no message between the instances arrives; the home's notice
  (`guest.revoke`) is the fast path.

  A guest account is an ordinary account row with a home domain: roles, bans, timeouts, mentions
  and voice work unchanged. It has no password, e-mail or two-factor, and what it may not do on
  this instance is `DissonanceWeb.GuestGuard`'s list.
  """

  import Ecto.Query
  require Logger

  alias Dissonance.{Accounts, Repo}
  alias Dissonance.Accounts.User
  alias Dissonance.Federation
  alias Dissonance.Federation.{Cards, Inbox, Keys, Outbox, Peers}

  @token_seconds 120
  # A token older than this is refused even if its `exp` says otherwise.
  @max_lifetime 300
  @clock_skew 60
  @session_seconds 24 * 3600

  def session_seconds, do: @session_seconds

  @doc "Whether this instance takes guests now (federation on, and not turned off for guests)."
  def accepting?, do: Federation.enabled?() and Federation.config(:guests, true) != false

  # ---------------------------------------------------------------------------
  # Home side
  # ---------------------------------------------------------------------------

  @doc """
  A token that lets `user` sign in to `audience` as a guest. `{:ok, token, expires_at}` or
  `{:error, :federation_off | :invalid_domain | :self | :not_allowed | :guest}`.
  """
  def identity_token(%User{} = user, audience) do
    with true <- Federation.enabled?() || {:error, :federation_off},
         true <- not User.guest?(user) || {:error, :guest},
         {:ok, domain} <- normalize(audience),
         true <- domain != Federation.domain() || {:error, :self},
         true <- Peers.allowed?(domain) || {:error, :not_allowed} do
      now = System.os_time(:second)
      {key_id, sign} = Keys.signer()

      claims =
        %{
          "iss" => Federation.domain(),
          "aud" => domain,
          "sub" => user.id,
          "use" => "guest",
          "jti" => :crypto.strong_rand_bytes(18) |> Base.url_encode64(padding: false),
          "iat" => now,
          "exp" => now + @token_seconds,
          "username" => user.username,
          "displayName" => user.display_name,
          "avatar" => Cards.avatar_url(user)
        }
        |> Map.reject(fn {_, v} -> is_nil(v) end)

      grant!(user, domain)

      {:ok, encode(%{"alg" => "EdDSA", "typ" => "JWT", "kid" => key_id}, claims, sign),
       DateTime.from_unix!(now + @token_seconds)}
    end
  end

  @doc "The instances `user` connected to (gave a token for), most recent first."
  # Each with the instance's name and web app (from its card), for the web's rail.
  def connections(%User{id: user_id}) do
    from(g in "federation_guest_grants",
      where: g.user_id == type(^user_id, :binary_id),
      order_by: [desc: g.last_issued_at],
      # `notify`: mentions there notify them (Dissonance.Federation.Notify).
      select: %{domain: g.domain, lastIssuedAt: g.last_issued_at, notify: g.notify}
    )
    |> Repo.all()
    |> Enum.map(fn c ->
      peer = Peers.get(c.domain)
      Map.merge(c, %{name: peer && peer.card && peer.card["name"], web: Peers.web_of(c.domain)})
    end)
  end

  @doc """
  Tells every instance `user` connected to that their guest sessions end now (the account was
  suspended, its access revoked, or it signed out everywhere). Queued, so it reaches an instance
  that is down when it comes back. Does nothing while federation is off.
  """
  def revoke_remote(user_id) when is_binary(user_id) do
    if Federation.enabled?() do
      from(g in "federation_guest_grants",
        where: g.user_id == type(^user_id, :binary_id),
        select: g.domain
      )
      |> Repo.all()
      |> Enum.each(&Outbox.enqueue(&1, "guest.revoke", %{"account" => user_id}))
    end

    :ok
  end

  def revoke_remote(_), do: :ok

  defp grant!(user, domain) do
    Repo.insert_all(
      "federation_guest_grants",
      [
        %{
          user_id: Ecto.UUID.dump!(user.id),
          domain: domain,
          last_issued_at: DateTime.utc_now() |> DateTime.truncate(:second)
        }
      ],
      on_conflict: {:replace, [:last_issued_at]},
      conflict_target: [:user_id, :domain]
    )
  end

  defp person(claims),
    do: %{
      "id" => claims["sub"],
      "username" => claims["username"],
      "displayName" => claims["displayName"],
      "avatar" => claims["avatar"]
    }

  # ---------------------------------------------------------------------------
  # Visited side
  # ---------------------------------------------------------------------------

  @doc """
  Signs in a guest with an identity token from their home instance. `opts`: `user_agent`,
  `ip_address` for the session. `{:ok, session_token, user, expires_at}` or `{:error, reason}`.
  """
  def sign_in(token, opts \\ [])

  def sign_in(token, opts) when is_binary(token) do
    with true <- accepting?() || {:error, :not_accepting},
         {:ok, header, claims, signed, signature} <- decode(token),
         {:ok, iss} <- issuer(claims),
         true <- Peers.allowed?(iss) || {:error, :not_allowed},
         :ok <- check_claims(claims),
         {:ok, public_key} <- Peers.public_key(iss, header["kid"]),
         true <- Keys.valid?(signed, signature, public_key) || {:error, :bad_signature},
         :ok <- Inbox.claim_nonce(iss, "jti:" <> claims["jti"]) |> used_as(:replayed),
         {:ok, user} <- Cards.upsert(iss, person(claims)),
         {:ok, {raw, session}} <-
           Accounts.create_session(user, Keyword.put(opts, :max_age, @session_seconds)) do
      Cards.copy_avatar(user, claims["avatar"])
      {:ok, raw, user, session.expires_at}
    else
      {:error, :suspended} -> {:error, :suspended}
      {:error, %Ecto.Changeset{}} -> {:error, :invalid}
      {:error, _} = error -> error
    end
  end

  def sign_in(_, _), do: {:error, :invalid}

  @doc "Ends every session of the guest `account` of `domain` (the home's `guest.revoke`)."
  def revoke_local(domain, account) when is_binary(domain) and is_binary(account) do
    case Repo.get_by(User, home_domain: domain, home_user_id: account) do
      nil -> :ok
      user -> Accounts.delete_all_user_sessions(user)
    end

    :ok
  end

  @doc false
  # Inbox handler for "guest.revoke".
  def handle_revoke(domain, %{"account" => account}) when is_binary(account) do
    revoke_local(domain, account)
  end

  def handle_revoke(_domain, _body), do: {:error, :invalid}

  defp used_as(:ok, _), do: :ok
  defp used_as(:used, reason), do: {:error, reason}

  defp issuer(%{"iss" => iss}) when is_binary(iss) do
    case Federation.normalize_domain(iss) do
      {:ok, ^iss} -> if iss == Federation.domain(), do: {:error, :self}, else: {:ok, iss}
      _ -> {:error, :invalid}
    end
  end

  defp issuer(_), do: {:error, :invalid}

  @doc false
  # The claims a visited instance checks (public for the protocol's cases,
  # design/federation/identity-token.json, which give `now`).
  def check_claims(claims, now \\ System.os_time(:second)) do
    cond do
      claims["use"] != "guest" ->
        {:error, :invalid}

      claims["aud"] != Federation.domain() ->
        {:error, :wrong_audience}

      not (is_integer(claims["iat"]) and is_integer(claims["exp"])) ->
        {:error, :invalid}

      claims["exp"] <= now ->
        {:error, :expired}

      claims["iat"] > now + @clock_skew ->
        {:error, :from_the_future}

      claims["exp"] - claims["iat"] > @max_lifetime ->
        {:error, :invalid}

      not (is_binary(claims["jti"]) and byte_size(claims["jti"]) in 16..64) ->
        {:error, :invalid}

      not (is_binary(claims["sub"]) and byte_size(claims["sub"]) in 1..64) ->
        {:error, :invalid}

      not (is_binary(claims["username"]) and
               Regex.match?(~r/\A[a-z0-9_.]{3,32}\z/, claims["username"])) ->
        {:error, :invalid}

      not (is_nil(claims["displayName"]) or
               (is_binary(claims["displayName"]) and String.length(claims["displayName"]) <= 100)) ->
        {:error, :invalid}

      not (is_nil(claims["avatar"]) or is_binary(claims["avatar"])) ->
        {:error, :invalid}

      true ->
        :ok
    end
  end

  # ---------------------------------------------------------------------------
  # The token (a JWT, EdDSA)
  # ---------------------------------------------------------------------------

  defp encode(header, claims, sign) do
    signed = b64(Jason.encode!(header)) <> "." <> b64(Jason.encode!(claims))
    signed <> "." <> b64(sign.(signed))
  end

  defp decode(token) do
    with [h, c, s] <- String.split(token, "."),
         true <- byte_size(token) <= 4096,
         {:ok, header_json} <- Base.url_decode64(h, padding: false),
         {:ok, %{"alg" => "EdDSA", "kid" => kid} = header} when is_binary(kid) <-
           Jason.decode(header_json),
         {:ok, claims_json} <- Base.url_decode64(c, padding: false),
         {:ok, %{} = claims} <- Jason.decode(claims_json),
         {:ok, signature} <- Base.url_decode64(s, padding: false) do
      {:ok, header, claims, h <> "." <> c, signature}
    else
      _ -> {:error, :invalid}
    end
  end

  defp b64(bytes), do: Base.url_encode64(bytes, padding: false)

  # The audience: a domain, or the host of its web app (what an invite link carries).
  defp normalize(domain) do
    case is_binary(domain) && Peers.resolve(domain) do
      d when is_binary(d) -> {:ok, d}
      _ -> {:error, :invalid_domain}
    end
  end
end
