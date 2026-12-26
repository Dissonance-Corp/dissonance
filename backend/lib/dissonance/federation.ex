defmodule Dissonance.Federation do
  @moduledoc """
  Federation between Dissonance instances. The design is `docs/federation.md`; this is its
  base (step 2): who this instance is, which instances it talks to, and how requests between
  them are signed, queued and received. Nothing a person uses yet.

  Configuration (`config :dissonance, Dissonance.Federation`, set from the environment in
  `config/runtime.exs`):

    * `mode` -- `:off` (default: no card, no requests in or out), `:allowlist` (only the
      instances the team added) or `:open` (any instance, except the blocked ones);
    * `domain` -- this instance's name for other instances (`FEDERATION_DOMAIN`, by default
      the host of `FRONTEND_URL` without "www."). It must never change once the instance
      federates: every address and every remembered key points at it;
    * `insecure_http` -- development only: talk to instances over plain HTTP, private
      addresses and any port allowed (two backends on one machine). Refused in production.
  """

  alias Dissonance.Federation.Keys

  @protocol "dissonance-federation"
  @versions [1]

  @modes [:off, :allowlist, :open]

  def protocol, do: @protocol
  def versions, do: @versions

  @doc "`:off`, `:allowlist` or `:open`."
  def mode do
    case config(:mode, :off) do
      mode when mode in @modes -> mode
      _ -> :off
    end
  end

  def enabled?, do: mode() != :off

  @doc "This instance's domain (with a port only when it isn't the scheme's default)."
  def domain, do: config(:domain) || default_domain()

  @doc "Where another instance reaches this one: `https://<domain>` (plain HTTP in development)."
  def base_url, do: url_of(domain())

  @doc "Where this instance reaches `domain`."
  def url_of(domain), do: scheme() <> "://" <> domain

  def insecure_http?, do: config(:insecure_http, false) == true

  defp scheme, do: if(insecure_http?(), do: "http", else: "https")

  @doc """
  The normalized form of a domain someone typed or a peer sent: lowercase, no scheme, no path,
  no trailing dot. `{:ok, domain}` or `:error`. A port is accepted only in development
  (`insecure_http`) or when it is 443 / 8443.
  """
  def normalize_domain(value) when is_binary(value) do
    candidate =
      value
      |> String.trim()
      |> String.downcase()
      |> String.replace_prefix("https://", "")
      |> String.replace_prefix("http://", "")
      |> String.trim_trailing("/")

    with true <-
           Regex.match?(
             ~r/\A[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)*\.?(:\d{1,5})?\z/,
             candidate
           ),
         [host | port] <- String.split(candidate, ":"),
         host = String.trim_trailing(host, "."),
         true <- byte_size(host) in 1..253,
         true <- port_ok?(port) do
      {:ok, if(port == [] or port == ["443"], do: host, else: host <> ":" <> hd(port))}
    else
      _ -> :error
    end
  end

  def normalize_domain(_), do: :error

  defp port_ok?([]), do: true

  defp port_ok?([port]),
    do: port in ["443", "8443"] or (insecure_http?() and String.to_integer(port) in 1..65_535)

  @doc """
  The public card (`GET /api/federation/instance`): what another instance needs to know before
  it talks to this one. Nothing in it is about a person.
  """
  def card do
    %{
      protocol: @protocol,
      versions: @versions,
      domain: domain(),
      name: blank_to_nil(System.get_env("SERVER_NAME")),
      # Where this instance's web app runs: other instances let its pages call them, with a
      # guest session's token only (docs/federation.md 7.4).
      web: web_origin(),
      keys: Keys.published(),
      # What this instance takes from others (docs/federation-protocol.md section 2).
      accepts: %{
        guests: Dissonance.Federation.Guests.accepting?(),
        friends: true,
        dm: ["direct", "group"]
      },
      software: %{
        name: "dissonance",
        version: Application.spec(:dissonance, :vsn) |> to_string(),
        # Where the source of what runs here is (the AGPL's offer to the people who use it).
        source: blank_to_nil(System.get_env("SOURCE_URL"))
      }
    }
  end

  @doc "The origin (scheme://host[:port]) of this instance's web app, from `FRONTEND_URL`."
  def web_origin do
    uri = URI.parse(System.get_env("FRONTEND_URL") || "http://localhost:5173")
    base = "#{uri.scheme}://#{uri.host}"

    if uri.port in [nil, URI.default_port(uri.scheme || "http")],
      do: base,
      else: "#{base}:#{uri.port}"
  end

  defp default_domain do
    frontend = URI.parse(System.get_env("FRONTEND_URL") || "http://localhost:4000")
    host = String.replace_prefix(frontend.host || "localhost", "www.", "")

    if frontend.port in [nil, URI.default_port(frontend.scheme || "http")],
      do: host,
      else: "#{host}:#{frontend.port}"
  end

  defp blank_to_nil(nil), do: nil

  defp blank_to_nil(s) do
    case String.trim(s) do
      "" -> nil
      trimmed -> trimmed
    end
  end

  @doc false
  def config(key, default \\ nil),
    do: :dissonance |> Application.get_env(__MODULE__, []) |> Keyword.get(key, default)
end
