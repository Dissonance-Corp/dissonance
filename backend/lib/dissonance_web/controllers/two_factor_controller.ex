defmodule DissonanceWeb.TwoFactorController do
  @moduledoc """
  Settings › My Account › two-factor sign-in (see `Dissonance.Accounts.TwoFactor`):

    GET  /api/me/2fa               {enabled, backupCodesLeft}
    POST /api/me/2fa/setup         {password}  -> {secret, uri, qr}  (qr: a PNG data URL)
    POST /api/me/2fa/enable        {code}      -> {backupCodes}      (shown this once)
    POST /api/me/2fa/disable       {code}
    POST /api/me/2fa/backup-codes  {code}      -> {backupCodes}      (the old ones stop working)

  Setup asks for the account's password again (an open session alone must not be enough to
  tie the account to someone else's phone); accounts that only sign in with Google have none
  to ask. The other steps take a current code from the app, or a backup code. Every attempt
  counts against the same limit as the sign-in codes.
  """
  use DissonanceWeb, :controller

  alias Dissonance.Accounts.TwoFactor
  alias DissonanceWeb.AuthRateLimit

  def show(conn, _params) do
    json(conn, status_json(conn.assigns.current_user))
  end

  def setup(conn, params) do
    user = conn.assigns.current_user

    with :ok <- AuthRateLimit.check_code(conn),
         :ok <- check_password(user, params["password"]),
         {:ok, s} <- TwoFactor.begin_setup(user) do
      json(conn, %{
        secret: s.secret,
        uri: s.uri,
        qr: "data:image/png;base64," <> Base.encode64(s.qr)
      })
    else
      error -> refuse(conn, error)
    end
  end

  def enable(conn, %{"code" => code}) when is_binary(code) do
    with :ok <- AuthRateLimit.check_code(conn),
         {:ok, codes} <-
           TwoFactor.enable(conn.assigns.current_user, code, conn.assigns[:auth_token]) do
      json(conn, %{backupCodes: codes})
    else
      error -> refuse(conn, error)
    end
  end

  def enable(conn, _), do: refuse(conn, {:error, :invalid})

  def disable(conn, %{"code" => code}) when is_binary(code) do
    with :ok <- AuthRateLimit.check_code(conn),
         :ok <- TwoFactor.disable(conn.assigns.current_user, code) do
      json(conn, %{status: "ok"})
    else
      error -> refuse(conn, error)
    end
  end

  def disable(conn, _), do: refuse(conn, {:error, :invalid})

  def backup_codes(conn, %{"code" => code}) when is_binary(code) do
    with :ok <- AuthRateLimit.check_code(conn),
         {:ok, codes} <- TwoFactor.regenerate_backup_codes(conn.assigns.current_user, code) do
      json(conn, %{backupCodes: codes})
    else
      error -> refuse(conn, error)
    end
  end

  def backup_codes(conn, _), do: refuse(conn, {:error, :invalid})

  defp status_json(user) do
    s = TwoFactor.status(user)
    %{enabled: s.enabled, backupCodesLeft: s.backup_codes_left}
  end

  defp check_password(%{password_hash: nil}, _), do: :ok

  defp check_password(%{password_hash: hash}, password) when is_binary(password) do
    if Argon2.verify_pass(password, hash), do: :ok, else: {:error, :wrong_password}
  end

  defp check_password(_, _) do
    Argon2.no_user_verify()
    {:error, :wrong_password}
  end

  defp refuse(conn, :blocked),
    do: error(conn, :too_many_requests, "too many attempts — wait a minute and try again")

  defp refuse(conn, {:error, :wrong_password}), do: error(conn, :unauthorized, "wrong password")

  defp refuse(conn, {:error, :invalid}),
    do: error(conn, :unprocessable_entity, "that code is not right")

  defp refuse(conn, {:error, :no_setup}), do: error(conn, :conflict, "start the setup again")

  defp refuse(conn, {:error, :already_enabled}),
    do: error(conn, :conflict, "two-factor is already on")

  defp refuse(conn, {:error, :not_enabled}), do: error(conn, :conflict, "two-factor is off")
  defp refuse(conn, _), do: error(conn, :unprocessable_entity, "that code is not right")

  defp error(conn, status, message), do: conn |> put_status(status) |> json(%{error: message})
end
