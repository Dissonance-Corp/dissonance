defmodule Dissonance.Federation.Client do
  @moduledoc """
  Signed requests to another instance (`Dissonance.Federation.Signature`), through the guarded
  client (`Dissonance.Federation.Http`). Refuses to call an instance this one doesn't talk to.
  """

  alias Dissonance.Federation
  alias Dissonance.Federation.{Http, Keys, Peers, Signature}

  @doc """
  `method` to `path` (starting with `/api/federation/`) on `domain`, with an optional map
  `body` sent as JSON. `{:ok, status, decoded_body}` or `{:error, reason}`. `opts` go to
  `Http.request/5` (`:timeout`).
  """
  def request(domain, method, path, body \\ nil, opts \\ []) do
    if Peers.allowed?(domain) do
      url = Federation.url_of(domain) <> path
      encoded = if body, do: Jason.encode!(body)
      headers = Signature.sign(method, url, encoded, Federation.domain(), Keys.signer())

      case Http.request(method, url, headers, encoded, opts) do
        {:ok, status, _headers, response} -> {:ok, status, decode(response)}
        {:error, _} = error -> error
      end
    else
      {:error, :not_allowed}
    end
  end

  @doc """
  A signed GET of `path` on `domain` into the file `dest` (`Http.download/5`): `{:ok, size}`
  or `{:error, reason}`, with nothing left at `dest`.
  """
  def download(domain, path, dest, max_bytes, timeout) do
    if Peers.allowed?(domain) do
      url = Federation.url_of(domain) <> path
      headers = Signature.sign("GET", url, nil, Federation.domain(), Keys.signer())
      Http.download(url, headers, dest, max_bytes, timeout)
    else
      {:error, :not_allowed}
    end
  end

  defp decode(""), do: nil

  defp decode(body) do
    case Jason.decode(body) do
      {:ok, decoded} -> decoded
      _ -> nil
    end
  end
end
