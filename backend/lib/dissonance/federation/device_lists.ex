defmodule Dissonance.Federation.DeviceLists do
  @moduledoc """
  Device lists signed by the home instance (docs/federation.md 9.3).

  A person's own instance signs, with its instance key, the list it gives of their devices:

      {"v": 1, "domain": "b.example", "user": "<their id>", "accountKey": "<base64>" | null,
       "devices": [{"device", "signatureKey", "accountSignature"}, …], "at": <unix seconds>}

  The signature covers `"dissonance-federation devices v1" || 0x00 || <those exact bytes>`, and
  the list travels as `{"list": <base64url of the bytes>, "key": <key id>, "signature":
  <base64url>}`. A group's hub keeps it and passes it on unchanged, so a follower that reads a
  third instance's person through the hub checks that their home made it: a hub can't invent a
  device, or an account key, for someone of another instance.
  """

  alias Dissonance.Federation
  alias Dissonance.Federation.{Keys, Peers}

  @label "dissonance-federation devices v1"
  # A list older than this is refused: a hub can't keep passing on one its home replaced.
  @max_age 24 * 3600
  @max_future 60

  def max_age, do: @max_age

  @doc """
  The signed list of `user_id`'s `devices` (as the wire gives them) and `account_key`.
  `opts` (for tests and the cases): `domain`, `signer` (`{key_id, fun}`), `now`.
  """
  def sign(user_id, devices, account_key, opts \\ []) do
    {key_id, sign} = Keyword.get_lazy(opts, :signer, &Keys.signer/0)
    now = Keyword.get_lazy(opts, :now, fn -> System.os_time(:second) end)

    list =
      Jason.encode!(%{
        "v" => 1,
        "domain" => Keyword.get_lazy(opts, :domain, &Federation.domain/0),
        "user" => user_id,
        "accountKey" => account_key,
        "devices" => Enum.sort_by(devices, & &1["device"]),
        "at" => now
      })

    %{"list" => b64(list), "key" => key_id, "signature" => b64(sign.(message(list)))}
  end

  @doc """
  Checks a signed list of `account` of `domain`: made by `domain`'s key, about that person,
  recent. `{:ok, %{"devices" => …, "accountKey" => …}}` or `{:error, reason}`. `opts` (for
  the cases): `now`, and `key`, a function from a key id to `{:ok, public_key}`.
  """
  def verify(signed, domain, account, opts \\ [])

  def verify(%{"list" => list, "key" => key_id, "signature" => signature}, domain, account, opts)
      when is_binary(list) and is_binary(key_id) and is_binary(signature) do
    now = Keyword.get_lazy(opts, :now, fn -> System.os_time(:second) end)
    key = Keyword.get(opts, :key, &home_key(domain, &1))

    with {:ok, list} <- Base.url_decode64(list, padding: false),
         {:ok, signature} <- Base.url_decode64(signature, padding: false),
         {:ok, public} <- key.(key_id),
         true <- Keys.valid?(message(list), signature, public) || {:error, :bad_signature},
         {:ok, %{"v" => 1, "domain" => ^domain, "user" => ^account, "at" => at} = payload}
         when is_integer(at) <- Jason.decode(list),
         true <- (at > now - @max_age and at <= now + @max_future) || {:error, :stale},
         devices when is_list(devices) <- payload["devices"] do
      {:ok, %{"devices" => devices, "accountKey" => payload["accountKey"]}}
    else
      {:error, reason} when is_atom(reason) -> {:error, reason}
      _ -> {:error, :invalid}
    end
  end

  def verify(_signed, _domain, _account, _opts), do: {:error, :unsigned}

  # The home's key, as for a request it signed (`Peers.public_key/2`): the keys remembered for
  # it, a new one only when a remembered one signed it, the card read at most every few
  # seconds, and remembered from the first contact on. A key id this instance did not know was
  # taken from the card as it stood, so whoever answered for the domain at that moment could
  # sign a list.
  defp home_key(domain, key_id) do
    if domain == Federation.domain() do
      case own_key(key_id) do
        key when is_binary(key) -> {:ok, key}
        nil -> {:error, :unknown_key}
      end
    else
      Peers.public_key(domain, key_id)
    end
  end

  # One of this instance's own keys on its card (a list it signed, read back).
  defp own_key(key_id) do
    Enum.find_value(Keys.published(), fn
      %{id: ^key_id, publicKey: encoded} -> Base.url_decode64!(encoded, padding: false)
      _ -> nil
    end)
  end

  defp message(list), do: @label <> <<0>> <> list

  defp b64(bytes), do: Base.url_encode64(bytes, padding: false)
end
