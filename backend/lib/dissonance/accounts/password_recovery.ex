defmodule Dissonance.Accounts.PasswordRecovery do
  @moduledoc """
  Setting a password on an EXISTING account through an e-mailed link. One flow
  serves both cases:

    * `:setup` -- the account came from Google and has no password yet (the
      migration to e-mail + password);
    * `:reset` -- the usual "forgot my password".

  Guarantees:

    * Nothing here creates a user. The link changes `password_hash` of the user it was
      issued for; id, username, avatar, friends, messages, servers and `google_sub`
      are untouched.
    * An account WITHOUT a password (the Google ones) is only mailed when its address
      is verified (`email_verified_at`, which Google sign-in vouches for). An account
      that already has a password may reset it through any address on file; clicking
      the link is what proves the address, and it is marked verified then.
    * The token is 256 random bits; only its SHA-256 is stored.
    * A token is single use. It is consumed with one `UPDATE ... WHERE used_at IS NULL
      AND expires_at > now RETURNING`, so two simultaneous requests cannot both win.
    * A token is bound to the address it was mailed to: if the account's e-mail
      changed meanwhile, the link is dead.
    * Asking never reveals whether an address has an account (`request/2` answers
      `:ok` for everyone).
  """
  import Ecto.Query, warn: false

  require Logger

  alias Dissonance.{Accounts, Mail, Repo}
  alias Dissonance.Accounts.{DeviceChallenge, PasswordToken, User}

  @token_bytes 32
  # Longest-lived link; one hour is plenty for "click the button in the e-mail".
  @ttl_minutes 60
  # An account is not mailed again within this window (a click-happy user, or someone
  # hammering the form to flood a victim's inbox).
  @resend_after_seconds 60

  def ttl_minutes, do: @ttl_minutes

  # -- asking for the link -------------------------------------------------------

  @doc """
  Mails a link to whoever owns `identifier` (an e-mail address, or a username that
  has an address). ALWAYS returns `:ok`, and ALL the work (look-up, token, sending)
  happens off the request, so neither the answer nor its timing tells whether the
  account exists.

  Options: `:lang`; `only: :setup` mails only accounts that have no password yet
  (used when a sign-in fails: a wrong guess must never mail a reset link to the
  owner of a password account).
  """
  def request(identifier, opts \\ []) when is_binary(identifier) do
    if Application.get_env(:dissonance, :mail_async, true) do
      {:ok, _} =
        Task.Supervisor.start_child(Dissonance.TaskSupervisor, fn -> process(identifier, opts) end)
    else
      # Tests: inline, so nothing runs after the test (and its DB sandbox) is gone.
      process(identifier, opts)
    end

    :ok
  end

  @doc false
  def process(identifier, opts) do
    with %User{} = user <- eligible_user(identifier),
         true <- Keyword.get(opts, :only) != :setup or is_nil(user.password_hash),
         {:ok, {raw, purpose}} <- issue_unless_recent(user) do
      deliver(user, purpose, raw, opts)
    end

    :ok
  rescue
    e ->
      Logger.error("[PasswordRecovery] request failed: #{Exception.message(e)}")
      :ok
  end

  # Eligible: has an address, and either a password already (reset) or a verified
  # address (setup: nobody may claim a Google account through an unverified one).
  defp eligible_user(identifier) do
    key = identifier |> String.trim() |> String.downcase()

    cond do
      key == "" ->
        nil

      String.contains?(key, "@") ->
        Repo.get_by(User, email: key)

      true ->
        Repo.get_by(User, username: key)
    end
    |> case do
      %User{email: email, password_hash: hash} = user when is_binary(email) and is_binary(hash) -> user
      %User{email: email, email_verified_at: %DateTime{}} = user when is_binary(email) -> user
      _ -> nil
    end
  end

  # The link only exists for the person it was mailed to. If the provider refuses the
  # message, the token is retired right away: nobody holds that link, and the account is
  # not locked out of asking again (the resend window only counts mail that went out).
  defp deliver(user, purpose, raw, opts) do
    kind = if purpose == :setup, do: :password_setup, else: :password_reset

    assigns = %{
      to: {user.display_name || user.username || "", user.email},
      link: link(raw),
      lang: Keyword.get(opts, :lang),
      name: user.display_name || user.username || "",
      minutes: @ttl_minutes
    }

    case Mail.deliver(kind, assigns, user_id: user.id) do
      {:ok, _} -> :ok
      {:error, _reason} -> retire_unsent(user, raw)
    end
  end

  defp retire_unsent(%User{id: user_id}, raw) do
    from(t in PasswordToken, where: t.user_id == ^user_id and t.token_hash == ^hash(raw))
    |> Repo.delete_all()
  end

  # Check-then-insert under a lock on the user row: two requests at once cannot both
  # pass the "not mailed in the last minute" check and send two e-mails.
  defp issue_unless_recent(%User{id: user_id}) do
    Repo.transaction(fn ->
      user = Repo.one!(from(u in User, where: u.id == ^user_id, lock: "FOR UPDATE"))

      if recently_mailed?(user) do
        Repo.rollback(:recent)
      else
        purpose = if user.password_hash, do: :reset, else: :setup
        {raw, _token} = issue!(user, purpose)
        {raw, purpose}
      end
    end)
  end

  defp recently_mailed?(%User{id: user_id}) do
    since = DateTime.utc_now() |> DateTime.add(-@resend_after_seconds, :second)

    Repo.exists?(
      from(t in PasswordToken,
        where: t.user_id == ^user_id and t.inserted_at > ^since
      )
    )
  end

  # Creates a token and retires the older pending ones: only the latest link works.
  defp issue!(%User{} = user, purpose) do
    raw = :crypto.strong_rand_bytes(@token_bytes) |> Base.url_encode64(padding: false)
    now = utc_now()

    Repo.transaction(fn ->
      from(t in PasswordToken, where: t.user_id == ^user.id and is_nil(t.used_at))
      |> Repo.update_all(set: [used_at: now])

      token =
        Repo.insert!(%PasswordToken{
          user_id: user.id,
          token_hash: hash(raw),
          purpose: Atom.to_string(purpose),
          email: user.email,
          expires_at: DateTime.add(now, @ttl_minutes * 60, :second)
        })

      {raw, token}
    end)
    |> elem(1)
  end

  @doc """
  Public link for a raw token. The base URL comes from configuration, never from
  request headers. The token sits in the URL FRAGMENT: browsers never send it to a
  server, so it stays out of every access log and proxy on the way.
  """
  def link(raw) do
    base = Application.get_env(:dissonance, :public_url, "http://localhost:5173") |> String.trim_trailing("/")
    "#{base}/app/reset-password#token=#{raw}"
  end

  # -- using the link ------------------------------------------------------------

  @doc """
  Whether `raw` is a live token, without consuming it (so the page can say
  "invalid" before the person types a password). `{:ok, purpose}` or `{:error, :invalid}`.
  """
  def check(raw) when is_binary(raw) do
    now = utc_now()

    query =
      from(t in PasswordToken,
        join: u in assoc(t, :user),
        where:
          t.token_hash == ^hash(raw) and is_nil(t.used_at) and t.expires_at > ^now and
            t.email == u.email,
        select: t.purpose
      )

    case Repo.one(query) do
      nil -> {:error, :invalid}
      purpose -> {:ok, String.to_existing_atom(purpose)}
    end
  end

  def check(_), do: {:error, :invalid}

  @doc """
  Consumes `raw` and sets `attrs.password` (with `password_confirmation`) on the account it was issued for. Returns
  `{:ok, user}`, `{:error, :invalid}` (unknown, used, expired or no longer matching
  the account) or `{:error, %Ecto.Changeset{}}` (password rejected: the token stays
  usable so the person can try another).

  The token is claimed first, atomically; if the password then turns out invalid the
  claim is rolled back with the transaction.
  """
  def consume(raw, %{password: password} = attrs) when is_binary(raw) and is_binary(password) do
    Repo.transaction(fn ->
      now = utc_now()

      claimed =
        from(t in PasswordToken,
          join: u in User,
          on: u.id == t.user_id,
          where:
            t.token_hash == ^hash(raw) and is_nil(t.used_at) and t.expires_at > ^now and
              t.email == u.email,
          select: t.user_id
        )
        |> Repo.update_all(set: [used_at: now])

      case claimed do
        {1, [user_id]} ->
          user = Repo.get!(User, user_id)

          verified = user.email_verified_at || now

          case user
               |> User.password_changeset(attrs)
               |> Ecto.Changeset.put_change(:email_verified_at, verified)
               |> Repo.update() do
            {:ok, user} ->
              # Everything else that was pending for this account is dead now, and so
              # are the sessions: whoever held the old credentials is signed out.
              from(t in PasswordToken, where: t.user_id == ^user.id and is_nil(t.used_at))
              |> Repo.update_all(set: [used_at: now])

              Accounts.delete_all_user_sessions(user)
              DeviceChallenge.forget_all(user)
              user

            {:error, cs} ->
              Repo.rollback(cs)
          end

        _ ->
          Repo.rollback(:invalid)
      end
    end)
  end

  def consume(_, _), do: {:error, :invalid}

  @doc "Deletes tokens that expired more than a day ago (housekeeping)."
  def purge_expired do
    cutoff = DateTime.utc_now() |> DateTime.add(-86_400, :second)
    {n, _} = Repo.delete_all(from(t in PasswordToken, where: t.expires_at < ^cutoff))
    n
  end

  defp hash(raw), do: :crypto.hash(:sha256, raw) |> Base.url_encode64(padding: false)

  defp utc_now, do: DateTime.utc_now() |> DateTime.truncate(:second)
end
