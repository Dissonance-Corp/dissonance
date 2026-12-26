defmodule DissonanceWeb.DmAttachmentShapeTest do
  @moduledoc """
  DM attachments reach every client in one shape, and only point at files this server stored.

  The web sent `contentType` and `content_type` together (plus `progress`). The native app
  read the duplicate as an error and couldn't load any message of the conversation.
  """
  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.{Accounts, DirectMessaging, Messaging}
  alias Dissonance.Accounts.User
  alias Dissonance.DirectMessaging.DirectMessage

  defp user do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "a_#{n}@example.com", google_sub: "a_sub_#{n}", display_name: "Ana"})
    |> Repo.insert!()
  end

  # What the web app sends.
  @from_web %{
    "id" => "6d0b8f8e-0000-4000-8000-000000000001",
    "url" => "/uploads/abc123.webp",
    "filename" => "foto.webp",
    "size" => 2048,
    "contentType" => "image/webp",
    "content_type" => "image/webp",
    "width" => 640,
    "height" => nil,
    "progress" => 100
  }

  @clean %{
    "id" => "6d0b8f8e-0000-4000-8000-000000000001",
    "url" => "/uploads/abc123.webp",
    "filename" => "foto.webp",
    "size" => 2048,
    "contentType" => "image/webp",
    "width" => 640,
    "height" => nil
  }

  setup do
    a = user()
    b = user()
    :ok = Dissonance.DataCase.befriend(a, b)
    {:ok, conv} = DirectMessaging.open_conversation(a.id, b.id)
    %{a: a, b: b, conv: conv}
  end

  test "saved in the single shape", %{a: a, conv: conv} do
    assert {:ok, msg} = DirectMessaging.create_message(conv.id, a, %{attachments: [@from_web]})
    assert Repo.reload!(msg).attachments == [@clean]
  end

  test "messages saved before are served in the single shape", %{conn: conn, a: a, conv: conv} do
    # An old row, written before the cleanup, straight into the table.
    Repo.insert!(%DirectMessage{conversation_id: conv.id, author_id: a.id, attachments: [@from_web]})

    {:ok, {token, _}} = Accounts.create_session(a)

    [message] =
      conn |> init_test_session(%{token: token}) |> get(~p"/api/dm/#{conv.id}/messages") |> json_response(200) |> Map.get("messages")

    assert message["attachments"] == [@clean]
  end

  test "an attachment that isn't one of our files is refused", %{a: a, conv: conv} do
    for bad <- [
          %{@from_web | "url" => "https://tracker.example/pixel.png"},
          %{@from_web | "url" => "javascript:alert(1)"},
          %{@from_web | "url" => "/uploads/../secret"},
          %{@from_web | "contentType" => "image/svg+xml", "content_type" => "image/svg+xml"},
          %{@from_web | "size" => 0},
          Map.delete(@from_web, "filename")
        ] do
      assert {:error, cs} = DirectMessaging.create_message(conv.id, a, %{attachments: [bad]})
      assert %{attachments: [_]} = Ecto.Changeset.traverse_errors(cs, fn {m, _} -> m end)
    end
  end

  test "a channel attachment must be one of our files too", %{a: a} do
    {:ok, server} = Dissonance.Servers.create_server(a, %{name: "Casa"})
    channel = Repo.get_by!(Dissonance.Channels.Channel, server_id: server.id, is_default: true)
    att = %{"url" => "https://tracker.example/pixel.png", "filename" => "x.png", "size" => 10, "contentType" => "image/png"}

    assert {:error, _} = Messaging.create_message(%{content: "oi", channel_id: channel.id, author_id: a.id, attachments: [att]})
    assert {:ok, _} = Messaging.create_message(%{content: "oi", channel_id: channel.id, author_id: a.id, attachments: [%{att | "url" => "/uploads/x.png"}]})
  end
end
