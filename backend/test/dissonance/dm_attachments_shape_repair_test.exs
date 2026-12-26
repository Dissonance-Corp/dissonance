defmodule Dissonance.DmAttachmentsShapeRepairTest do
  @moduledoc """
  A deleted DM whose `attachments` became the jsonb object `{}` (first version of migration
  20240001000071) broke its whole conversation. The repair (20240001000072) turns it back
  into a list.
  """
  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.{Accounts, DirectMessaging}
  alias Dissonance.Accounts.User

  defp user do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "rp_#{n}@example.com", google_sub: "rp_sub_#{n}", display_name: "Ana"})
    |> Repo.insert!()
  end

  test "a conversation with a broken deleted message loads again after the repair", %{conn: conn} do
    a = user()
    b = user()
    :ok = Dissonance.DataCase.befriend(a, b)
    {:ok, conv} = DirectMessaging.open_conversation(a.id, b.id)
    {:ok, msg} = DirectMessaging.create_message(conv.id, a, %{content: "oi"})
    {:ok, _} = DirectMessaging.soft_delete_message(msg)

    # What the first version of the migration did.
    Repo.query!("UPDATE direct_messages SET attachments = '{}' WHERE deleted")
    {:ok, {token, _}} = Accounts.create_session(b)
    authed = fn -> conn |> recycle() |> put_req_header("authorization", "Bearer " <> token) end

    assert_raise ArgumentError, ~r/cannot load/, fn -> authed.() |> get("/api/dm/#{conv.id}/messages") end

    # The repair migration's statement.
    Repo.query!("""
    UPDATE direct_messages SET attachments = '[]'::jsonb
    WHERE attachments IS NULL OR jsonb_typeof(attachments) <> 'array'
    """)

    assert [%{"deleted" => true, "attachments" => []}] =
             authed.() |> get("/api/dm/#{conv.id}/messages") |> json_response(200) |> Map.fetch!("messages")

    # The corrected statement of 20240001000071 leaves the shape right.
    Repo.query!("""
    UPDATE direct_messages SET attachments = '[]'::jsonb, embeds = '{}'
    WHERE deleted AND (attachments <> '[]'::jsonb OR embeds <> '{}')
    """)

    assert authed.() |> get("/api/dm/#{conv.id}/messages") |> json_response(200)
  end
end
