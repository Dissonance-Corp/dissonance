defmodule DissonanceWeb.ReportsTest do
  @moduledoc """
  Reports of direct messages: who received a message reports it with a copy of the
  conversation up to it; only the team sees reports, and opening or resolving one is logged.
  """
  use DissonanceWeb.ConnCase, async: true

  import Ecto.Query, only: [from: 2]

  alias Dissonance.{Accounts, DirectMessaging}
  alias Dissonance.Accounts.User

  defp insert_user(name, attrs \\ %{}) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(Map.merge(%{email: "rep_#{n}@example.com", google_sub: "rep_sub_#{n}", display_name: name}, attrs))
    |> Repo.insert!()
    |> Dissonance.TeamFixtures.team_ready()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  # A message sent `ago` seconds ago (DM times have whole seconds).
  defp say(conv, user, text, ago \\ 10) do
    {:ok, msg} = DirectMessaging.create_message(conv.id, user, %{content: text})
    at = NaiveDateTime.utc_now() |> NaiveDateTime.add(-ago) |> NaiveDateTime.truncate(:second)
    msg |> Ecto.Changeset.change(inserted_at: at) |> Repo.update!()
  end

  defp actions(admin) do
    Repo.all(from l in Dissonance.Accounts.AdminLog, where: l.actor_id == ^admin.id, select: l.action)
  end

  setup do
    ana = insert_user("Ana")
    beto = insert_user("Beto")
    admin = insert_user("Staff", %{role: "admin"})
    {:ok, conv} = DirectMessaging.get_or_create_conversation(ana.id, beto.id)
    %{ana: ana, beto: beto, admin: admin, conv: conv}
  end

  describe "reporting" do
    test "keeps a copy of the message and the ones before it", %{conn: conn, ana: ana, beto: beto, conv: conv} do
      say(conv, ana, "oi", 30)
      bad = say(conv, beto, "mensagem ruim", 20)
      say(conv, beto, "depois da denúncia", 10)

      body =
        conn
        |> as(ana)
        |> post("/api/dm/#{conv.id}/report", %{messageId: bad.id, reason: "  me ofendeu  "})
        |> json_response(201)

      report = Dissonance.Reports.get_report(body["data"]["id"])
      assert report.status == "open"
      assert report.reason == "me ofendeu"
      assert report.reported_id == beto.id
      assert Enum.map(report.messages, & &1["content"]) == ["oi", "mensagem ruim"]

      # Deleting the message afterwards doesn't touch the copy.
      DirectMessaging.soft_delete_message(bad)
      assert Enum.map(Dissonance.Reports.get_report(report.id).messages, & &1["content"]) == ["oi", "mensagem ruim"]

      # The same message again: the same report.
      again = conn |> as(ana) |> post("/api/dm/#{conv.id}/report", %{messageId: bad.id}) |> json_response(201)
      assert again["data"]["id"] == report.id
    end

    test "not your own message, nor a conversation you're not in", %{conn: conn, ana: ana, beto: beto, conv: conv} do
      mine = say(conv, ana, "minha")
      theirs = say(conv, beto, "dele")

      assert conn |> as(ana) |> post("/api/dm/#{conv.id}/report", %{messageId: mine.id}) |> json_response(422)

      outsider = insert_user("Curioso")
      assert conn |> as(outsider) |> post("/api/dm/#{conv.id}/report", %{messageId: theirs.id}) |> json_response(404)
      assert conn |> as(ana) |> post("/api/dm/#{conv.id}/report", %{messageId: "nada"}) |> json_response(404)
    end
  end

  describe "reporting an encrypted message" do
    # An encrypted message as the server keeps it: no text (docs/e2ee.md).
    defp sealed(conv, user, ago) do
      {:ok, msg} = DirectMessaging.create_encrypted_message(conv.id, user, nil)
      at = NaiveDateTime.utc_now() |> NaiveDateTime.add(-ago) |> NaiveDateTime.truncate(:second)
      msg |> Ecto.Changeset.change(inserted_at: at) |> Repo.update!()
    end

    test "keeps the text the reporter's app read, marked as theirs", %{conn: conn, ana: ana, beto: beto, conv: conv} do
      first = sealed(conv, ana, 30)
      bad = sealed(conv, beto, 20)
      long = String.duplicate("x", 5000)

      texts = [
        %{id: bad.id, content: "mensagem ruim"},
        %{id: first.id, content: long},
        # Not a message of the copy: left out.
        %{id: Ecto.UUID.generate(), content: "inventado"}
      ]

      body =
        conn
        |> as(ana)
        |> post("/api/dm/#{conv.id}/report", %{messageId: bad.id, texts: texts})
        |> json_response(201)

      %{messages: [m1, m2]} = Dissonance.Reports.get_report(body["data"]["id"])
      assert {m2["content"], m2["provided"], m2["encrypted"]} == {"mensagem ruim", true, true}
      assert String.length(m1["content"]) == 4000 and m1["provided"]
    end

    test "without it, an encrypted message stays empty, and says so", %{conn: conn, ana: ana, beto: beto, conv: conv} do
      bad = sealed(conv, beto, 10)

      body =
        conn
        |> as(ana)
        |> post("/api/dm/#{conv.id}/report", %{messageId: bad.id})
        |> json_response(201)

      assert %{messages: [m]} = Dissonance.Reports.get_report(body["data"]["id"])
      assert {m["content"], m["provided"], m["encrypted"]} == {nil, false, true}
    end
  end

  describe "the team" do
    test "lists, opens (logged) and resolves (logged)", %{conn: conn, ana: ana, beto: beto, admin: admin, conv: conv} do
      bad = say(conv, beto, "mensagem ruim")
      {:ok, report} = Dissonance.Reports.report_dm(ana, conv.id, bad.id, "spam")

      [listed] = conn |> as(admin) |> get("/api/admin/reports", status: "open") |> json_response(200) |> Map.fetch!("data")
      assert listed["id"] == report.id
      assert listed["reporter"]["displayName"] == "Ana"
      assert listed["reported"]["displayName"] == "Beto"
      refute Map.has_key?(listed, "messages")
      assert actions(admin) == []

      shown = conn |> as(admin) |> get("/api/admin/reports/#{report.id}") |> json_response(200) |> Map.fetch!("data")
      assert [%{"content" => "mensagem ruim"}] = shown["messages"]
      assert actions(admin) == ["report.view"]

      resolved = conn |> as(admin) |> post("/api/admin/reports/#{report.id}/resolve") |> json_response(200)
      assert resolved["data"]["status"] == "resolved"
      assert resolved["data"]["resolvedBy"]["displayName"] == "Staff"
      assert "report.resolve" in actions(admin)

      assert conn |> as(admin) |> get("/api/admin/reports", status: "open") |> json_response(200) == %{"data" => []}
    end

    test "regular members can't see reports", %{conn: conn, ana: ana} do
      assert conn |> as(ana) |> get("/api/admin/reports") |> json_response(403)
    end
  end
end
