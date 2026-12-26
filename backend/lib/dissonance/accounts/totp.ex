defmodule Dissonance.Accounts.Totp do
  @moduledoc """
  Time-based one-time passwords (RFC 6238): HMAC-SHA1, 30-second steps, 6 digits -- what
  every authenticator app reads from an `otpauth://` QR code.

  Pure functions plus the encryption of the stored secret, so a copy of the database alone
  doesn't give anyone the codes.

  The key is its own (`DATA_ENCRYPTION_KEY`), apart from `SECRET_KEY_BASE`: that one signs
  the session cookies and may be changed after a leak (everyone signs in again), while this
  one should almost never change. Keys are tried in order when reading:

    1. `DATA_ENCRYPTION_KEY` -- the current one; everything is written with it;
    2. `DATA_ENCRYPTION_OLD_KEYS` (comma-separated) -- keys being retired;
    3. `SECRET_KEY_BASE` -- what encrypted the secrets before there was a key of their own.

  Without `DATA_ENCRYPTION_KEY`, `SECRET_KEY_BASE` is the current key (as before). A secret
  read with an older key is written again with the current one when it's used
  (`Dissonance.Accounts.TwoFactor.check/2`), so old keys stop being needed over time.
  """

  import Bitwise, only: [&&&: 2]

  @period 30
  @digits 6
  @issuer "Dissonance"
  # Dissonance.DataEncryption's purpose: the keys these secrets were always encrypted with.
  @purpose "totp secret"

  @doc "A new random secret (20 bytes, the size RFC 4226 recommends)."
  def new_secret, do: :crypto.strong_rand_bytes(20)

  @doc "The secret as people type it into an app by hand (base32, no padding)."
  def base32(secret), do: Base.encode32(secret, padding: false)

  @doc "The `otpauth://` address the QR code carries. `account` is the name shown in the app."
  def uri(secret, account) do
    label = URI.encode(@issuer <> ":" <> account, &URI.char_unreserved?/1)

    query =
      URI.encode_query(%{
        "secret" => base32(secret),
        "issuer" => @issuer,
        "algorithm" => "SHA1",
        "digits" => @digits,
        "period" => @period
      })

    "otpauth://totp/#{label}?#{query}"
  end

  @doc "The 30-second step `unix_seconds` falls in."
  def step(unix_seconds \\ System.os_time(:second)), do: div(unix_seconds, @period)

  @doc "The code of `step` (zero-padded string)."
  def code(secret, step) do
    mac = :crypto.mac(:hmac, :sha, secret, <<step::unsigned-big-integer-size(64)>>)
    offset = :binary.last(mac) &&& 0x0F
    <<_::binary-size(offset), value::unsigned-big-integer-size(32), _::binary>> = mac

    (value &&& 0x7FFFFFFF)
    |> rem(Integer.pow(10, @digits))
    |> Integer.to_string()
    |> String.pad_leading(@digits, "0")
  end

  @doc """
  Checks `typed` against the current step and one on each side (clock drift). Returns
  `{:ok, step}` for the step it matched -- the caller refuses steps at or before the last
  one accepted, so a code works once -- or `:error`.
  """
  def verify(secret, typed, now \\ System.os_time(:second)) when is_binary(typed) do
    digits = String.replace(typed, ~r/[\s-]/, "")
    current = step(now)

    if String.match?(digits, ~r/^\d{#{@digits}}$/) do
      Enum.find_value([current, current - 1, current + 1], :error, fn s ->
        if Plug.Crypto.secure_compare(code(secret, s), digits), do: {:ok, s}
      end)
    else
      :error
    end
  end

  # -- stored secret ---------------------------------------------------------------------

  @doc "The secret encrypted for the database, with the current key."
  def encrypt(secret), do: Dissonance.DataEncryption.encrypt(secret, @purpose)

  @doc "The secret back from the database, or nil when no key reads it."
  def decrypt(stored) do
    case read(stored) do
      {secret, _current?} -> secret
      nil -> nil
    end
  end

  @doc "`{secret, current_key?}`, or nil when no key reads it."
  def read(nil), do: nil

  def read(stored), do: Dissonance.DataEncryption.read(stored, @purpose)
end
