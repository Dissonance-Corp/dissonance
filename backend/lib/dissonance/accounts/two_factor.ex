defmodule Dissonance.Accounts.TwoFactor do
  @moduledoc """
  Two-factor sign-in with an authenticator app (codes in `Dissonance.Accounts.Totp`).

  Turning it on is two steps, so nobody is locked out by a QR code their app never read:

    1. `begin_setup/1` makes a secret and keeps it as *pending*; the screen shows its QR code.
    2. `enable/2` takes a first code from the app. Right: the secret becomes the account's,
       and ten backup codes are made and returned -- the only time they are shown.

  From then on every password sign-in asks for a code (`check/2`): one from the app, or a
  backup code (each works once). A code from the app also works once: the step it belongs
  to is remembered, and that step or an older one is refused afterwards. Turning it off
  (`disable/2`) and making new backup codes need a code too.

  Google sign-in is not affected: Google has its own second step.
  """
  import Ecto.Query

  alias Dissonance.Repo
  alias Dissonance.Accounts.{Totp, TotpBackupCode, User}

  @backup_count 10

  @doc "Whether two-factor is on for `user`."
  def enabled?(%User{totp_enabled_at: at, totp_secret: secret}),
    do: not is_nil(at) and not is_nil(secret)

  def enabled?(_), do: false

  @doc "What the settings screen shows: on/off and the backup codes left."
  def status(%User{} = user) do
    left =
      if enabled?(user),
        do:
          Repo.aggregate(
            from(c in TotpBackupCode, where: c.user_id == ^user.id and is_nil(c.used_at)),
            :count
          ),
        else: 0

    %{enabled: enabled?(user), backup_codes_left: left}
  end

  @doc """
  Starts the setup: a new pending secret. Returns `%{secret, uri, qr}` -- the secret in
  base32 (typed by hand), the `otpauth://` address, and the QR code as PNG bytes.
  `{:error, :already_enabled}` when it is on.
  """
  def begin_setup(%User{} = user) do
    if enabled?(user) do
      {:error, :already_enabled}
    else
      secret = Totp.new_secret()

      user
      |> Ecto.Changeset.change(totp_pending_secret: Totp.encrypt(secret))
      |> Repo.update!()

      uri = Totp.uri(secret, user.username || user.email || "account")
      qr = uri |> EQRCode.encode() |> EQRCode.png(width: 240)
      {:ok, %{secret: Totp.base32(secret), uri: uri, qr: qr}}
    end
  end

  @doc """
  Finishes the setup with the first `code` from the app. `{:ok, backup_codes}` (shown once),
  or `{:error, :no_setup | :invalid | :already_enabled}`.

  From here on a sign-in needs the app's code, so the devices trusted until now (by an
  e-mailed code) are forgotten: one of them with the password would skip the new step. The
  device doing this keeps its trust when `session_token` is its session (it just typed a
  code from the app).
  """
  def enable(user, code, session_token \\ nil)

  def enable(%User{} = user, code, session_token) when is_binary(code) do
    user = Repo.reload!(user)

    with :ok <- if(enabled?(user), do: {:error, :already_enabled}, else: :ok),
         secret when is_binary(secret) <-
           Totp.decrypt(user.totp_pending_secret) || {:error, :no_setup},
         {:ok, step} <- Totp.verify(secret, code) |> ok_or(:invalid) do
      now = utc_now()

      Repo.transaction(fn ->
        user
        |> Ecto.Changeset.change(
          totp_secret: Totp.encrypt(secret),
          totp_pending_secret: nil,
          totp_enabled_at: now,
          totp_last_step: step
        )
        |> Repo.update!()

        Dissonance.Accounts.forget_other_devices(user, session_token)
        new_backup_codes(user)
      end)
    end
  end

  def enable(_, _, _), do: {:error, :invalid}

  @doc """
  Checks a sign-in `code`: from the app (once per step) or a backup code (once). `:ok`,
  `{:ok, :backup}` when a backup code was spent, or `{:error, :invalid}`.
  """
  def check(%User{} = user, code) when is_binary(code) do
    user = Repo.reload!(user)
    {secret, current_key?} = Totp.read(user.totp_secret) || {nil, true}

    result =
      with true <- enabled?(user) and is_binary(secret),
           {:ok, step} <- Totp.verify(secret, code),
           {1, _} <- claim_step(user.id, step) do
        :ok
      else
        _ -> if spend_backup_code(user.id, code), do: {:ok, :backup}, else: {:error, :invalid}
      end

    # Read with a key being retired: written again with the current one.
    if result != {:error, :invalid} and is_binary(secret) and not current_key? do
      from(u in User, where: u.id == ^user.id) |> Repo.update_all(set: [totp_secret: Totp.encrypt(secret)])
    end

    result
  end

  def check(_, _), do: {:error, :invalid}

  @doc "Turns it off, given a current `code`. `:ok | {:error, :invalid | :not_enabled}`."
  def disable(%User{} = user, code) do
    if enabled?(user) do
      case check(user, code) do
        {:error, _} = err ->
          err

        _ ->
          Repo.transaction(fn ->
            Repo.delete_all(from(c in TotpBackupCode, where: c.user_id == ^user.id))

            user
            |> Ecto.Changeset.change(
              totp_secret: nil,
              totp_pending_secret: nil,
              totp_enabled_at: nil,
              totp_last_step: nil
            )
            |> Repo.update!()
          end)

          after_turned_off(user)
          :ok
      end
    else
      {:error, :not_enabled}
    end
  end

  @doc """
  Turns it off without a code: for someone who lost both the phone and the backup codes
  (an admin does it, see `DissonanceWeb.AdminController.reset_two_factor/2`). The person
  is e-mailed, so a reset they didn't ask for doesn't go unnoticed. `:ok | {:error, :not_enabled}`.
  """
  def reset(%User{} = user) do
    if enabled?(user) do
      Repo.transaction(fn ->
        Repo.delete_all(from(c in TotpBackupCode, where: c.user_id == ^user.id))

        user
        |> Ecto.Changeset.change(
          totp_secret: nil,
          totp_pending_secret: nil,
          totp_enabled_at: nil,
          totp_last_step: nil
        )
        |> Repo.update!()
      end)

      after_turned_off(user)

      if is_binary(user.email) do
        name = user.display_name || user.username || ""

        Dissonance.Mail.deliver(:two_factor_reset, %{to: {name, user.email}, name: name},
          user_id: user.id
        )
      end

      :ok
    else
      {:error, :not_enabled}
    end
  end

  @doc "New backup codes (the old ones stop working), given a current `code`."
  def regenerate_backup_codes(%User{} = user, code) do
    with true <- enabled?(user) || {:error, :not_enabled},
         ok when ok in [:ok, {:ok, :backup}] <- check(user, code) do
      Repo.transaction(fn -> new_backup_codes(user) end)
    end
  end

  # -- internals -----------------------------------------------------------------------

  # Accepts `step` only when it is newer than the last one accepted (atomic: two sign-ins
  # racing with the same code can't both pass).
  defp claim_step(user_id, step) do
    from(u in User,
      where: u.id == ^user_id and (is_nil(u.totp_last_step) or u.totp_last_step < ^step)
    )
    |> Repo.update_all(set: [totp_last_step: step])
  end

  defp spend_backup_code(user_id, typed) do
    hash = backup_hash(typed)

    {n, _} =
      from(c in TotpBackupCode,
        where: c.user_id == ^user_id and c.code_hash == ^hash and is_nil(c.used_at)
      )
      |> Repo.update_all(set: [used_at: utc_now()])

    n == 1
  end

  defp new_backup_codes(%User{id: user_id}) do
    Repo.delete_all(from(c in TotpBackupCode, where: c.user_id == ^user_id))
    now = utc_now()
    codes = for _ <- 1..@backup_count, do: random_backup_code()

    Repo.insert_all(
      TotpBackupCode,
      Enum.map(
        codes,
        &%{
          id: Ecto.UUID.generate(),
          user_id: user_id,
          code_hash: backup_hash(&1),
          inserted_at: now
        }
      )
    )

    codes
  end

  # "xxxx-xxxx" from an alphabet with no look-alikes (no 0/o, 1/l/i).
  @alphabet ~c"abcdefghjkmnpqrstuvwxyz23456789"
  defp random_backup_code do
    chars =
      for b <- :binary.bin_to_list(:crypto.strong_rand_bytes(8)),
          do: Enum.at(@alphabet, rem(b, length(@alphabet)))

    {a, b} = Enum.split(chars, 4)
    List.to_string(a) <> "-" <> List.to_string(b)
  end

  # Typed loosely: case, spaces and the dash don't matter.
  defp backup_hash(typed) do
    normal = typed |> String.downcase() |> String.replace(~r/[\s-]/, "")
    :crypto.hash(:sha256, normal) |> Base.url_encode64(padding: false)
  end

  # Without two-factor a team account works as a member (R9, `PlatformRole.effective/1`):
  # it leaves every server it was in hidden.
  defp after_turned_off(%User{} = user), do: Dissonance.Servers.leave_all_hidden(user)

  defp ok_or({:ok, _} = ok, _), do: ok
  defp ok_or(_, reason), do: {:error, reason}

  defp utc_now, do: DateTime.utc_now() |> DateTime.truncate(:second)
end
