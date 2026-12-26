defmodule DissonanceWeb.LiveThumbnailControllerTest do
  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.Servers
  alias Dissonance.Channels

  # The smallest thing that looks like a JPEG: its first three bytes.
  @jpeg <<0xFF, 0xD8, 0xFF, 0xE0>> <> String.duplicate("x", 64)

  defp insert_user do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "live_#{n}@example.com", google_sub: "live_sub_#{n}", display_name: "Live #{n}"})
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    conn |> init_test_session(%{token: token})
  end

  setup %{conn: conn} do
    owner = insert_user()
    member = insert_user()
    stranger = insert_user()
    {:ok, server} = Servers.create_server(owner, %{name: "Lives"})
    {:ok, channel} = Channels.create_channel(server, %{name: "Sala", type: "voice"})
    {:ok, _} = Servers.add_member(server, member)

    %{conn: conn, owner: owner, member: member, stranger: stranger, channel: channel}
  end

  # CI has no Redis: then pictures can't be kept, and sending one answers 503 instead.
  defp redis_up?, do: match?({:ok, "PONG"}, Redix.command(:redix, ["PING"]))

  test "whoever is live sends a picture and the server's members see it", ctx do
    image = Base.encode64(@jpeg)

    conn = ctx.conn |> as(ctx.owner) |> put(~p"/api/channels/#{ctx.channel.id}/live/thumbnail", %{image: image})

    if redis_up?() do
      assert response(conn, 204)

      conn = ctx.conn |> as(ctx.member) |> get(~p"/api/channels/#{ctx.channel.id}/live/#{ctx.owner.id}/thumbnail")
      assert response(conn, 200) == @jpeg
      assert get_resp_header(conn, "content-type") |> hd() =~ "image/jpeg"
    else
      assert json_response(conn, 503)
    end
  end

  test "accepts a data URL", ctx do
    image = "data:image/jpeg;base64," <> Base.encode64(@jpeg)

    conn = ctx.conn |> as(ctx.owner) |> put(~p"/api/channels/#{ctx.channel.id}/live/thumbnail", %{image: image})

    if redis_up?() do
      assert response(conn, 204)
    else
      assert json_response(conn, 503)
    end
  end

  test "people outside the server can't see it", ctx do
    ctx.conn |> as(ctx.owner) |> put(~p"/api/channels/#{ctx.channel.id}/live/thumbnail", %{image: Base.encode64(@jpeg)})

    conn = ctx.conn |> as(ctx.stranger) |> get(~p"/api/channels/#{ctx.channel.id}/live/#{ctx.owner.id}/thumbnail")
    assert json_response(conn, 404)
  end

  test "refuses something that is not a picture", ctx do
    conn =
      ctx.conn
      |> as(ctx.owner)
      |> put(~p"/api/channels/#{ctx.channel.id}/live/thumbnail", %{image: Base.encode64("not an image")})

    assert json_response(conn, 422)
  end

  test "the picture is gone once the live ends", ctx do
    ctx.conn |> as(ctx.owner) |> put(~p"/api/channels/#{ctx.channel.id}/live/thumbnail", %{image: Base.encode64(@jpeg)})

    conn = ctx.conn |> as(ctx.owner) |> delete(~p"/api/channels/#{ctx.channel.id}/live/thumbnail")
    assert response(conn, 204)

    conn = ctx.conn |> as(ctx.member) |> get(~p"/api/channels/#{ctx.channel.id}/live/#{ctx.owner.id}/thumbnail")
    assert json_response(conn, 404)
  end

  test "no picture yet is a 404", ctx do
    conn = ctx.conn |> as(ctx.member) |> get(~p"/api/channels/#{ctx.channel.id}/live/#{ctx.owner.id}/thumbnail")
    assert json_response(conn, 404)
  end
end
