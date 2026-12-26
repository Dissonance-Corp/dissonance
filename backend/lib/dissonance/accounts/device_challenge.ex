defmodule Dissonance.Accounts.DeviceChallenge do
  @moduledoc """
  A sign-in from a device the account has not used before needs a code that is e-mailed to
  the address on the account -- so a stolen password alone is not enough.

  The flow, after the password was checked (`start/3` and `verify/3` are the two doors):

    1. The browser sends its device secret (a cookie it was given the last time it passed).
       If that secret is a live trusted device of the account, the person is let in.
    2. Otherwise a 6-digit code is e-mailed and a *binding secret* is handed to the browser
       that asked. Both are stored only as hashes.
    3. `verify/3` takes the code plus the binding secret. Together they must match: a code
       typed on another computer is useless, and so is a binding without the code. A wrong
       code costs an attempt; after 5 the step is dead and the password must be sent again.
    4. A right code makes the device trusted for 30 days (renewed by each use).

  The device that creates the account is trusted from the start (`trust!/2`), and typing
  the code proves the mailbox, so it also marks the address as verified.

  Not asked: accounts with no address (nowhere to send a code), and every account when the
  server has no e-mail configured (that would lock everyone out).

  With two-factor on (`Dissonance.Accounts.TwoFactor`), `start_totp/3` takes the place of
  `start/3`: the same step, but the code comes from the authenticator app (or a backup
  code) instead of the mailbox, and it is asked of every client -- the native apps get the
  binding in the answer instead of a cookie. A browser that passes is trusted for 30 days
  like after an e-mailed code, so it isn't asked again there.
  """
  import Ecto.Query

  alias Dissonance.{Mail, Mailer, Repo}
  alias Dissonance.Accounts.{LoginChallenge, TrustedDevice, TwoFactor, User}

  @code_digits 6
  @max_attempts 5
  @ttl_minutes 10
  @trust_days 30
  @secret_bytes 32

  @type start_result ::
          {:trusted, secret :: String.t()}
          | {:challenge, binding :: String.t()}
          | :not_required
          | {:error, :mail_failed}

  @doc "Whether this server asks new devices for a code at all."
  def enabled?, do: Mailer.configured?()

  @doc """
  What to do with a sign-in whose password was right. `device_secret` is the cookie the
  browser sent (or nil). Options: `:lang`.

    * `{:trusted, secret}` -- known device: let in; `secret` is the cookie value to keep;
    * `{:challenge, binding}` -- a code was mailed; the browser must keep `binding`;
    * `:not_required` -- nothing to ask (see above);
    * `{:error, :mail_failed}` -- the provider refused the code: nobody was signed in.
  """
  @spec start(User.t(), String.t() | nil, keyword()) :: start_result()
  def start(%User{} = user, device_secret, opts \\ []) do
    cond do
      not enabled?() or not is_binary(user.email) -> :not_required
      secret = renew_trusted(user, device_secret) -> {:trusted, secret}
      true -> issue(user, opts)
    end
  end

  @doc """
  Two-factor is on: a trusted browser (`device_secret`) is let in, anything else must type a
  code from the app. `{:trusted, secret}` or `{:challenge, binding}`.
  """
  def start_totp(%User{} = user, device_secret, _opts \\ []) do
    case renew_trusted(user, device_secret) do
      secret when is_binary(secret) -> {:trusted, secret}
      nil -> {:challenge, open_step(user, "totp", nil)}
    end
  end

  @doc """
  The person typed `code`. `binding` is what `start/3` or `start_totp/3` gave the client.
  Returns `{:ok, user, device_secret}` (the device is now trusted; `nil` with
  `trust: false`, for the native apps), or `{:error, :invalid | :expired | :too_many}`.
  Options: `:user_agent`, `:trust` (default true).
  """
  def verify(binding, code, opts \\ [])

  def verify(binding, code, opts) when is_binary(binding) and is_binary(code) do
    now = utc_now()
    hash = hash(binding)

    Repo.transaction(fn ->
      challenge =
        Repo.one(
          from(c in LoginChallenge,
            where: c.binding_hash == ^hash and is_nil(c.used_at),
            lock: "FOR UPDATE"
          )
        )

      cond do
        # Unknown, already used or retired by a newer code: the step is over either way.
        is_nil(challenge) ->
          Repo.rollback(:expired)

        DateTime.compare(challenge.expires_at, now) != :gt ->
          Repo.rollback(:expired)

        challenge.attempts >= @max_attempts ->
          Repo.rollback(:too_many)

        not code_matches?(challenge, code, user_of(challenge)) ->
          # Counted here, not rolled back: the attempt must survive the "wrong code" answer.
          Repo.update_all(from(c in LoginChallenge, where: c.id == ^challenge.id), inc: [attempts: 1])
          {:wrong, challenge.attempts + 1}

        true ->
          Repo.update_all(from(c in LoginChallenge, where: c.id == ^challenge.id), set: [used_at: now])
          user = Repo.get!(User, challenge.user_id)

          # An e-mailed code reached the mailbox, so the address is the person's.
          user =
            if user.email_verified_at || challenge.kind != "email",
              do: user,
              else: user |> Ecto.Changeset.change(email_verified_at: now) |> Repo.update!()

          {:ok, user, if(Keyword.get(opts, :trust, true), do: trust!(user, opts))}
      end
    end)
    |> case do
      {:ok, {:ok, user, secret}} -> {:ok, user, secret}
      {:ok, {:wrong, n}} -> {:error, if(n >= @max_attempts, do: :too_many, else: :invalid)}
      {:error, reason} -> {:error, reason}
    end
  end

  def verify(_, _, _), do: {:error, :invalid}

  @doc """
  Forgets every trusted device and pending code of `user`: the password changed, an admin
  revoked their access or suspended the account. The next sign-in anywhere asks for a code.
  """
  def forget_all(%User{} = user), do: forget_others(user, nil)

  @doc """
  Forgets every trusted device of `user` but the one called `keep` (a `device_ref/1`; nil
  keeps none), and every pending code. For "sign out everywhere else", and for turning
  two-factor on: a device trusted by an e-mailed code must not skip the app's code.
  """
  def forget_others(%User{id: user_id}, keep) do
    devices = from(d in TrustedDevice, where: d.user_id == ^user_id)
    devices = if is_binary(keep), do: where(devices, [d], d.token_hash != ^keep), else: devices

    Repo.delete_all(devices)
    Repo.delete_all(from(c in LoginChallenge, where: c.user_id == ^user_id))
    :ok
  end

  @doc """
  Forgets one trusted device of `user`, by its `device_ref/1`: the session opened from it
  was signed out from elsewhere, so that device is a new one again.
  """
  def forget(%User{id: user_id}, ref) when is_binary(ref) do
    Repo.delete_all(from(d in TrustedDevice, where: d.user_id == ^user_id and d.token_hash == ^ref))
    :ok
  end

  def forget(_user, _ref), do: :ok

  @doc """
  What a session keeps of the trusted device it was opened from (`sessions.device_hash`):
  the hash the device is stored under, never the secret. nil when there is no device.
  """
  def device_ref(secret) when is_binary(secret) and secret != "", do: hash(secret)
  def device_ref(_), do: nil

  @doc "Housekeeping: drops what expired more than a day ago."
  def purge_expired do
    cutoff = DateTime.utc_now() |> DateTime.add(-86_400, :second)
    {a, _} = Repo.delete_all(from(d in TrustedDevice, where: d.expires_at < ^cutoff))
    {b, _} = Repo.delete_all(from(c in LoginChallenge, where: c.expires_at < ^cutoff))
    a + b
  end

  # -- internals ---------------------------------------------------------------------

  @doc """
  Whether `secret` is a live trusted device of `user`, without renewing it. Used before the
  password is checked (the per-account sign-in limit), so it must not change anything.
  """
  def trusted?(%User{id: user_id}, secret) when is_binary(secret) and secret != "" do
    now = utc_now()

    Repo.exists?(
      from(d in TrustedDevice,
        where: d.user_id == ^user_id and d.token_hash == ^hash(secret) and d.expires_at > ^now
      )
    )
  end

  def trusted?(_, _), do: false

  # A live trusted device: renew its time and keep the same secret. nil when unknown.
  defp renew_trusted(%User{id: user_id}, secret) when is_binary(secret) do
    now = utc_now()

    query =
      from(d in TrustedDevice,
        where: d.user_id == ^user_id and d.token_hash == ^hash(secret) and d.expires_at > ^now
      )

    case Repo.update_all(query, set: [expires_at: trust_until(now)]) do
      {1, _} -> secret
      _ -> nil
    end
  end

  defp renew_trusted(_, _), do: nil

  @doc """
  Marks the device that is signing in right now as trusted and returns its cookie value.
  Used for the device that just created the account. Options: `:user_agent`.
  """
  def trust!(%User{id: user_id}, opts \\ []) do
    secret = random_secret()

    Repo.insert!(%TrustedDevice{
      user_id: user_id,
      token_hash: hash(secret),
      user_agent: opts |> Keyword.get(:user_agent) |> clip(255),
      expires_at: trust_until(utc_now())
    })

    secret
  end

  # One open step per account: asking again retires the previous one. Returns the binding.
  defp open_step(%User{} = user, kind, code_hash) do
    binding = random_secret()
    now = utc_now()

    {:ok, _} =
      Repo.transaction(fn ->
        from(c in LoginChallenge, where: c.user_id == ^user.id and is_nil(c.used_at))
        |> Repo.update_all(set: [used_at: now])

        Repo.insert!(%LoginChallenge{
          user_id: user.id,
          kind: kind,
          code_hash: code_hash,
          binding_hash: hash(binding),
          expires_at: DateTime.add(now, @ttl_minutes * 60, :second)
        })
      end)

    binding
  end

  defp issue(%User{} = user, opts) do
    code = random_code()
    binding = open_step(user, "email", hash(code))

    assigns = %{
      to: {user.display_name || user.username || "", user.email},
      lang: Keyword.get(opts, :lang),
      name: user.display_name || user.username || "",
      code: code,
      minutes: @ttl_minutes
    }

    case Mail.deliver(:login_code, assigns, user_id: user.id) do
      {:ok, _} ->
        {:challenge, binding}

      {:error, _reason} ->
        # Nobody holds this code: retire it and fail the sign-in, rather than leave the
        # person at a step that can never be completed.
        Repo.delete_all(from(c in LoginChallenge, where: c.binding_hash == ^hash(binding)))
        {:error, :mail_failed}
    end
  end

  # The app's code (or a backup code) for a two-factor step; the e-mailed one otherwise.
  defp code_matches?(%LoginChallenge{kind: "totp"}, code, user), do: TwoFactor.check(user, code) != {:error, :invalid}

  defp code_matches?(%LoginChallenge{code_hash: stored}, code, _user) when is_binary(stored) do
    digits = String.replace(code, ~r/[\s-]/, "")
    Plug.Crypto.secure_compare(stored, hash(digits))
  end

  defp code_matches?(_, _, _), do: false

  defp user_of(%LoginChallenge{kind: "totp", user_id: id}), do: Repo.get!(User, id)
  defp user_of(_), do: nil

  defp random_code do
    n = :crypto.strong_rand_bytes(8) |> :binary.decode_unsigned() |> rem(Integer.pow(10, @code_digits))
    n |> Integer.to_string() |> String.pad_leading(@code_digits, "0")
  end

  defp random_secret, do: :crypto.strong_rand_bytes(@secret_bytes) |> Base.url_encode64(padding: false)

  defp hash(raw), do: :crypto.hash(:sha256, raw) |> Base.url_encode64(padding: false)

  defp trust_until(now), do: DateTime.add(now, @trust_days * 86_400, :second)

  defp utc_now, do: DateTime.utc_now() |> DateTime.truncate(:second)

  defp clip(nil, _), do: nil
  defp clip(text, max), do: String.slice(text, 0, max)
end
