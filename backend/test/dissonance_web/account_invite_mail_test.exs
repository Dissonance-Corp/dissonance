defmodule DissonanceWeb.AccountInviteMailTest do
  use DissonanceWeb.ConnCase, async: false

  alias Dissonance.{Accounts, Repo}
  alias Dissonance.Accounts.{AccountInvite, User}

  defp uniq(prefix), do: "#{prefix}#{System.unique_integer([:positive])}"

  defp user!(attrs \\ %{}) do
    %User{}
    |> User.changeset(Map.merge(%{email: "#{uniq("u")}@example.com", google_sub: uniq("sub"), display_name: "Bruno"}, attrs))
    |> Repo.insert!()
  end

  defp admin!,
    do: user!() |> Ecto.Changeset.change(role: "admin") |> Repo.update!() |> Dissonance.TeamFixtures.team_ready()

  defp authed(user) do
    {:ok, {token, _}} = Accounts.create_session(user)
    build_conn() |> put_req_header("authorization", "Bearer " <> token)
  end

  defp create(conn, params), do: post(conn, "/api/admin/account-invites", params)

  test "with an e-mail the invite is created AND mailed, with the code and a sign-up link" do
    admin = admin!()
    body = json_response(create(authed(admin), %{max_uses: 1, email: "Nova.Pessoa@Example.com"}), 201)

    assert body["data"]["mail"] == %{"status" => "accepted"}
    code = body["data"]["code"]

    assert_received {:email, email}
    # Swoosh's test adapter is the "provider" here: only the address is checked.
    assert email.to == [{"", "nova.pessoa@example.com"}]
    assert email.subject == "Você foi convidado para o Dissonance!"
    assert email.html_body =~ code
    assert email.html_body =~ "Criar minha conta"
    assert email.html_body =~ "https://dissonance.test/app/?invite=#{code}"
    assert email.html_body =~ "Bruno convidou você"
  end

  test "sending the e-mail does not use the invite up" do
    admin = admin!()
    body = json_response(create(authed(admin), %{max_uses: 1, email: "ana@example.com"}), 201)

    invite = Repo.get!(AccountInvite, body["data"]["id"])
    assert invite.uses == 0
    assert AccountInvite.usable?(invite)
  end

  test "it still works for the person: the code from the e-mail registers an account" do
    admin = admin!()
    body = json_response(create(authed(admin), %{max_uses: 1, email: "ana@example.com"}), 201)

    conn =
      post(build_conn(), "/auth/password/register", %{
        username: uniq("ana"),
        password: "correct horse battery",
        invite_code: body["data"]["code"]
      })

    assert json_response(conn, 201)["token"]
  end

  test "without an e-mail nothing is sent and the answer has no mail field" do
    body = json_response(create(authed(admin!()), %{max_uses: 1}), 201)
    refute Map.has_key?(body["data"], "mail")
    refute_received {:email, _}
  end

  test "an invalid address does not stop the invite from being created" do
    body = json_response(create(authed(admin!()), %{max_uses: 1, email: "not-an-email"}), 201)
    assert body["data"]["code"]
    assert body["data"]["mail"] == %{"status" => "failed", "reason" => "invalid_email"}
    refute_received {:email, _}
  end

  test "a provider failure is reported, and the invite is still there to copy" do
    previous = Application.get_env(:dissonance, Dissonance.Mailer)
    Application.put_env(:dissonance, Dissonance.Mailer, adapter: Dissonance.Mailer.NoDelivery)
    on_exit(fn -> Application.put_env(:dissonance, Dissonance.Mailer, previous) end)

    body = json_response(create(authed(admin!()), %{max_uses: 1, email: "ana@example.com"}), 201)
    assert body["data"]["mail"] == %{"status" => "failed", "reason" => "not_configured"}
    assert Repo.get!(AccountInvite, body["data"]["id"])
  end

  test "members cannot send invites" do
    conn = create(authed(user!()), %{email: "ana@example.com"})
    assert conn.status in [401, 403]
    refute_received {:email, _}
  end
end
