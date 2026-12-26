defmodule Dissonance.MailResendAdapterTest do
  @moduledoc """
  The REAL Swoosh Resend adapter (and the Req client under it) against a local HTTP
  server that stands in for api.resend.com. Nothing here talks to the internet and no
  real key is involved: the point is the wire format the production path produces, and
  how each kind of HTTP answer comes back through `Dissonance.Mail`.
  """
  use Dissonance.DataCase, async: false

  import ExUnit.CaptureLog

  alias Dissonance.Mail

  # A one-file Plug app: records the request, replies with whatever the test scripted.
  defmodule Api do
    use Plug.Router
    plug :match
    plug Plug.Parsers, parsers: [:json], json_decoder: Jason
    plug :dispatch

    post "/emails" do
      Agent.update(__MODULE__.Log, &[%{headers: conn.req_headers, body: conn.body_params} | &1])

      {status, body} =
        Agent.get_and_update(__MODULE__.Script, fn
          [next | rest] -> {next, rest}
          [] -> {{200, %{"id" => "re_default"}}, []}
        end)

      conn |> put_resp_content_type("application/json") |> send_resp(status, Jason.encode!(body))
    end
  end

  setup do
    # Under the test's supervisor, which stops them before the next test starts: linked
    # to the test process they could still hold their names when it began.
    for name <- [Api.Log, Api.Script] do
      start_supervised!(%{id: name, start: {Agent, :start_link, [fn -> [] end, [name: name]]}})
    end

    {:ok, server} = Bandit.start_link(plug: Api, port: 0, ip: {127, 0, 0, 1}, startup_log: false)
    {:ok, {_, port}} = ThousandIsland.listener_info(server)

    previous_mailer = Application.get_env(:dissonance, Dissonance.Mailer)
    previous_client = Application.get_env(:swoosh, :api_client)
    previous_backoff = Application.get_env(:dissonance, :mail_retry_backoff_ms)

    Application.put_env(:swoosh, :api_client, Swoosh.ApiClient.Req)
    Application.put_env(:dissonance, :mail_retry_backoff_ms, [1, 1])

    Application.put_env(:dissonance, Dissonance.Mailer,
      adapter: Swoosh.Adapters.Resend,
      api_key: "re_test_key_not_real",
      base_url: "http://127.0.0.1:#{port}"
    )

    on_exit(fn ->
      Application.put_env(:dissonance, Dissonance.Mailer, previous_mailer)
      Application.put_env(:swoosh, :api_client, previous_client)
      Application.put_env(:dissonance, :mail_retry_backoff_ms, previous_backoff)
    end)

    :ok
  end

  defp script(answers), do: Agent.update(Api.Script, fn _ -> answers end)
  defp requests, do: Agent.get(Api.Log, &Enum.reverse/1)

  defp send_reset(extra \\ %{}) do
    assigns =
      Map.merge(
        %{to: {"Ana", "ana@example.com"}, link: "https://www.dissonance.com.br/app/reset-password#token=abc", name: "Ana"},
        extra
      )

    {result, log} = ExUnit.CaptureLog.with_log(fn -> Mail.deliver(:password_reset, assigns) end)
    {result, log}
  end

  test "the request has the shape Resend documents, and the key only in the Authorization header" do
    script([{200, %{"id" => "re_wire_1"}}])
    {result, _log} = send_reset()

    assert {:ok, %{id: "re_wire_1"}} = result
    [req] = requests()

    assert {"authorization", "Bearer re_test_key_not_real"} in req.headers
    assert Enum.any?(req.headers, fn {k, _} -> k == "idempotency-key" end)

    body = req.body
    assert body["from"] == "Dissonance <noreply@dissonance.com.br>"
    assert body["to"] == ["Ana <ana@example.com>"]
    assert body["subject"] == "Redefinição de senha — Dissonance"
    assert body["html"] =~ "Redefinir minha senha"
    assert body["text"] =~ "reset-password#token=abc"
    assert body["tags"] == [%{"name" => "kind", "value" => "password_reset"}]
    # The key must never travel in the payload.
    refute inspect(body) =~ "re_test_key_not_real"
  end

  test "a 401 from the API is an invalid key, a 403 an unverified domain; neither is retried" do
    script([{401, %{"name" => "invalid_api_key", "message" => "API key is invalid"}}])
    assert {{:error, :invalid_api_key}, log} = send_reset()
    assert length(requests()) == 1
    refute log =~ "re_test_key_not_real"

    Agent.update(Api.Log, fn _ -> [] end)
    script([{403, %{"name" => "validation_error", "message" => "The dissonance.com.br domain is not verified"}}])
    assert {{:error, :domain_not_verified}, _} = send_reset()
    assert length(requests()) == 1
  end

  test "a 422 about the recipient is reported as such" do
    script([{422, %{"name" => "validation_error", "message" => "Invalid `to` field."}}])
    assert {{:error, :invalid_recipient}, _} = send_reset()
  end

  test "a 429 is retried with the same idempotency key and then goes through" do
    script([{429, %{"name" => "rate_limit_exceeded", "message" => "slow down"}}, {200, %{"id" => "re_after_retry"}}])
    assert {{:ok, %{id: "re_after_retry"}}, _} = send_reset()

    keys = for r <- requests(), {"idempotency-key", k} <- r.headers, do: k
    assert length(keys) == 2 and length(Enum.uniq(keys)) == 1
  end

  test "a 500 is retried up to three times, then reported as unavailable" do
    script(List.duplicate({500, %{"name" => "internal_server_error", "message" => "x"}}, 3))
    assert {{:error, :unavailable}, _} = send_reset()
    assert length(requests()) == 3
  end

  test "a connection that is refused is 'unavailable', not a crash" do
    config = Application.get_env(:dissonance, Dissonance.Mailer)
    # Nothing listens on port 1.
    Application.put_env(:dissonance, Dissonance.Mailer, Keyword.put(config, :base_url, "http://127.0.0.1:1"))

    log = capture_log(fn -> send(self(), {:r, Mail.deliver(:password_reset, %{to: {"A", "a@example.com"}, link: "https://x.test/y"})}) end)
    assert_received {:r, {:error, :unavailable}}
    refute log =~ "a@example.com"
  end
end
