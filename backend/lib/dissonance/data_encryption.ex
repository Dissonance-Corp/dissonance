defmodule Dissonance.DataEncryption do
  @moduledoc """
  Encrypts secrets kept in the database (two-factor secrets, the federation instance key) with
  `DATA_ENCRYPTION_KEY`, apart from `SECRET_KEY_BASE`: changing that one only signs everyone out.

  Keys, in the order they are tried when reading:

    1. `DATA_ENCRYPTION_KEY` -- the current one; everything is written with it;
    2. `DATA_ENCRYPTION_OLD_KEYS` (comma-separated) -- keys being retired;
    3. `SECRET_KEY_BASE` -- what was used before the data key existed.

  Without `DATA_ENCRYPTION_KEY`, `SECRET_KEY_BASE` is the current key. Each use (`purpose`)
  derives its own pair of keys, so one kind of secret can never be read as another.
  """

  @doc "`plain` encrypted with the current key, for `purpose`."
  def encrypt(plain, purpose) when is_binary(plain) and is_binary(purpose) do
    {enc, sign} = purpose |> keys() |> hd()
    Plug.Crypto.MessageEncryptor.encrypt(plain, enc, sign)
  end

  @doc "`{plain, current_key?}`, or nil when no key reads it."
  def read(nil, _purpose), do: nil

  def read(stored, purpose) when is_binary(stored) and is_binary(purpose) do
    purpose
    |> keys()
    |> Enum.with_index()
    |> Enum.find_value(fn {{enc, sign}, i} ->
      case Plug.Crypto.MessageEncryptor.decrypt(stored, enc, sign) do
        {:ok, plain} -> {plain, i == 0}
        :error -> nil
      end
    end)
  end

  @doc "The plain value, or nil when no key reads it."
  def decrypt(stored, purpose) do
    case read(stored, purpose) do
      {plain, _current?} -> plain
      nil -> nil
    end
  end

  # The keys in the order they are tried; the first one writes.
  defp keys(purpose) do
    config = Application.get_env(:dissonance, :data_encryption, [])
    session_base = Application.fetch_env!(:dissonance, DissonanceWeb.Endpoint)[:secret_key_base]
    old = Keyword.get(config, :old_keys, [])

    bases =
      case Keyword.get(config, :key) do
        key when is_binary(key) and key != "" -> [key | old] ++ [session_base]
        _ -> [session_base | old]
      end

    bases
    |> Enum.uniq()
    |> Enum.map(&{derive(&1, purpose <> " encrypt"), derive(&1, purpose <> " sign")})
  end

  defp derive(base, salt),
    do: Plug.Crypto.KeyGenerator.generate(base, salt, length: 32, cache: Plug.Crypto.Keys)
end
