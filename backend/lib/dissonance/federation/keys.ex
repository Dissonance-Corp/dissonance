defmodule Dissonance.Federation.Keys do
  @moduledoc """
  This instance's signing keys (Ed25519). Made the first time federation needs one; the
  private half is kept encrypted with `DATA_ENCRYPTION_KEY` (`Dissonance.DataEncryption`).

  A new key (`rotate/0`) is signed by the one it replaces, so peers that remember the old one
  accept it (`Dissonance.Federation.Peers`). The replaced key stays on the card, retired, for
  `@retired_days`, so requests signed just before the change still verify.
  """

  import Ecto.Query

  alias Dissonance.Repo
  alias Dissonance.Federation.Key

  @purpose "federation instance key"
  @retired_days 7
  # What a key's signature of the next one covers (domain-separated, versioned).
  @rotation_context "dissonance-federation key v1"

  @doc "The current key, made now if there is none."
  def current do
    case current_row() do
      %Key{} = key ->
        key

      nil ->
        # Two requests at once must not make two first keys.
        {:ok, key} =
          Repo.transaction(fn ->
            Repo.query!("SELECT pg_advisory_xact_lock(hashtext('federation_keys'))")
            current_row() || create!(nil)
          end)

        key
    end
  end

  defp current_row,
    do:
      Repo.one(
        from k in Key, where: is_nil(k.retired_at), order_by: [desc: k.inserted_at], limit: 1
      )

  @doc "The current key as a signer: `{key_id, fn data -> signature end}`."
  def signer do
    key = current()
    private = private(key)
    {key.key_id, fn data -> :crypto.sign(:eddsa, :none, data, [private, :ed25519]) end}
  end

  @doc "The keys on the card: the current one and the recently retired ones."
  def published do
    since = DateTime.add(DateTime.utc_now(), -@retired_days * 86_400)
    _ = current()

    from(k in Key,
      where: is_nil(k.retired_at) or k.retired_at > ^since,
      # `inserted_at` has whole seconds: alone, it ties when a key is replaced within one.
      order_by: [desc_nulls_first: k.retired_at, desc: k.inserted_at]
    )
    |> Repo.all()
    |> Enum.map(&public_view/1)
  end

  @doc "A key as the card shows it."
  def public_view(%Key{} = key) do
    %{
      id: key.key_id,
      publicKey: b64(key.public_key),
      createdAt: key.inserted_at,
      retiredAt: key.retired_at,
      signedBy: if(key.signed_by, do: %{key: key.signed_by, signature: b64(key.signature)})
    }
  end

  @doc """
  Replaces the current key with a new one it signs. Peers that remember the old key accept the
  new one; the old one stays on the card, retired, for #{@retired_days} days.
  """
  def rotate do
    Repo.transaction(fn ->
      Repo.query!("SELECT pg_advisory_xact_lock(hashtext('federation_keys'))")
      old = current()
      new = create!(old)

      old
      |> Ecto.Changeset.change(retired_at: DateTime.utc_now() |> DateTime.truncate(:second))
      |> Repo.update!()

      new
    end)
  end

  @doc "The key id of a public key: the first 12 characters of its SHA-256 (base64url)."
  def key_id(public_key) when is_binary(public_key),
    do:
      :crypto.hash(:sha256, public_key) |> Base.url_encode64(padding: false) |> binary_part(0, 12)

  @doc "What the team compares: the SHA-256 of a public key, hex in groups of four."
  def fingerprint(public_key) when is_binary(public_key) do
    :crypto.hash(:sha256, public_key)
    |> Base.encode16(case: :lower)
    |> String.graphemes()
    |> Enum.chunk_every(4)
    |> Enum.map_join(" ", &Enum.join/1)
  end

  @doc "A fingerprint with spaces and case ignored, for comparing what someone pasted."
  def normalize_fingerprint(nil), do: nil

  def normalize_fingerprint(text) when is_binary(text),
    do: text |> String.downcase() |> String.replace(~r/[^0-9a-f]/, "")

  @doc "What the old key signs when it hands over to `new_public`."
  def rotation_message(domain, new_public),
    do: <<@rotation_context, 0, byte_size(domain)::16, domain::binary, new_public::binary>>

  @doc "Whether `signature` is `signer_public`'s signature of `data`."
  def valid?(data, signature, signer_public)
      when is_binary(data) and is_binary(signature) and is_binary(signer_public) do
    byte_size(signer_public) == 32 and byte_size(signature) == 64 and
      :crypto.verify(:eddsa, :none, data, signature, [signer_public, :ed25519])
  rescue
    _ -> false
  end

  def valid?(_, _, _), do: false

  defp create!(previous) do
    {public, private} = :crypto.generate_key(:eddsa, :ed25519)

    {signed_by, signature} =
      case previous do
        nil ->
          {nil, nil}

        %Key{} = old ->
          {old.key_id,
           :crypto.sign(:eddsa, :none, rotation_message(Dissonance.Federation.domain(), public), [
             private(old),
             :ed25519
           ])}
      end

    %Key{}
    |> Ecto.Changeset.change(
      key_id: key_id(public),
      public_key: public,
      private_key: Dissonance.DataEncryption.encrypt(private, @purpose),
      signed_by: signed_by,
      signature: signature
    )
    |> Repo.insert!()
  end

  # Read with an older DATA_ENCRYPTION_KEY: written again with the current one, so the old one
  # can be dropped (as the two-factor secrets are).
  defp private(%Key{private_key: stored} = key) do
    case Dissonance.DataEncryption.read(stored, @purpose) do
      {private, true} ->
        private

      {private, false} ->
        key
        |> Ecto.Changeset.change(
          private_key: Dissonance.DataEncryption.encrypt(private, @purpose)
        )
        |> Repo.update!()

        private

      nil ->
        raise "the federation key cannot be read: DATA_ENCRYPTION_KEY changed without DATA_ENCRYPTION_OLD_KEYS"
    end
  end

  defp b64(nil), do: nil
  defp b64(bytes), do: Base.url_encode64(bytes, padding: false)
end
