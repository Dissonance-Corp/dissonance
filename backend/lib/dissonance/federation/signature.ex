defmodule Dissonance.Federation.Signature do
  @moduledoc """
  Requests between instances are signed with HTTP Message Signatures (RFC 9421), Ed25519, over
  the method, the full address, the digest of the body (RFC 9530 `Content-Digest`), the time
  and a random number:

      Content-Digest: sha-256=:<base64 of SHA-256(body)>:
      Signature-Input: sig1=("@method" "@target-uri" "content-digest");created=1731800000;nonce="…";keyid="a.example#k1";alg="ed25519"
      Signature: sig1=:<base64 signature>:

  `keyid` is `<domain>#<key id>`: the instance that signs, and which of its keys
  (`Dissonance.Federation.Keys`). A request without a body signs the digest of an empty body.

  Pure functions: `sign/4` makes the headers, `parse/1` and `verify/5` check them. Who the key
  belongs to, whether the instance is allowed, and whether the nonce was seen, is the caller's
  part (`DissonanceWeb.FederationSignaturePlug`).
  """

  @label "sig1"
  @components ["@method", "@target-uri", "content-digest"]
  @max_age 300
  @max_future 60

  @doc "How long a signature is accepted after it was made (seconds)."
  def max_age, do: @max_age

  @doc """
  The headers for a request: `[{"content-digest", …}, {"signature-input", …}, {"signature", …}]`.
  `{key_id, sign_fun}` is the signer (`Keys.signer/0`): `sign_fun` gets the signature base and
  returns the signature. `now` and `nonce` are given only by the protocol's cases
  (`design/federation/signature.json`); requests take the time and a random nonce.
  """
  def sign(method, url, body, domain, {key_id, sign_fun}, now \\ nil, nonce \\ nil) do
    now = now || System.os_time(:second)
    digest = digest(body || "")
    nonce = nonce || :crypto.strong_rand_bytes(18) |> Base.url_encode64(padding: false)
    params = params(now, nonce, domain <> "#" <> key_id)
    signature = sign_fun.(base(String.upcase(method), url, digest, params))

    [
      {"content-digest", digest},
      {"signature-input", @label <> "=" <> params},
      {"signature", @label <> "=:" <> Base.encode64(signature) <> ":"}
    ]
  end

  @doc "The `Content-Digest` of a body."
  def digest(body), do: "sha-256=:" <> Base.encode64(:crypto.hash(:sha256, body)) <> ":"

  @doc """
  Reads the signature headers (a map of lowercase names to values).
  `{:ok, %{params, domain, key_id, created, nonce, signature, digest}}` or `{:error, reason}`.
  """
  def parse(headers) do
    with {:ok, input} <- fetch(headers, "signature-input"),
         {:ok, sig} <- fetch(headers, "signature"),
         {:ok, digest} <- fetch(headers, "content-digest"),
         {:ok, params} <- member(input),
         {:ok, signature} <- signature(sig),
         {:ok, fields} <- fields(params),
         [domain, key_id] <- String.split(fields["keyid"] || "", "#", parts: 2) do
      {:ok,
       %{
         params: params,
         domain: domain,
         key_id: key_id,
         created: fields["created"],
         nonce: fields["nonce"],
         signature: signature,
         digest: digest
       }}
    else
      {:error, _} = error -> error
      _ -> {:error, :bad_signature_input}
    end
  end

  @doc """
  Checks a parsed signature against the request: the body's digest, the age, and the Ed25519
  signature with `public_key`. `:ok` or `{:error, reason}`.
  """
  def verify(parsed, method, url, body, public_key, now \\ System.os_time(:second)) do
    cond do
      not Plug.Crypto.secure_compare(parsed.digest, digest(body || "")) ->
        {:error, :digest_mismatch}

      parsed.created > now + @max_future ->
        {:error, :from_the_future}

      parsed.created < now - @max_age ->
        {:error, :expired}

      true ->
        check(parsed, method, url, public_key)
    end
  end

  defp check(parsed, method, url, public_key) do
    base = base(String.upcase(method), url, parsed.digest, parsed.params)

    if Dissonance.Federation.Keys.valid?(base, parsed.signature, public_key),
      do: :ok,
      else: {:error, :bad_signature}
  end

  @doc false
  # RFC 9421 §2.5: one line per component, then the parameters; no newline at the end.
  # (Public for the protocol's cases, design/federation/signature.json.)
  def base(method, url, digest, params) do
    [
      ~s("@method": ) <> method,
      ~s("@target-uri": ) <> url,
      ~s("content-digest": ) <> digest,
      ~s("@signature-params": ) <> params
    ]
    |> Enum.join("\n")
  end

  defp params(created, nonce, keyid) do
    components = @components |> Enum.map_join(" ", &~s("#{&1}"))
    ~s[(#{components});created=#{created};nonce="#{nonce}";keyid="#{keyid}";alg="ed25519"]
  end

  defp fetch(headers, name) do
    case Map.get(headers, name) do
      value when is_binary(value) and value != "" -> {:ok, String.trim(value)}
      _ -> {:error, :missing_signature}
    end
  end

  # Only our label, and only one signature: anything else is refused, not guessed at.
  defp member(input) do
    case String.split(input, "=", parts: 2) do
      [@label, params] -> {:ok, params}
      _ -> {:error, :bad_signature_input}
    end
  end

  defp signature(sig) do
    with [@label, ":" <> rest] <- String.split(sig, "=", parts: 2),
         encoded = String.trim_trailing(rest, ":"),
         true <- String.ends_with?(rest, ":"),
         {:ok, bytes} <- Base.decode64(encoded) do
      {:ok, bytes}
    else
      _ -> {:error, :bad_signature}
    end
  end

  # The covered components must be exactly ours, and the parameters the ones we expect.
  defp fields(params) do
    expected = "(" <> Enum.map_join(@components, " ", &~s("#{&1}")) <> ");"

    with true <- String.starts_with?(params, expected),
         rest = String.replace_prefix(params, expected, ""),
         pairs = rest |> String.split(";") |> Enum.map(&String.split(&1, "=", parts: 2)),
         true <- Enum.all?(pairs, &match?([_, _], &1)),
         map = Map.new(pairs, fn [k, v] -> {k, v} end),
         true <-
           map_size(map) == 4 and Enum.sort(Map.keys(map)) == ["alg", "created", "keyid", "nonce"],
         {created, ""} <- Integer.parse(map["created"]),
         ~s("ed25519") <- map["alg"],
         {:ok, nonce} <- quoted(map["nonce"]),
         true <- byte_size(nonce) in 16..64,
         {:ok, keyid} <- quoted(map["keyid"]) do
      {:ok, %{"created" => created, "nonce" => nonce, "keyid" => keyid}}
    else
      _ -> {:error, :bad_signature_input}
    end
  end

  defp quoted(~s(") <> rest) do
    case String.split(rest, ~s("), parts: 2) do
      [value, ""] ->
        if Regex.match?(~r/\A[\x21\x23-\x5b\x5d-\x7e]+\z/, value), do: {:ok, value}, else: :error

      _ ->
        :error
    end
  end

  defp quoted(_), do: :error
end
