defmodule Dissonance.LinkPreviewsTest.Site do
  @moduledoc false
  use Plug.Router
  plug :match
  plug :dispatch

  get "/page" do
    html = ~s(<html><head><title>Ignored</title>
      <meta property="og:title" content="Caf&#233; &amp; Cia">
      <meta property="og:description" content="Um lugar &quot;bom&quot;">
      <meta property="og:site_name" content="Cafeteria">
      <meta property="og:image" content="/foto.png">
      </head><body>x</body></html>)
    conn |> put_resp_content_type("text/html") |> send_resp(200, html)
  end

  # Sent in pieces, like real sites: the reader must keep going until the end.
  get "/slow" do
    conn = conn |> put_resp_content_type("text/html") |> send_chunked(200)
    {:ok, conn} = chunk(conn, "<html><head>")
    Process.sleep(150)
    {:ok, conn} = chunk(conn, ~s(<meta property="og:title" content="Aos poucos">))
    Process.sleep(150)
    {:ok, conn} = chunk(conn, "</head></html>")
    conn
  end

  get "/only-title" do
    conn |> put_resp_content_type("text/html") |> send_resp(200, "<html><head><title> Só   o título </title></head></html>")
  end

  get "/nothing" do
    conn |> put_resp_content_type("text/html") |> send_resp(200, "<html><head></head><body>sem nada</body></html>")
  end

  get "/json" do
    conn |> put_resp_content_type("application/json") |> send_resp(200, ~s({"title": "x"}))
  end

  get "/hop" do
    conn |> put_resp_header("location", "/page") |> send_resp(302, "")
  end

  get "/loop" do
    conn |> put_resp_header("location", "/loop") |> send_resp(302, "")
  end

  get "/foto.png" do
    conn |> put_resp_content_type("image/png") |> send_resp(200, <<137, 80, 78, 71, 13, 10, 26, 10>>)
  end

  get "/evil.svg" do
    conn |> put_resp_content_type("image/svg+xml") |> send_resp(200, "<svg onload='alert(1)'/>")
  end
end

defmodule Dissonance.LinkPreviewsTest do
  @moduledoc """
  Link previews: which links, the SSRF guards, reading a page, the image route
  and the card reaching the message. Pages come from a small site served on 127.0.0.1, so
  these tests allow private addresses (the guard itself is tested with it off).
  """
  use DissonanceWeb.ConnCase, async: false

  import Phoenix.ChannelTest, except: [connect: 2, connect: 3, push: 3]
  require Phoenix.ChannelTest

  alias Dissonance.{Accounts, LinkPreviews, Messaging, Servers}
  alias Dissonance.Accounts.User
  alias Dissonance.Channels.Channel
  alias Dissonance.Messaging.Message

  @endpoint DissonanceWeb.Endpoint

  setup do
    before = Application.get_env(:dissonance, LinkPreviews)
    # The site is on 127.0.0.1 and a random port: both allowed here only.
    Application.put_env(:dissonance, LinkPreviews, enabled: false, allow_private: true, any_port: true)
    on_exit(fn -> Application.put_env(:dissonance, LinkPreviews, before) end)

    {:ok, pid} = start_supervised({Bandit, plug: Dissonance.LinkPreviewsTest.Site, scheme: :http, ip: {127, 0, 0, 1}, port: 0})
    {:ok, {_ip, port}} = ThousandIsland.listener_info(pid)
    %{site: "http://127.0.0.1:#{port}"}
  end

  describe "which links" do
    test "up to 3, in order, without code, <links>, images or repeats" do
      text = """
      veja https://a.com/x, e (https://b.com/y) também https://a.com/x
      `https://code.com` <https://quiet.com> https://img.com/f.png
      ```
      https://block.com
      ```
      https://c.com/wiki/A_(b) https://d.com
      """

      assert LinkPreviews.urls(text) == ["https://a.com/x", "https://b.com/y", "https://c.com/wiki/A_(b)"]
    end

    test "image links go through our signed route, keyed as the apps cut them; GIF providers stay direct" do
      text = "olha https://img.com/f.png, (www.img.com/g.JPG) https://site.com/page https://media2.giphy.com/media/x/giphy.gif https://static.klipy.com/a.gif"
      images = LinkPreviews.image_links(text)

      assert Map.keys(images) |> Enum.sort() == ["https://img.com/f.png", "www.img.com/g.JPG"]

      for {written, proxied} <- images do
        url = if String.starts_with?(written, "www."), do: "https://" <> written, else: written
        %{"u" => ^url, "s" => sig} = proxied |> URI.parse() |> Map.fetch!(:query) |> URI.decode_query()
        assert String.starts_with?(proxied, "/api/link-previews/image?")
        assert LinkPreviews.valid_signature?(url, sig)
      end

      assert LinkPreviews.image_links(nil) == %{}
      assert LinkPreviews.image_links("nada aqui https://site.com/x") == %{}
    end
  end

  describe "the address guard" do
    test "private, loopback, link-local, metadata and mapped addresses are refused" do
      for ip <- [{127, 0, 0, 1}, {10, 1, 2, 3}, {172, 16, 0, 1}, {192, 168, 1, 1}, {169, 254, 169, 254}, {100, 64, 0, 1}, {0, 0, 0, 0},
                 {224, 0, 0, 1}, {203, 0, 113, 5}, {0, 0, 0, 0, 0, 0, 0, 1}, {0xFE80, 0, 0, 0, 0, 0, 0, 1}, {0xFD00, 0, 0, 0, 0, 0, 0, 1},
                 {0, 0, 0, 0, 0, 0xFFFF, 0x7F00, 1}, {0x64, 0xFF9B, 0, 0, 0, 0, 0x0A00, 1},
                 {0, 0, 0, 0, 0, 0, 0x7F00, 1}, {0x2002, 0x0A00, 1, 0, 0, 0, 0, 1}, {0x2001, 0, 1, 2, 3, 4, 5, 6}] do
        refute LinkPreviews.public_ip?(ip), inspect(ip)
      end

      for ip <- [{8, 8, 8, 8}, {203, 0, 1, 1}, {1, 1, 1, 1}, {0x2606, 0x4700, 0, 0, 0, 0, 0, 0x1111}] do
        assert LinkPreviews.public_ip?(ip), inspect(ip)
      end
    end

    test "with private addresses not allowed, localhost is not fetched" do
      Application.put_env(:dissonance, LinkPreviews, enabled: false, allow_private: false)
      assert {:error, :private} = LinkPreviews.resolve_public("localhost")
      assert {:error, :private} = LinkPreviews.resolve_public("127.0.0.1")
      assert {:error, :private} = LinkPreviews.resolve_public("169.254.169.254")
    end

    test "a page on a non-web port is not fetched", %{site: site} do
      Application.put_env(:dissonance, LinkPreviews, enabled: false, allow_private: true, any_port: false)
      assert :error = LinkPreviews.preview(site <> "/page?v=#{System.unique_integer()}")
    end
  end

  describe "reading a page" do
    test "OpenGraph first, entities decoded, the image signed through our route", %{site: site} do
      assert {:ok, card} = LinkPreviews.preview(site <> "/page?v=#{System.unique_integer()}")
      assert card["title"] == "Café & Cia"
      assert card["description"] == ~s(Um lugar "bom")
      assert card["siteName"] == "Cafeteria"
      assert "/api/link-previews/image?" <> query = card["image"]
      %{"u" => img, "s" => sig} = URI.decode_query(query)
      assert img == site <> "/foto.png"
      assert LinkPreviews.valid_signature?(img, sig)
    end

    test "<title> when there is no OpenGraph; nothing to show is no card", %{site: site} do
      assert {:ok, %{"title" => "Só o título", "siteName" => "127.0.0.1"}} = LinkPreviews.preview(site <> "/only-title?v=#{System.unique_integer()}")
      assert :error = LinkPreviews.preview(site <> "/nothing?v=#{System.unique_integer()}")
      assert :error = LinkPreviews.preview(site <> "/json?v=#{System.unique_integer()}")
    end

    test "a page that arrives in pieces is read to the end", %{site: site} do
      assert {:ok, %{"title" => "Aos poucos"}} = LinkPreviews.preview(site <> "/slow?v=#{System.unique_integer()}")
    end

    test "redirects are followed, at most 3", %{site: site} do
      assert {:ok, %{"siteName" => "Cafeteria"}} = LinkPreviews.preview(site <> "/hop?v=#{System.unique_integer()}")
      assert :error = LinkPreviews.preview(site <> "/loop?v=#{System.unique_integer()}")
    end

    test "the image route serves signed images only, never SVG", %{conn: conn, site: site} do
      png = site <> "/foto.png?v=#{System.unique_integer()}"
      resp = get(conn, ~p"/api/link-previews/image", %{u: png, s: LinkPreviews.sign(png)})
      assert response(resp, 200) == <<137, 80, 78, 71, 13, 10, 26, 10>>
      assert get_resp_header(resp, "content-type") |> hd() =~ "image/png"

      assert build_conn() |> get(~p"/api/link-previews/image", %{u: png, s: "forged"}) |> json_response(403)

      svg = site <> "/evil.svg"
      assert build_conn() |> get(~p"/api/link-previews/image", %{u: svg, s: LinkPreviews.sign(svg)}) |> json_response(404)
    end
  end

  describe "the card on the message" do
    setup do
      n = System.unique_integer([:positive])
      ana = %User{} |> User.changeset(%{email: "lp_#{n}@x.com", google_sub: "lp_#{n}", display_name: "Ana"}) |> Repo.insert!()
      bob = %User{} |> User.changeset(%{email: "lpb_#{n}@x.com", google_sub: "lpb_#{n}", display_name: "Bob"}) |> Repo.insert!()
      {:ok, server} = Servers.create_server(ana, %{name: "Links"})
      {:ok, _} = Servers.add_member(server, bob)
      channel = Repo.get_by!(Channel, server_id: server.id, is_default: true)
      %{ana: ana, bob: bob, channel: channel}
    end

    test "refresh stores the cards and pushes them; the history carries them", %{conn: conn, ana: ana, channel: channel, site: site} do
      url = site <> "/page?v=#{System.unique_integer()}"
      {:ok, msg} = Messaging.create_message(%{content: "olha #{url}", channel_id: channel.id, author_id: ana.id})
      DissonanceWeb.Endpoint.subscribe("channel:#{channel.id}")

      :ok = LinkPreviews.refresh(Message, msg.id, msg.content, "channel:#{channel.id}")
      assert_receive %Phoenix.Socket.Broadcast{event: "message_embeds", payload: %{id: id, embeds: [%{"siteName" => "Cafeteria"}]}}, 1_000
      assert id == msg.id

      [listed] =
        conn
        |> init_test_session(%{token: elem(elem(Accounts.create_session(ana), 1), 0)})
        |> get(~p"/api/channels/#{channel.id}/messages")
        |> json_response(200)
        |> Map.fetch!("messages")
        |> Enum.filter(&(&1["id"] == msg.id))

      assert [%{"title" => _}] = listed["embeds"]
    end

    test "a message carries its image links through our route, also after an edit", %{conn: conn, ana: ana, channel: channel} do
      {:ok, msg} = Messaging.create_message(%{content: "olha https://img.com/f.png", channel_id: channel.id, author_id: ana.id})
      token = elem(elem(Accounts.create_session(ana), 1), 0)

      [listed] =
        conn
        |> init_test_session(%{token: token})
        |> get(~p"/api/channels/#{channel.id}/messages")
        |> json_response(200)
        |> Map.fetch!("messages")
        |> Enum.filter(&(&1["id"] == msg.id))

      assert %{"https://img.com/f.png" => "/api/link-previews/image?" <> _} = listed["images"]

      socket = join_as(ana, "channel:#{channel.id}")
      ref = Phoenix.ChannelTest.push(socket, "edit_message", %{"message_id" => msg.id, "content" => "agora https://img.com/g.webp"})
      assert_reply ref, :ok, %{}, 1_000
      assert_broadcast "message_edited", %{images: %{"https://img.com/g.webp" => "/api/link-previews/image?" <> _}}, 1_000
    end

    test "only the author removes the cards, and then they stay off", %{ana: ana, bob: bob, channel: channel} do
      {:ok, msg} = Messaging.create_message(%{content: "https://example.com", channel_id: channel.id, author_id: ana.id})
      msg |> Ecto.Changeset.change(embeds: [%{"url" => "https://example.com", "title" => "Ex"}]) |> Repo.update!()

      bob_socket = join_as(bob, "channel:#{channel.id}")
      ref = Phoenix.ChannelTest.push(bob_socket, "suppress_embeds", %{"message_id" => msg.id})
      assert_reply ref, :error, %{reason: "not_author"}, 1_000

      ana_socket = join_as(ana, "channel:#{channel.id}")
      ref = Phoenix.ChannelTest.push(ana_socket, "suppress_embeds", %{"message_id" => msg.id})
      assert_reply ref, :ok, %{}, 1_000
      assert_broadcast "message_embeds", %{embeds: []}, 1_000

      stored = Repo.get!(Message, msg.id)
      assert stored.embeds == [] and stored.embeds_suppressed
      # A refresh (an edit) doesn't bring them back.
      :ok = LinkPreviews.refresh(Message, msg.id, stored.content, "channel:#{channel.id}")
      assert Repo.get!(Message, msg.id).embeds == []
    end
  end

  defp join_as(user, topic) do
    {:ok, {token, _}} = Accounts.create_session(user)
    {:ok, socket} = Phoenix.ChannelTest.connect(DissonanceWeb.UserSocket, %{"token" => token})
    {:ok, _, socket} = subscribe_and_join(socket, topic, %{})
    socket
  end
end
