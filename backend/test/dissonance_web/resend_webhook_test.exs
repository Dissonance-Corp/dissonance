defmodule DissonanceWeb.ResendWebhookTest do
  use DissonanceWeb.ConnCase, async: false

  alias Dissonance.Mail.Delivery
  alias Dissonance.Repo

  # The same secret config/test.exs sets, decoded the way Svix signs with it.
  @key "test-webhook-secret-key-123456"

  defp now, do: System.os_time(:second)

  defp sign(body, id, ts, key \\ @key) do
    "v1," <> (:crypto.mac(:hmac, :sha256, key, "#{id}.#{ts}.#{body}") |> Base.encode64())
  end

  defp event(type, email_id, extra \\ %{}) do
    Jason.encode!(%{type: type, created_at: "2026-11-09T12:00:00Z", data: Map.merge(%{email_id: email_id, to: ["ana@example.com"]}, extra)})
  end

  defp post_webhook(body, opts \\ []) do
    id = opts[:id] || "msg_#{System.unique_integer([:positive])}"
    ts = opts[:ts] || now()
    signature = Keyword.get_lazy(opts, :signature, fn -> sign(body, id, ts) end)

    build_conn()
    |> put_req_header("content-type", "application/json")
    |> put_req_header("svix-id", id)
    |> put_req_header("svix-timestamp", to_string(ts))
    |> put_req_header("svix-signature", signature)
    |> post("/api/webhooks/resend", body)
  end

  defp status_of(provider_id), do: Repo.get_by(Delivery, provider_id: provider_id)

  setup do
    Repo.insert!(%Delivery{provider_id: "re_known", kind: "password_reset"})
    :ok
  end

  describe "authenticity" do
    test "a correctly signed event is accepted and moves the delivery on" do
      conn = post_webhook(event("email.delivered", "re_known"))
      assert response(conn, 200)
      assert status_of("re_known").status == "delivered"
    end

    test "a wrong signature is rejected and changes nothing" do
      conn = post_webhook(event("email.delivered", "re_known"), signature: "v1," <> Base.encode64("forged"))
      assert response(conn, 401)
      assert status_of("re_known").status == "accepted"
    end

    test "a signature made with another secret is rejected" do
      body = event("email.delivered", "re_known")
      ts = now()
      conn = post_webhook(body, id: "msg_x", ts: ts, signature: sign(body, "msg_x", ts, "someone else's key"))
      assert response(conn, 401)
    end

    test "a body changed after signing is rejected" do
      signed = event("email.sent", "re_known")
      ts = now()
      conn = post_webhook(event("email.bounced", "re_known"), id: "msg_y", ts: ts, signature: sign(signed, "msg_y", ts))
      assert response(conn, 401)
      assert status_of("re_known").status == "accepted"
    end

    test "missing signature headers are rejected" do
      conn =
        build_conn()
        |> put_req_header("content-type", "application/json")
        |> post("/api/webhooks/resend", event("email.delivered", "re_known"))

      assert response(conn, 401)
    end

    test "an old (replayed) request is rejected even with a valid signature" do
      body = event("email.delivered", "re_known")
      conn = post_webhook(body, ts: now() - 3600)
      assert response(conn, 401)
      assert status_of("re_known").status == "accepted"
    end

    test "any one of several signatures may match (secret rotation)" do
      body = event("email.delivered", "re_known")
      ts = now()
      good = sign(body, "msg_z", ts)
      conn = post_webhook(body, id: "msg_z", ts: ts, signature: "v1," <> Base.encode64("old") <> " " <> good)
      assert response(conn, 200)
    end

    test "without a configured secret nothing is accepted" do
      previous = Application.get_env(:dissonance, :resend_webhook_secret)
      Application.put_env(:dissonance, :resend_webhook_secret, nil)
      on_exit(fn -> Application.put_env(:dissonance, :resend_webhook_secret, previous) end)

      assert response(post_webhook(event("email.delivered", "re_known")), 503)
      assert status_of("re_known").status == "accepted"
    end
  end

  describe "states" do
    test "sent -> delivered" do
      post_webhook(event("email.sent", "re_known"))
      assert status_of("re_known").status == "sent"
      post_webhook(event("email.delivered", "re_known"))
      assert status_of("re_known").status == "delivered"
    end

    test "an event that arrives late does not undo a later one" do
      post_webhook(event("email.delivered", "re_known"))
      post_webhook(event("email.sent", "re_known"))
      assert status_of("re_known").status == "delivered"
    end

    test "a delay is recorded, then a bounce, with its category and nothing about the recipient" do
      post_webhook(event("email.delivery_delayed", "re_known"))
      assert status_of("re_known").status == "delayed"

      post_webhook(event("email.bounced", "re_known", %{bounce: %{type: "Permanent", message: "mailbox ana@example.com does not exist"}}))
      row = status_of("re_known")
      assert row.status == "bounced"
      assert row.detail == "Permanent"
      refute inspect(row) =~ "ana@example.com"
    end

    test "a complaint is the last word" do
      post_webhook(event("email.complained", "re_known"))
      post_webhook(event("email.delivered", "re_known"))
      assert status_of("re_known").status == "complained"
    end

    test "the same event twice is harmless" do
      body = event("email.delivered", "re_known")
      assert response(post_webhook(body), 200)
      assert response(post_webhook(body), 200)
      assert status_of("re_known").status == "delivered"
    end

    test "an event for a message we have no row for is kept, so it is not lost" do
      assert response(post_webhook(event("email.delivered", "re_unseen")), 200)
      assert status_of("re_unseen").status == "delivered"
    end

    test "events we do not track (opens, clicks) are acknowledged and ignored" do
      assert response(post_webhook(event("email.opened", "re_known")), 200)
      assert status_of("re_known").status == "accepted"
    end

    test "a signed payload without a message id is a bad request" do
      assert response(post_webhook(Jason.encode!(%{type: "email.sent", data: %{}})), 400)
    end
  end

  test "the raw body is only kept for the webhook" do
    conn = post(build_conn(), "/auth/password/login", %{username: "x", password: "y"})
    refute conn.assigns[:raw_body]
  end
end
