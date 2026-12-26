defmodule Dissonance.Accounts do
  @moduledoc """
  The Accounts context.

  Handles user identity, OAuth-based authentication, session management,
  the allowlist (which emails may log in), admin promotion, and invitations.
  """

  import Ecto.Query, warn: false

  alias Dissonance.Repo
  alias Dissonance.Accounts.{User, Session, AccountInvite, AdminLog, PlatformRole}
  alias Dissonance.PresenceStatus
  alias Dissonance.Servers

  # ---------------------------------------------------------------------------
  # User lookup / upsert
  # ---------------------------------------------------------------------------

  @doc """
  Fetches a user by their Google `sub` identifier.
  Returns `nil` if not found.
  """
  def get_user_by_google_sub(sub) when is_binary(sub) do
    Repo.get_by(User, google_sub: sub)
  end

  @doc """
  Fetches a user by email (case-insensitive).
  Returns `nil` if not found.
  """
  def get_user_by_email(email) when is_binary(email) do
    Repo.get_by(User, email: String.downcase(email))
  end

  @doc """
  Fetches a user by ID. Returns `nil` if not found.
  """
  def get_user(id) when is_binary(id) do
    Repo.get(User, id)
  end

  @doc """
  Creates or updates a user from a Google OAuth profile map.

  The profile map must contain:
    - `:google_sub`    – Google's stable user identifier
    - `:email`         – verified email address from Google
    - `:display_name`  – full name from Google profile
    - `:avatar_url`    – profile picture URL (optional)

  Existing accounts always sign in. A new account is created only where a new password
  account could be (`registration_mode/0`): always in `"open"` mode; otherwise only for the
  very first user, the first-admin email (`FIRST_ADMIN_EMAIL`, created as the platform
  owner when there is none yet) or an email
  on the admins' allowlist (`allow_email/2`). Google sign-in carries no invite code, so it
  can't use one.

  Returns:
    - `{:ok, user}` on success
    - `{:error, :registration_closed}` when nobody may create this account
    - `{:error, changeset}` on validation failure
  """
  def find_or_create_user(%{google_sub: sub} = profile) do
    case get_user_by_google_sub(sub) do
      %User{} = existing ->
        update_user_profile(existing, profile)

      nil ->
        create_new_user(profile)
    end
  end

  defp create_new_user(%{email: email} = profile) do
    email = String.downcase(email || "")

    cond do
      is_first_admin_email?(email) -> create_user(Map.put(profile, :role, if(owner_exists?(), do: "member", else: "owner")))
      google_signup_allowed?(email) -> create_user(profile)
      true -> {:error, :registration_closed}
    end
  end

  # Before, any Google account got in, even with registration by invite only.
  defp google_signup_allowed?(email) do
    # Not on an empty database: the first account must come with the setup code
    # (`register_with_password/1`) or be FIRST_ADMIN_EMAIL, or a stranger could take the
    # server's first seat and leave the real owner as a member. Open registration let the
    # first Google account in anyway. (An e-mail on the allowlist is the operator's choice.)
    (registration_mode() == "open" and not bootstrap?()) or (email != "" and email_allowed?(email))
  end

  @doc """
  Update user profile attributes (display_name, avatar_url, status).

  `status` is the user's manual preference. When it actually changes, every connection of
  the user is told (see `Dissonance.PresenceStatus`).
  """
  def update_user(%User{} = user, attrs) do
    with {:ok, updated} <- user |> User.update_changeset(attrs) |> Repo.update() do
      if updated.status != user.status, do: PresenceStatus.broadcast_preference_changed(updated.id)
      {:ok, updated}
    end
  end

  @doc """
  Saves the status the user picked by hand. Works from a fresh copy of the user, so a
  struct loaded a long time ago (a socket opened hours back) cannot hide a change.

  Returns `{:ok, user}`, `{:error, :invalid_status}` or `{:error, :not_found}`.
  """
  def set_status_preference(user_id, status) when is_binary(user_id) do
    case {PresenceStatus.normalize(status), get_user(user_id)} do
      {nil, _} -> {:error, :invalid_status}
      {_, nil} -> {:error, :not_found}
      {pref, %User{} = user} -> update_user(user, %{status: pref})
    end
  end

  defp update_user_profile(%User{} = user, profile) do
    avatar = Map.get(profile, :avatar_url)
    attrs = %{display_name: profile.display_name}
    # Signing in never fails over the picture: one the avatar rule refuses is just not copied.
    attrs = if User.allowed_avatar?(avatar), do: Map.put(attrs, :avatar_url, avatar), else: attrs

    user
    |> User.update_changeset(attrs)
    |> Repo.update()
  end

  defp create_user(profile) do
    %User{}
    |> User.changeset(%{
      email: String.downcase(profile.email),
      google_sub: profile.google_sub,
      display_name: profile.display_name,
      avatar_url: Map.get(profile, :avatar_url),
      role: Map.get(profile, :role, "member")
    })
    |> Repo.insert()
  end

  # ---------------------------------------------------------------------------
  # Allowlist
  # ---------------------------------------------------------------------------

  @doc """
  Returns `true` if the given email is on the allowed-emails list.
  This checks against the `allowed_emails` table.
  """
  def email_allowed?(email) when is_binary(email) do
    normalized = String.downcase(email)
    Repo.exists?(from ae in "allowed_emails", where: ae.email == ^normalized)
  end

  @doc """
  Adds an email to the allowlist. Idempotent — does not fail if already present.

  Accepts an optional `added_by` user ID for audit purposes.
  """
  def allow_email(email, added_by \\ nil) when is_binary(email) do
    normalized = String.downcase(email)

    row =
      %{email: normalized, inserted_at: utc_now()}
      |> then(fn r -> if added_by, do: Map.put(r, :added_by, added_by), else: r end)

    Repo.insert_all(
      "allowed_emails",
      [row],
      on_conflict: :nothing,
      conflict_target: :email
    )

    :ok
  end

  @doc """
  Removes an email from the allowlist.
  """
  def remove_allowed_email(email) when is_binary(email) do
    normalized = String.downcase(email)
    Repo.delete_all(from ae in "allowed_emails", where: ae.email == ^normalized)
    :ok
  end

  @doc """
  Lists all emails on the allowlist.
  """
  def list_allowed_emails do
    Repo.all(from ae in "allowed_emails", select: ae.email, order_by: ae.email)
  end

  # ---------------------------------------------------------------------------
  # First-admin seeding
  # ---------------------------------------------------------------------------

  @doc """
  Makes sure the platform has its owner (`PlatformRole`). Called at application start.

  `FIRST_ADMIN_EMAIL`, when set, is always on the allowlist. Then, only while the platform
  has no owner at all:
  - with `FIRST_ADMIN_EMAIL` set, the account with that email becomes the owner, or will be
    created as the owner on its first OAuth login (`find_or_create_user/1`);
  - without it, the oldest admin becomes the owner (installs from before the ladder).
  """
  def seed_first_admin do
    email =
      case System.get_env("FIRST_ADMIN_EMAIL") do
        email when is_binary(email) and email != "" -> String.downcase(email)
        _ -> nil
      end

    if email, do: allow_email(email)

    cond do
      owner_exists?() ->
        :already_owner

      email ->
        case get_user_by_email(email) do
          nil -> :pending
          %User{} = user -> make_owner(user)
        end

      true ->
        case Repo.one(from u in User, where: u.role == "admin", order_by: [asc: u.inserted_at], limit: 1) do
          nil -> :noop
          %User{} = user -> make_owner(user)
        end
    end
  end

  defp make_owner(%User{} = user) do
    user |> User.role_changeset("owner") |> Repo.update!()
    :promoted
  end

  @doc "Whether the platform already has its owner."
  def owner_exists? do
    Repo.exists?(from u in User, where: u.role == "owner")
  end

  defp is_first_admin_email?(email) do
    case System.get_env("FIRST_ADMIN_EMAIL") do
      nil -> false
      "" -> false
      admin_email -> String.downcase(admin_email) == email
    end
  end

  # ---------------------------------------------------------------------------
  # Users (admin operations)
  # ---------------------------------------------------------------------------

  @doc """
  Lists all users, ordered by insertion date (newest first).
  """
  def list_users do
    Repo.all(from u in User, order_by: [desc: u.inserted_at])
  end

  @doc """
  One page of the admin's user list, newest first: at most `limit` users after `after`
  (the `next` of the page before; `nil` for the first), only those whose name, username
  or email contains `query` (when given). Returns `%{users, next, total}`: `next` is nil on
  the last page, `total` counts every user matching `query`.

  The order is (inserted_at, id), so a page never repeats or skips anyone while others sign up.
  """
  def list_users_page(opts) do
    limit = opts |> Keyword.get(:limit, 50) |> max(1) |> min(200)
    filtered = users_matching(Keyword.get(opts, :query))

    page =
      filtered
      |> after_cursor(Keyword.get(opts, :after))
      |> order_by([u], desc: u.inserted_at, desc: u.id)
      |> limit(^(limit + 1))
      |> Repo.all()

    {users, more} = Enum.split(page, limit)
    next = if more != [], do: users |> List.last() |> user_cursor()
    %{users: users, next: next, total: Repo.aggregate(filtered, :count)}
  end

  defp users_matching(query) when is_binary(query) do
    case String.trim(query) do
      "" ->
        from(u in User)

      q ->
        like = "%" <> String.replace(q, ~r/[\\%_]/, "\\\\\\0") <> "%"

        from u in User,
          where: ilike(u.display_name, ^like) or ilike(u.username, ^like) or ilike(u.email, ^like)
    end
  end

  defp users_matching(_), do: from(u in User)

  defp after_cursor(q, cursor) when is_binary(cursor) do
    with {:ok, raw} <- Base.url_decode64(cursor, padding: false),
         [at, id] <- String.split(raw, "|", parts: 2),
         {:ok, at, _} <- DateTime.from_iso8601(at),
         {:ok, id} <- Ecto.UUID.cast(id) do
      at = DateTime.to_naive(at)
      from u in q, where: u.inserted_at < ^at or (u.inserted_at == ^at and u.id < ^id)
    else
      _ -> q
    end
  end

  defp after_cursor(q, _), do: q

  defp user_cursor(%User{inserted_at: at, id: id}) do
    at = at |> DateTime.from_naive!("Etc/UTC") |> DateTime.to_iso8601()
    Base.url_encode64(at <> "|" <> id, padding: false)
  end

  @doc """
  `actor` gives `target` the platform role `role`, following the ladder
  (`PlatformRole.check_change/3`).

  Someone who stops being an owner or admin leaves every server they were in hidden.

  A team role (staff, admin) goes only to an account with two-factor on. Its powers need
  it anyway (`PlatformRole.effective/1`), and an account given the role before turning it
  on was one step from them for whoever had its password: turning two-factor on asks for
  the password only.

  Returns `{:ok, target}` (unchanged when they already had the role) or
  `{:error, :self | :invalid_role | :forbidden | :hierarchy | :two_factor_required | changeset}`.
  """
  def set_role(%User{} = actor, %User{} = target, role) do
    unchanged? = target.role == role

    case PlatformRole.check_change(actor, target, role) do
      {:error, _} = error ->
        error

      :ok when unchanged? ->
        {:ok, target}

      :ok ->
        if PlatformRole.team?(role) and not Dissonance.Accounts.TwoFactor.enabled?(target) do
          {:error, :two_factor_required}
        else
          with {:ok, updated} <- target |> User.role_changeset(role) |> Repo.update() do
            if PlatformRole.admin?(target.role) and not PlatformRole.admin?(role) do
              Dissonance.Servers.leave_all_hidden(updated)
            end

            {:ok, updated}
          end
        end
    end
  end

  @doc """
  Revokes a user's access: deletes all their sessions and forgets their trusted devices, so
  the next sign-in from anywhere asks for a code again (an e-mailed one, or the app's with
  two-factor on). The user record is kept for audit purposes.
  """
  def revoke_access(%User{} = user) do
    delete_all_user_sessions(user)
    Dissonance.Accounts.DeviceChallenge.forget_all(user)
  end

  @doc "Whether the account is suspended."
  def suspended?(%User{suspended_at: at}), do: not is_nil(at)

  @doc """
  `actor` suspends `target` (R3 of the team proposal): only someone on the team strictly
  above them (`PlatformRole.can_act_on?/2`). From then on the account can't sign in
  (`create_session/2` refuses it), its sessions are gone, its websockets close and it is
  taken out of every call. `{:ok, target}` when already suspended.

  `{:error, :self | :hierarchy}` or a changeset error otherwise.
  """
  def suspend(%User{} = actor, %User{} = target) do
    with :ok <- check_can_act(actor, target) do
      if suspended?(target) do
        {:ok, target}
      else
        now = DateTime.utc_now() |> DateTime.truncate(:second)

        with {:ok, updated} <- target |> Ecto.Changeset.change(suspended_at: now) |> Repo.update() do
          delete_all_user_sessions(updated)
          # Lifted later, every device starts over with a code.
          Dissonance.Accounts.DeviceChallenge.forget_all(updated)
          Dissonance.Voice.remove_from_all_calls(updated.id)
          {:ok, updated}
        end
      end
    end
  end

  @doc "`actor` lifts `target`'s suspension; same rule as `suspend/2`. They sign in again."
  def unsuspend(%User{} = actor, %User{} = target) do
    with :ok <- check_can_act(actor, target) do
      if suspended?(target) do
        target |> Ecto.Changeset.change(suspended_at: nil) |> Repo.update()
      else
        {:ok, target}
      end
    end
  end

  defp check_can_act(actor, target) do
    cond do
      actor.id == target.id -> {:error, :self}
      PlatformRole.can_act_on?(actor, target) -> :ok
      true -> {:error, :hierarchy}
    end
  end

  # ---------------------------------------------------------------------------
  # Sessions
  # ---------------------------------------------------------------------------

  @session_token_length 32

  @doc """
  Creates a new session for `user`.

  Returns `{:ok, {raw_token, session}}` where `raw_token` is the plain-text
  token to be stored in the cookie and `session` is the persisted record.
  The database only stores the SHA-256 hash of the token, never the raw value.
  """
  def create_session(user, opts \\ [])

  def create_session(%User{suspended_at: %DateTime{}}, _opts), do: {:error, :suspended}

  def create_session(%User{id: user_id}, opts) do
    raw_token =
      :crypto.strong_rand_bytes(@session_token_length) |> Base.url_encode64(padding: false)

    token_hash = hash_token(raw_token)

    max_age = Keyword.get(opts, :max_age, session_max_age())

    expires_at =
      DateTime.utc_now()
      |> DateTime.add(max_age, :second)
      |> DateTime.truncate(:second)

    changeset =
      Session.changeset(%Session{}, %{
        user_id: user_id,
        token_hash: token_hash,
        expires_at: expires_at,
        user_agent: Keyword.get(opts, :user_agent),
        ip_address: Keyword.get(opts, :ip_address),
        # The trusted device this sign-in came from, if any (`DeviceChallenge.device_ref/1`).
        device_hash: Keyword.get(opts, :device)
      })

    case Repo.insert(changeset) do
      {:ok, session} -> {:ok, {raw_token, session}}
      {:error, changeset} -> {:error, changeset}
    end
  end

  @doc """
  Looks up the session matching `raw_token` and returns
  `{:ok, user}` if the session is valid and not expired,
  or `{:error, :invalid}` otherwise.
  """
  def get_user_by_session_token(raw_token) when is_binary(raw_token) do
    token_hash = hash_token(raw_token)
    now = DateTime.utc_now()

    query =
      from s in Session,
        join: u in assoc(s, :user),
        where: s.token_hash == ^token_hash and s.expires_at > ^now and is_nil(u.suspended_at),
        select: {u, s.id, s.last_seen_at}

    case Repo.one(query) do
      nil ->
        {:error, :invalid}

      {user, session_id, last_seen} ->
        if guest_refused?(user) do
          {:error, :invalid}
        else
          touch_session(session_id, last_seen, now)
          {:ok, user}
        end
    end
  end

  # A guest's session holds only while this instance takes guests from their home instance
  # (federation on, that instance neither blocked nor paused nor removed).
  defp guest_refused?(%User{home_domain: domain}) when is_binary(domain) and domain != "" do
    not (Dissonance.Federation.Guests.accepting?() and
           Dissonance.Federation.Peers.allowed?(domain))
  end

  defp guest_refused?(_), do: false

  # "Last seen" for the sessions screen: written only when it is a few minutes old, so a
  # busy session doesn't write on every request.
  @touch_every_seconds 300
  defp touch_session(session_id, last_seen, now) do
    if is_nil(last_seen) or DateTime.diff(now, last_seen) >= @touch_every_seconds do
      Repo.update_all(from(s in Session, where: s.id == ^session_id),
        set: [last_seen_at: DateTime.truncate(now, :second)]
      )
    end

    :ok
  end

  @doc """
  The id of the valid session `raw_token` belongs to, or nil. An end-to-end encryption
  device (`Dissonance.E2ee`) belongs to a session and ends with it.
  """
  def session_id(raw_token) when is_binary(raw_token) do
    token_hash = hash_token(raw_token)
    now = DateTime.utc_now()

    Repo.one(from s in Session, where: s.token_hash == ^token_hash and s.expires_at > ^now, select: s.id)
  end

  def session_id(_), do: nil

  @doc """
  The signed-in sessions of `user`, newest use first, for Settings › Sessions. `current_token`
  is the raw token of the request, to mark "this device".
  """
  def list_sessions(%User{id: user_id}, current_token) do
    current = if is_binary(current_token), do: hash_token(current_token)
    now = DateTime.utc_now()

    from(s in Session,
      where: s.user_id == ^user_id and s.expires_at > ^now,
      order_by: [desc_nulls_last: s.last_seen_at, desc: s.inserted_at]
    )
    |> Repo.all()
    |> Enum.map(&%{session: &1, current: &1.token_hash == current})
  end

  @doc """
  Signs out one session of `user` (not the current one: that is "log out"). Its websocket
  closes, and the device it was opened from is no longer trusted: signing in there again
  takes a code, not only the password. `:ok | {:error, :not_found | :current}`.
  """
  def delete_user_session(%User{id: user_id} = user, session_id, current_token) do
    current = if is_binary(current_token), do: hash_token(current_token)

    case Repo.get_by(Session, id: session_id, user_id: user_id) do
      nil ->
        {:error, :not_found}

      %Session{token_hash: ^current} ->
        {:error, :current}

      %Session{} = s ->
        Repo.delete(s)

        # Unless the current session came from that same device (an older sign-in of this
        # very browser): then it is the person's own, still in their hands.
        if s.device_hash != session_device(user_id, current),
          do: Dissonance.Accounts.DeviceChallenge.forget(user, s.device_hash)

        # Its push token went with the row. A phone registered before tokens knew their
        # session can't be told apart: those register again when their app next opens.
        Dissonance.Push.forget_unbound(user_id)

        disconnect_sockets([s.token_hash])
        :ok
    end
  end

  @doc """
  Signs out every session of `user` but the current one, and forgets every trusted device
  but the one the current session was opened from. Returns how many sessions ended.
  """
  def delete_other_sessions(%User{id: user_id} = user, current_token) do
    current = hash_token(current_token)
    forget_other_devices(user, current_token)
    Dissonance.Push.forget_unbound(user_id)

    {n, hashes} =
      Repo.delete_all(
        from(s in Session, where: s.user_id == ^user_id and s.token_hash != ^current, select: s.token_hash)
      )

    disconnect_sockets(hashes)
    # Guest sessions on other instances end too; this device's app gets new ones.
    Dissonance.Federation.Guests.revoke_remote(user_id)
    n
  end

  @doc """
  Forgets every trusted device of `user` but the one the session `current_token` was opened
  from (none is kept when that session has no device on record, or there is no token).
  """
  def forget_other_devices(%User{id: user_id} = user, current_token) do
    keep = if is_binary(current_token), do: session_device(user_id, hash_token(current_token))
    Dissonance.Accounts.DeviceChallenge.forget_others(user, keep)
  end

  # The trusted device (its hash) the session with `token_hash` was opened from, or nil.
  defp session_device(_user_id, nil), do: nil

  defp session_device(user_id, token_hash) do
    Repo.one(
      from s in Session,
        where: s.user_id == ^user_id and s.token_hash == ^token_hash,
        select: s.device_hash
    )
  end

  @doc """
  Deletes the session associated with `raw_token` (log out). Its device stays trusted: the
  person signed out of their own browser, which doesn't make it a stranger's.
  No-op if the token is unknown.
  """
  def delete_session(raw_token) when is_binary(raw_token) do
    token_hash = hash_token(raw_token)
    {_, hashes} = Repo.delete_all(from s in Session, where: s.token_hash == ^token_hash, select: s.token_hash)
    disconnect_sockets(hashes)
  end

  @doc """
  Deletes all sessions for a given user (force logout all devices).
  """
  def delete_all_user_sessions(%User{id: user_id}) do
    {_, hashes} = Repo.delete_all(from s in Session, where: s.user_id == ^user_id, select: s.token_hash)
    disconnect_sockets(hashes)
    # The phones' push tokens went with their sessions; the ones from before that link too.
    Dissonance.Push.forget_unbound(user_id)
    # And their guest sessions on other instances (docs/federation.md 7.1).
    Dissonance.Federation.Guests.revoke_remote(user_id)
  end

  @doc """
  Ends every guest session of the people of `domain` (this instance stopped talking to it:
  blocked, paused, removed), and closes their sockets.
  """
  def delete_guest_sessions(domain) when is_binary(domain) do
    guests = from(u in User, where: u.home_domain == ^domain, select: u.id)

    {_, hashes} =
      from(s in Session, where: s.user_id in subquery(guests), select: s.token_hash)
      |> Repo.delete_all()

    disconnect_sockets(hashes)
    :ok
  end

  @doc """
  The id of the websocket opened with session `raw_token` (`DissonanceWeb.UserSocket.id/1`).
  When the session ends (logout, access revoked) that socket is closed, with its channels.
  """
  def session_socket_id(raw_token) when is_binary(raw_token), do: socket_id(hash_token(raw_token))

  defp socket_id(token_hash), do: "session_socket:" <> token_hash

  # A socket checks its session only when it connects: without this a revoked user would
  # keep receiving messages until they reconnected. The apps' reconnect then fails.
  defp disconnect_sockets(hashes) do
    Enum.each(hashes, &DissonanceWeb.Endpoint.broadcast(socket_id(&1), "disconnect", %{}))
  end

  @doc """
  Purges expired sessions from the database.
  Can be called periodically from a maintenance task.
  """
  def purge_expired_sessions do
    now = DateTime.utc_now()
    {count, _} = Repo.delete_all(from s in Session, where: s.expires_at <= ^now)
    count
  end

  # ---------------------------------------------------------------------------
  # Private helpers
  # ---------------------------------------------------------------------------

  defp hash_token(raw_token) do
    :crypto.hash(:sha256, raw_token) |> Base.url_encode64(padding: false)
  end

  @doc "How long a session lasts, in seconds (`SESSION_MAX_AGE`, 30 days by default)."
  def session_max_age do
    String.to_integer(System.get_env("SESSION_MAX_AGE", "2592000"))
  end

  # ---------------------------------------------------------------------------
  # Password accounts
  # ---------------------------------------------------------------------------

  @doc """
  Who may create a password account: `"invite"` (default, needs an account
  invite code), `"open"` (anyone who can reach the server) or `"closed"`.
  Set with the `REGISTRATION` env var.
  """
  def registration_mode do
    case System.get_env("REGISTRATION", "invite") |> String.downcase() do
      m when m in ["open", "closed"] -> m
      _ -> "invite"
    end
  end

  @doc """
  Whether a chat server's invite also lets a new person create an account
  (`register_with_password/1`): off unless `SERVER_INVITE_SIGNUP=on`, and never while
  registration is closed. On, whoever may create invites in any server can let people in.
  """
  def server_invite_signup? do
    registration_mode() != "closed" and
      String.downcase(System.get_env("SERVER_INVITE_SIGNUP", "off")) in ["on", "true", "1", "yes"]
  end

  @doc "No users yet: the first registration (with `setup_code/0`) becomes the owner."
  def bootstrap? do
    not Repo.exists?(from(u in User, select: 1))
  end

  @doc """
  The code the first account must send as `invite_code` while the database is empty
  (`bootstrap?/0`). Whoever runs the server reads it in the backend log at startup
  (`log_setup_code/0`); a stranger who finds a fresh install can't create its owner.

  Derived from `SECRET_KEY_BASE` (an HMAC), so it is the same after a restart and on every
  instance, and nothing is stored. Same shape as an account invite: "K7QH-M3XP-9TWD".
  """
  def setup_code do
    secret = Application.get_env(:dissonance, DissonanceWeb.Endpoint)[:secret_key_base] || ""

    :crypto.mac(:hmac, :sha256, secret, "dissonance first account setup")
    |> binary_part(0, 12)
    |> format_code()
  end

  @doc false
  # Startup task. Off in tests (`config :dissonance, :log_setup_code, false`): the sandboxed
  # Repo can't be queried from it.
  def maybe_log_setup_code do
    if Application.get_env(:dissonance, :log_setup_code, true), do: log_setup_code(), else: :ok
  end

  @doc "Writes the setup code to the log when there are no accounts yet."
  def log_setup_code do
    if bootstrap?() do
      require Logger

      Logger.warning(
        "[Accounts] No accounts yet. The first account becomes the server's owner and needs " <>
          "this setup code in the invite code field: #{setup_code()}"
      )
    end

    :ok
  end

  @doc """
  Creates a password account. `attrs`: `username`, `password`, optional
  `email`, `display_name`, `invite_code` (required in `"invite"` mode, except for the
  very first account). The invite row is locked, so concurrent sign-ups
  can't exceed `max_uses`.

  `invite_code` may also be the code of a chat server's invite, where the instance allows it
  (`server_invite_signup?/0`): the account is created already in that server, or not at all,
  and the answer is `{:ok, user, server}` instead of `{:ok, user}`.
  """
  def register_with_password(attrs) when is_map(attrs) do
    Repo.transaction(fn ->
      first? = bootstrap?()
      mode = registration_mode()

      invite =
        cond do
          first? -> check_setup_code!(attrs["invite_code"])
          mode == "closed" -> Repo.rollback(:registration_closed)
          mode == "open" and blank?(attrs["invite_code"]) -> nil
          true -> lock_usable_invite!(attrs["invite_code"])
        end

      cs =
        %User{}
        |> User.registration_changeset(attrs)
        |> Ecto.Changeset.put_change(:role, if(first?, do: "owner", else: "member"))

      case Repo.insert(cs) do
        {:ok, user} -> {user, use_invite!(invite, user)}
        {:error, cs} -> Repo.rollback(cs)
      end
    end)
    |> case do
      {:ok, {user, nil}} ->
        {:ok, user}

      {:ok, {user, server}} ->
        Servers.announce_join(server)
        {:ok, user, server}

      error ->
        error
    end
  end

  # The server the invite put them in, if it is a server's.
  defp use_invite!(nil, _user), do: nil

  defp use_invite!(%AccountInvite{} = invite, user) do
    invite |> AccountInvite.use_changeset(user.id) |> Repo.update!()
    nil
  end

  defp use_invite!(%Servers.Invite{} = invite, user) do
    {server, _member} = Servers.join_with!(invite, user)
    server
  end

  defp blank?(v), do: is_nil(v) or (is_binary(v) and String.trim(v) == "")

  # The first account proves it runs the server: the code from the startup log. Nothing to
  # lock (no invite row); returns nil like the other "no invite to use up" branches.
  defp check_setup_code!(code) when is_binary(code) do
    if String.trim(code) == "" do
      Repo.rollback(:setup_code_required)
    else
      given = AccountInvite.normalize_code(code)

      if Plug.Crypto.secure_compare(given, setup_code()),
        do: nil,
        else: Repo.rollback(:invalid_setup_code)
    end
  end

  defp check_setup_code!(_), do: Repo.rollback(:setup_code_required)

  defp lock_usable_invite!(typed) when is_binary(typed) do
    code = AccountInvite.normalize_code(typed)

    query = from(i in AccountInvite, where: i.code == ^code, lock: "FOR UPDATE")

    case Repo.one(query) do
      %AccountInvite{} = i ->
        if AccountInvite.usable?(i), do: i, else: Repo.rollback(:invite_used_up)

      nil ->
        # Case matters in a server's code.
        invite = if server_invite_signup?(), do: Servers.lock_signup_invite(String.trim(typed))

        cond do
          is_nil(invite) -> Repo.rollback(:invalid_invite)
          Servers.Invite.valid?(invite) -> invite
          true -> Repo.rollback(:invite_used_up)
        end
    end
  end

  defp lock_usable_invite!(_), do: Repo.rollback(:invite_required)

  @doc """
  Verifies a username or e-mail address + password. Always spends one Argon2
  verification, even for unknown users, so timing doesn't reveal which accounts
  exist. An account without a password (it came from Google) never matches.
  """
  def authenticate_password(identifier, password)
      when is_binary(identifier) and is_binary(password) do
    user = get_user_by_login(identifier)

    cond do
      user && user.password_hash && Argon2.verify_pass(password, user.password_hash) ->
        {:ok, user}

      user && user.password_hash ->
        {:error, :invalid_credentials}

      true ->
        # Burn the same time as a real check; returns false by design.
        Argon2.no_user_verify()
        {:error, :invalid_credentials}
    end
  end

  def authenticate_password(_, _), do: {:error, :invalid_credentials}

  @doc """
  The account a sign-in names: a username, or an e-mail address (usernames cannot contain
  "@"). nil when nobody has it. Case and surrounding spaces don't matter.
  """
  def get_user_by_login(identifier) when is_binary(identifier) do
    key = identifier |> String.trim() |> String.downcase()

    if String.contains?(key, "@"),
      do: Repo.get_by(User, email: key),
      else: Repo.get_by(User, username: key)
  end

  # -- account invites (admin) ---------------------------------------------------

  @doc """
  Mints an account invite. `opts`: `max_uses` (default 1), `expires_in_hours`
  (default 168 = 7 days; `nil` = never), `note`.
  """
  def create_account_invite(%User{id: creator_id}, opts \\ %{}) do
    hours = Map.get(opts, "expires_in_hours", 168)

    expires_at =
      if is_integer(hours) and hours > 0,
        do:
          DateTime.utc_now() |> DateTime.add(hours * 3600, :second) |> DateTime.truncate(:second),
        else: nil

    %AccountInvite{}
    |> AccountInvite.changeset(%{
      code: invite_code(),
      max_uses: Map.get(opts, "max_uses", 1),
      expires_at: expires_at,
      note: Map.get(opts, "note"),
      created_by_id: creator_id
    })
    |> Repo.insert()
    |> case do
      {:ok, invite} -> {:ok, Repo.preload(invite, [:used_by, :created_by])}
      error -> error
    end
  end

  @doc """
  Mails an invite to `email`: the code and a link that opens the sign-up with it filled
  in. It only INFORMS -- nothing here uses the invite up, so the code keeps working (and
  can be revoked) exactly as before, whether or not the message arrives.

  `{:ok, %{id: id}}` means the provider accepted it; `{:error, reason}` is
  `Dissonance.Mail.error/0` or `:invalid_email`.
  """
  def deliver_account_invite(%AccountInvite{} = invite, email, opts \\ []) when is_binary(email) do
    address = email |> String.trim() |> String.downcase()

    if Regex.match?(~r/\A[^\s@]+@[^\s@]+\.[^\s@]+\z/, address) and String.length(address) <= 160 do
      inviter = opts[:inviter]
      base = Application.get_env(:dissonance, :public_url, "http://localhost:5173") |> String.trim_trailing("/")

      Dissonance.Mail.deliver(
        :invite,
        %{
          to: {"", address},
          link: base <> "/app/?invite=" <> URI.encode_www_form(invite.code),
          code: invite.code,
          inviter: inviter && (inviter.display_name || inviter.username),
          expires_at: invite.expires_at,
          lang: opts[:lang]
        },
        user_id: inviter && inviter.id
      )
    else
      {:error, :invalid_email}
    end
  end

  def list_account_invites do
    Repo.all(
      from(i in AccountInvite, order_by: [desc: i.inserted_at], preload: [:used_by, :created_by])
    )
  end

  # ---------------------------------------------------------------------------
  # Admin log
  # ---------------------------------------------------------------------------

  @doc """
  Records what an admin did: `action` (e.g. "user.promote"), what it was done to, and
  `metadata` (the IP it came from, the e-mail added...). Never makes the action fail: a
  write error is only logged.
  """
  def log_admin_action(%User{id: actor_id}, action, target_type, target_id, metadata \\ %{}) do
    %AdminLog{}
    |> AdminLog.changeset(%{
      actor_id: actor_id,
      action: action,
      target_type: target_type,
      target_id: target_id,
      metadata: metadata
    })
    |> Repo.insert()
    |> case do
      {:ok, log} ->
        {:ok, log}

      {:error, cs} ->
        require Logger
        Logger.error("[AdminLog] could not record action=#{action}: #{inspect(cs.errors)}")
        {:error, cs}
    end
  end

  @doc "The latest admin log entries, newest first, with who did each one."
  def list_admin_logs(limit \\ 200) do
    Repo.all(
      from l in AdminLog,
        order_by: [desc: l.inserted_at, desc: l.id],
        limit: ^limit,
        preload: [:actor]
    )
  end

  def delete_account_invite(id) do
    case Repo.get(AccountInvite, id) do
      nil -> {:error, :not_found}
      i -> Repo.delete(i)
    end
  end

  # 12 chars from an unambiguous alphabet (no 0/O/1/I/L), grouped for
  # reading aloud: "K7QH-M3XP-9TWD".
  defp invite_code, do: format_code(:crypto.strong_rand_bytes(12))

  defp format_code(<<_::binary-size(12)>> = bytes) do
    alphabet = ~c"23456789ABCDEFGHJKMNPQRSTUVWXYZ"

    bytes
    |> :binary.bin_to_list()
    |> Enum.map(&Enum.at(alphabet, rem(&1, length(alphabet))))
    |> Enum.chunk_every(4)
    |> Enum.map_join("-", &List.to_string/1)
  end

  defp utc_now do
    DateTime.utc_now() |> DateTime.truncate(:second)
  end
end
