defmodule Dissonance.MailTest do
  # Not async: it swaps the global mailer adapter.
  use Dissonance.DataCase, async: false

  import ExUnit.CaptureLog

  require Logger

  alias Dissonance.Mail
  alias Dissonance.Mail.{Delivery, Template}
  alias Dissonance.Repo

  # A stand-in for the Resend HTTP API. Each call pops the next scripted answer, so a
  # test says exactly what the provider "replies", attempt by attempt.
  defmodule FakeResend do
    use Agent

    def start(answers), do: Agent.start_link(fn -> %{answers: answers, calls: []} end, name: __MODULE__)
    def calls, do: Agent.get(__MODULE__, &Enum.reverse(&1.calls))

    def deliver(%Swoosh.Email{} = email, _config) do
      Agent.get_and_update(__MODULE__, fn %{answers: [answer | rest], calls: calls} = s ->
        {answer, %{s | answers: rest, calls: [email | calls]}}
      end)
    end
  end

  defmodule FakeAdapter do
    use Swoosh.Adapter
    def deliver(email, config), do: Dissonance.MailTest.FakeResend.deliver(email, config)
  end

  setup do
    previous = Application.get_env(:dissonance, Dissonance.Mailer)
    Application.put_env(:dissonance, Dissonance.Mailer, adapter: FakeAdapter)
    on_exit(fn -> Application.put_env(:dissonance, Dissonance.Mailer, previous) end)
    :ok
  end

  defp assigns(extra \\ %{}) do
    Map.merge(%{to: {"Ana", "ana@example.com"}, link: "https://dissonance.test/app/reset-password#token=abc", name: "Ana"}, extra)
  end

  defp send_it(kind \\ :password_reset, extra \\ %{}) do
    capture_log(fn -> send(self(), {:result, Mail.deliver(kind, assigns(extra))}) end)
  end

  defp result do
    assert_received {:result, r}
    r
  end

  describe "accepted" do
    test "returns the provider's message id and records it as only 'accepted'" do
      FakeResend.start([{:ok, %{id: "re_abc123"}}])
      send_it()

      assert {:ok, %{id: "re_abc123"}} = result()
      delivery = Repo.get_by!(Delivery, provider_id: "re_abc123")
      # Accepted is not delivered: that only comes from the provider's webhook.
      assert delivery.status == "accepted"
      assert delivery.kind == "password_reset"
    end

    test "sends from the configured sender, with a text alternative and the kind as a tag" do
      FakeResend.start([{:ok, %{id: "re_1"}}])
      send_it()

      [email] = FakeResend.calls()
      assert email.from == {"Dissonance", "noreply@dissonance.com.br"}
      assert email.text_body =~ "https://dissonance.test/app/reset-password#token=abc"
      assert email.provider_options.tags == [%{name: "kind", value: "password_reset"}]
      assert is_binary(email.provider_options.idempotency_key)
    end

    test "never logs the link, the address or the provider's answer text" do
      FakeResend.start([{:ok, %{id: "re_2"}}])
      Logger.configure(level: :info)
      on_exit(fn -> Logger.configure(level: :warning) end)
      log = capture_log(fn -> Mail.deliver(:password_reset, assigns()) end)

      assert log =~ "provider_id=re_2"
      refute log =~ "abc"
      refute log =~ "ana@example.com"
    end
  end

  describe "refused" do
    for {status, body, reason} <- [
          {401, %{"name" => "invalid_api_key", "message" => "API key is invalid"}, :invalid_api_key},
          {403, %{"name" => "validation_error", "message" => "The dissonance.com.br domain is not verified."}, :domain_not_verified},
          {422, %{"name" => "invalid_from_address", "message" => "Invalid `from` field."}, :invalid_sender},
          {422, %{"name" => "validation_error", "message" => "Invalid `to` field."}, :invalid_recipient},
          {429, %{"name" => "daily_quota_exceeded", "message" => "quota"}, :quota_exceeded},
          {422, %{"name" => "validation_error", "message" => "something else"}, :rejected}
        ] do
      test "#{status} #{body["name"]} -> #{reason}" do
        FakeResend.start([{:error, {unquote(status), unquote(Macro.escape(body))}}])
        send_it()
        assert {:error, unquote(reason)} = result()
        # One attempt only: none of these gets better by retrying.
        assert length(FakeResend.calls()) == 1
        assert Repo.aggregate(Delivery, :count) == 0
      end
    end

    test "the failure is logged by name and status, never by the provider's free text" do
      FakeResend.start([{:error, {422, %{"name" => "validation_error", "message" => "Invalid `to` field: ana@example.com"}}}])
      log = capture_log(fn -> Mail.deliver(:password_reset, assigns()) end)
      assert log =~ "reason=invalid_recipient"
      assert log =~ "status=422"
      refute log =~ "ana@example.com"
    end

    test "no transport configured -> :not_configured, nothing recorded" do
      Application.put_env(:dissonance, Dissonance.Mailer, adapter: Dissonance.Mailer.NoDelivery)
      send_it()
      assert {:error, :not_configured} = result()
      assert Repo.aggregate(Delivery, :count) == 0
    end
  end

  describe "transient failures" do
    setup do
      Application.put_env(:dissonance, :mail_retry_backoff_ms, [1, 1])
      on_exit(fn -> Application.put_env(:dissonance, :mail_retry_backoff_ms, []) end)
    end

    test "a network error is retried with the SAME idempotency key, so it cannot send twice" do
      FakeResend.start([{:error, :timeout}, {:error, {503, %{"name" => "application_error"}}}, {:ok, %{id: "re_3"}}])
      send_it()

      assert {:ok, %{id: "re_3"}} = result()
      keys = FakeResend.calls() |> Enum.map(& &1.provider_options.idempotency_key)
      assert length(keys) == 3
      assert length(Enum.uniq(keys)) == 1
    end

    test "gives up after three attempts" do
      FakeResend.start([{:error, :timeout}, {:error, :timeout}, {:error, :timeout}])
      send_it()
      assert {:error, :unavailable} = result()
      assert length(FakeResend.calls()) == 3
    end

    test "a rate limit (429) is retried" do
      FakeResend.start([{:error, {429, %{"name" => "rate_limit_exceeded"}}}, {:ok, %{id: "re_4"}}])
      send_it()
      assert {:ok, %{id: "re_4"}} = result()
    end
  end

  describe "classify/1" do
    test "a body that is not JSON still gets a reason" do
      assert {:rejected, "status=400"} = Mail.classify({400, "<html>"})
      assert {:unavailable, _} = Mail.classify({502, "bad gateway"})
    end
  end

  describe "templates" do
    test "the three kinds have the subjects and buttons that were asked for" do
      pt = fn kind, extra -> Template.build(kind, assigns(Map.merge(%{lang: "pt-BR"}, extra))) end

      setup = pt.(:password_setup, %{})
      assert setup.subject == "Configure sua senha no Dissonance"
      assert setup.html_body =~ "Configurar minha senha"

      reset = pt.(:password_reset, %{})
      assert reset.subject == "Redefinição de senha — Dissonance"
      assert reset.html_body =~ "Redefinir minha senha"

      invite = pt.(:invite, %{code: "K7QH-M3XP-9TWD"})
      assert invite.subject == "Você foi convidado para o Dissonance!"
      assert invite.html_body =~ "Criar minha conta"
      assert invite.html_body =~ "K7QH-M3XP-9TWD"
      assert invite.text_body =~ "K7QH-M3XP-9TWD"
    end

    test "every kind is responsive, branded and has a text alternative" do
      for kind <- Template.kinds() do
        email = Template.build(kind, assigns(%{code: "AAAA-BBBB-CCCC"}))
        assert email.html_body =~ ~s(name="viewport")
        assert email.html_body =~ "max-width:520px"
        assert email.html_body =~ "#7667F5"
        assert email.html_body =~ "Dissonance"
        if kind in [:login_code, :two_factor_reset],
          do: refute(email.text_body =~ "https://"),
          else: assert(email.text_body =~ "https://dissonance.test/app/reset-password#token=abc")
      end
    end

    test "the sign-in code is shown large, with its validity, in both languages" do
      for {lang, subject, valid} <- [{"pt-BR", "Seu código de acesso ao Dissonance", "10 minutos"}, {"en", "Your Dissonance sign-in code", "10 minutes"}] do
        email = Template.build(:login_code, %{to: {"Ana", "ana@example.com"}, lang: lang, name: "Ana", code: "493817", minutes: 10})
        assert email.subject == subject
        assert email.html_body =~ "493817"
        assert email.html_body =~ "letter-spacing:8px"
        assert email.html_body =~ valid
        assert email.text_body =~ "493817"
        refute email.html_body =~ "<a "
      end
    end

    test "english for any language that is not Portuguese" do
      assert Template.build(:invite, assigns(%{lang: "en-US", code: "X"})).subject == "You're invited to Dissonance!"
      assert Template.build(:invite, assigns(%{lang: "ja", code: "X"})).subject == "You're invited to Dissonance!"
    end

    test "nothing from the caller is injected into the HTML unescaped" do
      email = Template.build(:password_reset, assigns(%{name: "<script>alert(1)</script>", link: "https://x.test/?a=1&b=\"2\""}))
      refute email.html_body =~ "<script>alert"
      assert email.html_body =~ "&lt;script&gt;"
      assert email.html_body =~ "a=1&amp;b=&quot;2&quot;"
    end

    test "the invite names who invited and when it ends" do
      email =
        Template.build(
          :invite,
          assigns(%{code: "AAAA-BBBB-CCCC", inviter: "Bruno", expires_at: ~U[2030-05-04 10:00:00Z], lang: "pt-BR"})
        )

      assert email.html_body =~ "Bruno convidou você"
      assert email.html_body =~ "04/05/2030"
    end
  end
end
