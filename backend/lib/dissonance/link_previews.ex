defmodule Dissonance.LinkPreviews do
  @moduledoc """
  Link previews: after a message with links is saved or edited, the server
  fetches each link once (up to 3 per message), reads its title, description, site and
  image (OpenGraph, then `<title>`), stores them on the message as `embeds` and pushes
  `message_embeds` to the chat. Each URL is cached in Redis for a day, so everyone gets the
  same card and the page is asked once.

  The server fetches, not the apps: readers' IP addresses never reach the linked site, and
  the preview image goes through `/api/link-previews/image` too (a signed URL, so that route
  can't be used to fetch anything else).

  Guards against making the server reach places it shouldn't (SSRF):
  - http(s) only, ports 80/443/8080/8443;
  - the host is resolved once, every address it resolves to must be public (no loopback,
    private, link-local, carrier-grade NAT, multicast, documentation or cloud metadata
    ranges, IPv4-mapped IPv6 included), and the connection goes to that checked address
    (with the real host name for TLS and `Host`), so DNS can't change the answer between
    check and connect;
  - redirects are followed by hand, at most 3, each one checked the same way;
  - 5 s for everything, at most 2 MB of HTML (5 MB for an image), no cookies sent.

  Not fetched: links inside code, links written as `<https://…>`, and direct image links.

  A direct image link (`…/x.png`) is shown by the apps, and it goes through the same signed
  route (`image_links/1`, sent with each message as `images`), so readers never fetch it from
  its site either. Before, every reader's app did, and whoever posted it learned their
  addresses. The GIF providers' hosts (`gif_host?/1`) stay direct: the GIF picker loads from
  them anyway, and their files are big.
  """

  require Logger
  import Bitwise

  @max_links 3
  @timeout 5_000
  # Big pages put their OpenGraph tags late (YouTube: ~790 KB into a 1.4 MB page).
  @max_html 2_000_000
  @max_image 5_000_000
  @max_redirects 3
  @cache_seconds 86_400
  @retry_seconds 600
  @allowed_ports [80, 443, 8080, 8443]
  @image_types ~w(image/png image/jpeg image/gif image/webp)
  # Image links signed per message: a long list of them costs only a little each.
  @max_images 20

  # -------------------------------------------------------------------------
  # Which links
  # -------------------------------------------------------------------------

  @doc "The links of a message that get a card: up to 3, in order, no repeats."
  def urls(content) when is_binary(content) do
    content
    # Code (fenced and inline) and <links> are left alone.
    |> String.replace(~r/```[\s\S]*?```/, " ")
    |> String.replace(~r/`[^`\n]*`/, " ")
    |> String.replace(~r/<https?:\/\/[^>\s]+>/, " ")
    |> then(&Regex.scan(~r/https?:\/\/[^\s<>]+/, &1))
    |> Enum.map(fn [url] -> String.trim_trailing(url, ".") |> String.trim_trailing(",") |> trim_closers() end)
    |> Enum.reject(&image_url?/1)
    |> Enum.uniq()
    |> Enum.take(@max_links)
  end

  def urls(_), do: []

  # "(veja https://x.com/a)" keeps the parenthesis out; "…/wiki/A_(b)" keeps its own.
  defp trim_closers(url) do
    cond do
      String.ends_with?(url, ")") and count(url, "(") < count(url, ")") -> trim_closers(String.slice(url, 0..-2//1))
      String.ends_with?(url, ["!", "?", ";", ":", "'", "\""]) -> trim_closers(String.slice(url, 0..-2//1))
      true -> url
    end
  end

  defp count(s, char), do: s |> String.graphemes() |> Enum.count(&(&1 == char))

  defp image_url?(url) do
    path = url |> URI.parse() |> Map.get(:path, "") |> to_string() |> String.downcase()
    String.ends_with?(path, [".png", ".jpg", ".jpeg", ".gif", ".webp"])
  end

  @doc """
  The direct image links of a message's text, each with the signed address the apps show it
  from: `%{"as written" => "/api/link-previews/image?u=…&s=…"}`. A link is cut where the apps
  cut it (at whitespace, without trailing `.,!?:;)`), so they find it by the same text; `www.`
  is fetched as https. The GIF providers' links are left out: the apps load those directly.
  """
  def image_links(content) when is_binary(content) do
    ~r/(?:https?:\/\/|www\.)\S+/
    |> Regex.scan(content)
    |> Enum.map(fn [raw] -> String.replace(raw, ~r/[.,!?:;)]+$/, "") end)
    |> Enum.uniq()
    |> Enum.flat_map(fn written ->
      url = if String.starts_with?(written, "www."), do: "https://" <> written, else: written
      proxied = image_url?(url) and not gif_host?(url) and proxied(url)
      if proxied, do: [{written, proxied}], else: []
    end)
    |> Enum.take(@max_images)
    |> Map.new()
  end

  def image_links(_), do: %{}

  @doc "A GIF provider's host (GIPHY, KLIPY): the apps show its links directly."
  def gif_host?(url) do
    host = url |> URI.parse() |> Map.get(:host) |> to_string() |> String.downcase()
    Enum.any?(~w(giphy.com klipy.com), &(host == &1 or String.ends_with?(host, "." <> &1)))
  end

  # -------------------------------------------------------------------------
  # After a message is saved or edited
  # -------------------------------------------------------------------------

  @doc """
  Fetches the previews of a message in the background and, when they change, stores
  them and pushes `message_embeds` %{id, embeds} to `topic`. `schema` is the message's
  Ecto schema (channel or DM message). Nothing happens when previews are off (tests).
  """
  def schedule(schema, %{id: id, content: content} = message, topic) do
    if enabled?() and not Map.get(message, :embeds_suppressed, false) do
      Task.Supervisor.start_child(Dissonance.TaskSupervisor, fn -> refresh(schema, id, content, topic) end)
    end

    :ok
  end

  @doc "The work `schedule/3` does, run in place (tests call it directly)."
  def refresh(schema, id, content, topic) do
    embeds = content |> urls() |> Enum.flat_map(&card_list/1)

    # The message may have been edited or hidden meanwhile: only the text we read counts.
    with %{content: ^content, embeds_suppressed: false} = msg <- Dissonance.Repo.get(schema, id),
         true <- (msg.embeds || []) != embeds do
      msg |> Ecto.Changeset.change(embeds: embeds) |> Dissonance.Repo.update!()
      DissonanceWeb.Endpoint.broadcast(topic, "message_embeds", %{id: id, embeds: embeds})
    end

    :ok
  end

  defp card_list(url) do
    case preview(url) do
      {:ok, card} -> [card]
      :error -> []
    end
  end

  @doc """
  The card of one URL: `{:ok, %{"url", "title", "description", "siteName", "image"}}` or
  `:error` (no title nor description, not HTML, refused, too slow…). Cached a day.
  """
  def preview(url) do
    key = "lp:" <> Base.url_encode64(:crypto.hash(:sha256, url), padding: false)

    case cache_get(key) do
      {:ok, :none} ->
        :error

      {:ok, card} ->
        {:ok, card}

      :miss ->
        # A page with no card is asked again after 10 minutes (it may have been down).
        case fetch_card(url) do
          {:ok, card} ->
            cache_put(key, card)
            {:ok, card}

          :error ->
            cache_put(key, :none, @retry_seconds)
            :error
        end
    end
  end

  defp fetch_card(url) do
    with {:ok, final_url, _headers, body} <- get(url, :html),
         {:ok, card} <- parse(body, final_url) do
      {:ok, card}
    else
      _ -> :error
    end
  rescue
    e ->
      Logger.warning("[LinkPreviews] #{url}: #{Exception.message(e)}")
      :error
  end

  defp cache_get(key) do
    case Redix.command(:redix, ["GET", key]) do
      {:ok, nil} -> :miss
      {:ok, bin} -> {:ok, :erlang.binary_to_term(bin, [:safe])}
      _ -> :miss
    end
  catch
    :exit, _ -> :miss
  end

  defp cache_put(key, value, seconds \\ @cache_seconds) do
    Redix.command(:redix, ["SET", key, :erlang.term_to_binary(value), "EX", Integer.to_string(seconds)])
  catch
    :exit, _ -> :ok
  end

  # -------------------------------------------------------------------------
  # Reading the page
  # -------------------------------------------------------------------------

  @doc false
  def parse(body, url) do
    html = if String.valid?(body), do: body, else: :unicode.characters_to_binary(body, :latin1)
    head = html |> String.split(~r/<\/head>/i, parts: 2) |> hd()
    meta = metas(head)
    pick = fn keys -> Enum.find_value(keys, &(meta[&1] |> clean())) end

    title = pick.(["og:title", "twitter:title"]) || title_tag(head)
    description = pick.(["og:description", "twitter:description", "description"])

    if is_nil(title) and is_nil(description) do
      :error
    else
      host = URI.parse(url).host |> to_string() |> String.replace_prefix("www.", "")

      {:ok,
       %{
         "url" => url,
         "title" => title && String.slice(title, 0, 200),
         "description" => description && String.slice(description, 0, 300),
         "siteName" => pick.(["og:site_name"]) || host,
         "image" => image(pick.(["og:image", "og:image:url", "twitter:image"]), url)
       }}
    end
  end

  defp metas(head) do
    ~r/<meta\b([^>]*)>/i
    |> Regex.scan(head)
    |> Enum.reduce(%{}, fn [_, attrs], acc ->
      a = attributes(attrs)
      key = (a["property"] || a["name"]) |> to_string() |> String.downcase()
      if key != "" and a["content"], do: Map.put_new(acc, key, a["content"]), else: acc
    end)
  end

  defp attributes(attrs) do
    ~r/([\w:-]+)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+))/
    |> Regex.scan(attrs)
    |> Map.new(fn [_, name | values] -> {String.downcase(name), Enum.find(values, "", &(&1 != ""))} end)
  end

  defp title_tag(head) do
    case Regex.run(~r/<title[^>]*>([\s\S]*?)<\/title>/i, head) do
      [_, t] -> clean(t)
      _ -> nil
    end
  end

  defp clean(nil), do: nil

  defp clean(text) do
    text
    |> decode_entities()
    |> String.replace(~r/\s+/, " ")
    |> String.trim()
    |> case do
      "" -> nil
      t -> t
    end
  end

  defp decode_entities(text) do
    text
    |> String.replace(~r/&#(\d+);/, fn m -> m |> String.slice(2..-2//1) |> String.to_integer() |> safe_char() end)
    |> String.replace(~r/&#x([0-9a-fA-F]+);/, fn m -> m |> String.slice(3..-2//1) |> String.to_integer(16) |> safe_char() end)
    |> String.replace(["&quot;", "&#39;", "&apos;", "&lt;", "&gt;", "&nbsp;", "&amp;"], fn
      "&quot;" -> "\""
      "&#39;" -> "'"
      "&apos;" -> "'"
      "&lt;" -> "<"
      "&gt;" -> ">"
      "&nbsp;" -> " "
      "&amp;" -> "&"
    end)
  end

  defp safe_char(n) when n in 32..0x10FFFF and n not in 0xD800..0xDFFF, do: <<n::utf8>>
  defp safe_char(_), do: ""

  # The page's image, through our own route (signed), so readers never fetch it directly.
  defp image(nil, _page), do: nil

  defp image(src, page) do
    page |> URI.merge(src) |> URI.to_string() |> proxied()
  rescue
    _ -> nil
  end

  defp proxied(abs) do
    if String.starts_with?(abs, ["http://", "https://"]) and byte_size(abs) <= 2048,
      do: "/api/link-previews/image?" <> URI.encode_query(%{"u" => abs, "s" => sign(abs)}),
      else: nil
  end

  @doc "The signature of an image URL (only URLs we produced are proxied)."
  def sign(url) do
    secret = Application.get_env(:dissonance, DissonanceWeb.Endpoint)[:secret_key_base] || ""
    :crypto.mac(:hmac, :sha256, secret, "link-preview-image:" <> url) |> binary_part(0, 16) |> Base.url_encode64(padding: false)
  end

  def valid_signature?(url, sig) when is_binary(url) and is_binary(sig), do: Plug.Crypto.secure_compare(sign(url), sig)
  def valid_signature?(_, _), do: false

  @doc """
  The image behind a signed preview URL: `{:ok, content_type, bytes}` (png, jpeg, gif or
  webp, up to 5 MB; never SVG) or `:error`. Images up to 512 KB are cached a day.
  """
  def image_bytes(url) do
    key = "lpi:" <> Base.url_encode64(:crypto.hash(:sha256, url), padding: false)

    case cache_get(key) do
      {:ok, {type, bytes}} ->
        {:ok, type, bytes}

      _ ->
        with {:ok, _final, headers, body} <- get(url, :image),
             type when type in @image_types <- content_type(headers) do
          # Redis holds everything in memory: only small images are kept (the
          # response itself is cacheable for a day by whoever shows it).
          if byte_size(body) <= 512_000, do: cache_put(key, {type, body})
          {:ok, type, body}
        else
          _ -> :error
        end
    end
  end

  # -------------------------------------------------------------------------
  # Fetching, with the SSRF guards
  # -------------------------------------------------------------------------

  defp get(url, kind, redirects \\ @max_redirects, deadline \\ nil) do
    deadline = deadline || System.monotonic_time(:millisecond) + @timeout

    with %URI{scheme: scheme, host: host} = uri when scheme in ["http", "https"] and is_binary(host) and host != "" <- URI.parse(url),
         true <- port_allowed?(uri.port),
         {:ok, ip} <- resolve_public(host),
         {:ok, status, headers, body} <- request(uri, ip, kind, deadline) do
      location = header(headers, "location")

      cond do
        status in 300..399 and is_binary(location) and redirects > 0 ->
          get(uri |> URI.merge(location) |> URI.to_string(), kind, redirects - 1, deadline)

        status == 200 and kind == :html and html?(headers) ->
          {:ok, url, headers, body}

        status == 200 and kind == :image ->
          {:ok, url, headers, body}

        true ->
          :error
      end
    else
      _ -> :error
    end
  end

  defp html?(headers), do: content_type(headers) in ["text/html", "application/xhtml+xml"]

  defp content_type(headers) do
    (header(headers, "content-type") || "") |> String.split(";") |> hd() |> String.trim() |> String.downcase()
  end

  defp header(headers, name), do: Enum.find_value(headers, fn {k, v} -> if String.downcase(k) == name, do: v end)

  defp request(uri, ip, kind, deadline) do
    path = (uri.path || "/") <> if(uri.query, do: "?" <> uri.query, else: "")
    max = if kind == :image, do: @max_image, else: @max_html
    accept = if kind == :image, do: "image/png,image/jpeg,image/gif,image/webp", else: "text/html,application/xhtml+xml"

    headers = [
      {"user-agent", "Mozilla/5.0 (compatible; DissonanceLinkPreview/1.0)"},
      {"accept", accept},
      {"accept-language", "pt-BR,pt;q=0.9,en;q=0.8"}
    ]

    # The checked address, with the real name for Host, SNI and the certificate.
    opts = [
      hostname: uri.host,
      mode: :passive,
      protocols: [:http1],
      transport_opts: [timeout: left(deadline)]
    ]

    with {:ok, conn} <- Mint.HTTP.connect(String.to_existing_atom(uri.scheme), ip_string(ip), uri.port, opts),
         {:ok, conn, ref} <- Mint.HTTP.request(conn, "GET", path, headers, nil) do
      result = receive_response(conn, ref, max, deadline, %{status: nil, headers: [], body: [], size: 0})
      result
    else
      _ -> :error
    end
  end

  defp receive_response(conn, ref, max, deadline, acc) do
    case Mint.HTTP.recv(conn, 0, max(left(deadline), 1)) do
      {:ok, conn, responses} ->
        acc = Enum.reduce(responses, acc, &collect(&1, ref, &2))

        cond do
          acc[:done] == true or acc.size >= max ->
            Mint.HTTP.close(conn)
            # An image cut short is no image; HTML is read as far as it came.
            if acc.size > max and max == @max_image,
              do: :error,
              else: {:ok, acc.status, acc.headers, acc.body |> Enum.reverse() |> IO.iodata_to_binary() |> binary_slice(0, max)}

          left(deadline) <= 0 ->
            Mint.HTTP.close(conn)
            :error

          true ->
            receive_response(conn, ref, max, deadline, acc)
        end

      {:error, conn, _reason, _} ->
        Mint.HTTP.close(conn)
        :error
    end
  end

  defp collect({:status, ref, s}, ref, acc), do: %{acc | status: s}
  defp collect({:headers, ref, h}, ref, acc), do: %{acc | headers: acc.headers ++ h}
  defp collect({:data, ref, d}, ref, acc), do: %{acc | body: [d | acc.body], size: acc.size + byte_size(d)}
  defp collect({:done, ref}, ref, acc), do: Map.put(acc, :done, true)
  defp collect(_, _, acc), do: acc

  defp left(deadline), do: deadline - System.monotonic_time(:millisecond)

  defp ip_string(ip), do: ip |> :inet.ntoa() |> to_string()

  @doc """
  The address to connect to, when every address the host resolves to is public:
  `{:ok, ip}` or `{:error, :private}` / `{:error, :nxdomain}`.
  """
  def resolve_public(host) do
    charlist = String.to_charlist(host)

    ips =
      case :inet.parse_address(charlist) do
        {:ok, ip} -> [ip]
        _ -> resolved(charlist, :inet) ++ resolved(charlist, :inet6)
      end

    cond do
      ips == [] -> {:error, :nxdomain}
      allow_private?() -> {:ok, hd(ips)}
      Enum.all?(ips, &public_ip?/1) -> {:ok, hd(ips)}
      true -> {:error, :private}
    end
  end

  defp resolved(host, family) do
    case :inet.getaddrs(host, family) do
      {:ok, ips} -> ips
      _ -> []
    end
  end

  @doc "Whether an address is on the public internet."
  def public_ip?({a, b, c, _d}) do
    not (a == 0 or a == 10 or a == 127 or a >= 224 or
           (a == 100 and b >= 64 and b <= 127) or
           (a == 169 and b == 254) or
           (a == 172 and b >= 16 and b <= 31) or
           (a == 192 and b == 168) or
           # 192.0.0.0/24 (protocol assignments), 192.0.2.0/24, 198.51.100.0/24 and
           # 203.0.113.0/24 (documentation), 198.18.0.0/15 (benchmarking).
           (a == 192 and b == 0 and c in [0, 2]) or
           (a == 198 and (b == 18 or b == 19)) or
           (a == 198 and b == 51 and c == 100) or
           (a == 203 and b == 0 and c == 113))
  end

  def public_ip?({0, 0, 0, 0, 0, 0xFFFF, hi, lo}), do: public_ip?(v4(hi, lo))
  def public_ip?({0x64, 0xFF9B, 0, 0, 0, 0, hi, lo}), do: public_ip?(v4(hi, lo))
  # IPv4-compatible (::a.b.c.d, deprecated) and 6to4 (2002:aabb:ccdd::/48): the IPv4 inside.
  def public_ip?({0, 0, 0, 0, 0, 0, hi, lo}) when hi != 0, do: public_ip?(v4(hi, lo))
  def public_ip?({0x2002, hi, lo, _, _, _, _, _}), do: public_ip?(v4(hi, lo))
  # Teredo (2001:0::/32) tunnels to an address that can't be checked here.
  def public_ip?({0x2001, 0, _, _, _, _, _, _}), do: false

  def public_ip?({w1, _, _, _, _, _, _, _} = ip) do
    not (ip == {0, 0, 0, 0, 0, 0, 0, 0} or ip == {0, 0, 0, 0, 0, 0, 0, 1} or
           (w1 &&& 0xFE00) == 0xFC00 or (w1 &&& 0xFFC0) == 0xFE80 or (w1 &&& 0xFF00) == 0xFF00 or
           w1 == 0x2001 and elem(ip, 1) == 0x0DB8)
  end

  defp v4(hi, lo), do: {hi >>> 8, hi &&& 0xFF, lo >>> 8, lo &&& 0xFF}

  defp enabled?, do: config(:enabled, true)
  defp allow_private?, do: config(:allow_private, false)
  # Web ports only; tests serve pages on a random local port (`any_port`).
  defp port_allowed?(port), do: port in @allowed_ports or (is_integer(port) and config(:any_port, false))
  defp config(key, default), do: :dissonance |> Application.get_env(__MODULE__, []) |> Keyword.get(key, default)
end
