import Config

# In test mode, runtime.exs is still evaluated but we skip server startup
# and external service configuration to allow `mix test` inside the container.
if config_env() != :test do
  config :dissonance, DissonanceWeb.Endpoint,
    # PORT: 4000 unless set (a second instance on the same machine, to test federation).
    http: [ip: {0, 0, 0, 0}, port: String.to_integer(System.get_env("PORT") || "4000")],
    secret_key_base: System.get_env("SECRET_KEY_BASE") ||
      raise("SECRET_KEY_BASE environment variable is not set"),
    server: true

  # Encrypts data at rest (the two-factor secrets), apart from SECRET_KEY_BASE so that
  # changing that one only signs everyone out. See Dissonance.Accounts.Totp.
  data_key = System.get_env("DATA_ENCRYPTION_KEY", "")

  if data_key != "" and byte_size(data_key) < 32 do
    raise "DATA_ENCRYPTION_KEY must be at least 32 bytes (generate one with: mix phx.gen.secret)"
  end

  config :dissonance, :data_encryption,
    key: if(data_key != "", do: data_key),
    old_keys:
      System.get_env("DATA_ENCRYPTION_OLD_KEYS", "")
      |> String.split(",", trim: true)
      |> Enum.map(&String.trim/1)
      |> Enum.reject(&(&1 == ""))

  # Google OAuth credentials — loaded at runtime so they can be injected
  # via environment variables without rebuilding the image.
  if google_client_id = System.get_env("GOOGLE_CLIENT_ID") do
    redirect_uri = System.get_env("GOOGLE_REDIRECT_URI") ||
      raise("GOOGLE_REDIRECT_URI must be set when GOOGLE_CLIENT_ID is provided")

    config :ueberauth, Ueberauth,
      providers: [
        google: {Ueberauth.Strategy.Google, [
          default_scope: "openid email profile",
          callback_url: redirect_uri
        ]}
      ]

    config :ueberauth, Ueberauth.Strategy.Google.OAuth,
      client_id: google_client_id,
      client_secret: System.get_env("GOOGLE_CLIENT_SECRET") ||
        raise("GOOGLE_CLIENT_SECRET must be set when GOOGLE_CLIENT_ID is provided"),
      redirect_uri: redirect_uri
  end

  config :dissonance, Dissonance.Repo,
    url: System.get_env("DATABASE_URL") ||
      raise("DATABASE_URL environment variable is not set"),
    pool_size: String.to_integer(System.get_env("POOL_SIZE") || "10"),
    ssl: false
end

# Production: the public address (`FRONTEND_URL`, e.g. https://www.dissonance.com.br) is
# the host Phoenix believes it serves, and the only origin whose pages may open the socket.
# The bare domain serves the same site, so it counts too (with and without "www.").
if config_env() == :prod do
  frontend = URI.parse(System.get_env("FRONTEND_URL") || raise("FRONTEND_URL environment variable is not set"))
  bare = String.replace_prefix(frontend.host, "www.", "")

  config :dissonance, DissonanceWeb.Endpoint,
    url: [host: frontend.host, scheme: frontend.scheme, port: frontend.port],
    check_origin: Enum.uniq(["//#{frontend.host}", "//#{bare}", "//www.#{bare}"])
end

if config_env() != :test do
  config :logger, level: :info

  # Address the e-mailed links point at (no trailing slash). Taken from configuration
  # on purpose, never from the request: a forged Host header must not be able to put an
  # attacker's domain in a mail that carries a secret.
  # Empty values count as unset (compose passes unset variables through as "").
  env = fn name ->
    case System.get_env(name) do
      v when v in [nil, ""] -> nil
      v -> v
    end
  end

  public_url = env.("PUBLIC_URL") || env.("FRONTEND_URL") || "http://localhost:5173"

  config :dissonance, :public_url, public_url

  # Federation between instances (docs/federation.md). FEDERATION: off (default), allowlist
  # or open. FEDERATION_DOMAIN: this instance's name for the others; by default the host of
  # FRONTEND_URL without "www.", and it must never change once the instance federates.
  # FEDERATION_INSECURE_HTTP: development only (two backends on one machine, plain HTTP).
  federation_insecure = env.("FEDERATION_INSECURE_HTTP") in ["true", "1", "yes"]

  if federation_insecure and config_env() == :prod do
    raise "FEDERATION_INSECURE_HTTP is for development only: instances talk over HTTPS"
  end

  config :dissonance, Dissonance.Federation,
    mode:
      (case String.downcase(env.("FEDERATION") || "off") do
         "allowlist" -> :allowlist
         "open" -> :open
         _ -> :off
       end),
    domain: env.("FEDERATION_DOMAIN") && String.downcase(String.trim(env.("FEDERATION_DOMAIN"))),
    insecure_http: federation_insecure

  # Charging for hosting (docs/hosting-plans.md). BILLING: off (default), on, or test.
  # Off, no server is limited by a plan. Test is on with the provider's test key and
  # payments that are not real, to rehearse: a test key sells nothing with BILLING=on,
  # and a live key nothing with BILLING=test.
  billing_mode = String.downcase(env.("BILLING") || "off")

  config :dissonance, Dissonance.Plans,
    billing: billing_mode in ["on", "true", "1", "yes", "test"]

  # BILLING_TERMS_URL: where this instance publishes the terms of its hosting plans
  # (what is sold, refunds). The apps link to it beside the button that leads to paying.
  config :dissonance, Dissonance.Billing,
    test_mode: billing_mode == "test",
    terms_url: env.("BILLING_TERMS_URL")

  # The payment provider (Dissonance.Billing). Without its key nothing can be bought, even
  # with BILLING on. A key that starts with abc_dev_ is AbacatePay's test mode.
  config :dissonance, Dissonance.Billing.Providers.AbacatePay,
    api_key: env.("ABACATEPAY_API_KEY"),
    webhook_secret: env.("ABACATEPAY_WEBHOOK_SECRET")

  # Sender: RESEND_FROM="Dissonance <noreply@dissonance.com.br>", "Dissonance
  # noreply@dissonance.com.br" or a bare address. Read as written; `Dissonance.Mailer.from/0`
  # interprets it (and is tested).
  if from = env.("RESEND_FROM"), do: config(:dissonance, :mail_from, from)

  # Where e-mail goes. RESEND_API_KEY (production) wins over SMTP_HOST (a local relay such
  # as Mailpit in development). With neither, nothing is sent and the app keeps running:
  # Dissonance.Mail reports :not_configured and logs it.
  # The links carry a secret, so in production they must be https.
  https_required = fn ->
    local? = URI.parse(public_url).host in ["localhost", "127.0.0.1"]

    if config_env() == :prod and not local? and not String.starts_with?(public_url, "https://") do
      raise("PUBLIC_URL must be an https:// address when e-mail is enabled (the e-mailed links carry a secret)")
    end
  end

  cond do
    resend_key = env.("RESEND_API_KEY") ->
      https_required.()

      config :swoosh, :api_client, Swoosh.ApiClient.Req
      config :dissonance, Dissonance.Mailer, adapter: Swoosh.Adapters.Resend, api_key: resend_key

    smtp_host = env.("SMTP_HOST") ->
      https_required.()

      # SMTP_TLS: "starttls" (default, port 587), "ssl" (implicit TLS, port 465) or "none" (local relays).
      tls = env.("SMTP_TLS") || "starttls"

      smtp_port = String.to_integer(env.("SMTP_PORT") || if(tls == "ssl", do: "465", else: "587"))

      verify = [
        verify: :verify_peer,
        cacerts: :public_key.cacerts_get(),
        server_name_indication: String.to_charlist(smtp_host),
        depth: 99,
        customize_hostname_check: [match_fun: :public_key.pkix_verify_hostname_match_fun(:https)]
      ]

      transport =
        case tls do
          "ssl" -> [ssl: true, tls: :never, sockopts: verify]
          "none" -> [ssl: false, tls: :never]
          _ -> [ssl: false, tls: :always, tls_options: verify]
        end

      auth =
        if env.("SMTP_USERNAME") do
          [auth: :always, username: env.("SMTP_USERNAME"), password: env.("SMTP_PASSWORD") || ""]
        else
          [auth: :never]
        end

      config :dissonance,
             Dissonance.Mailer,
             [adapter: Swoosh.Adapters.SMTP, relay: smtp_host, port: smtp_port, retries: 1] ++
               transport ++ auth

    true ->
      :ok
  end

  # Resend's webhooks (delivery events) are verified with this secret ("whsec_...").
  config :dissonance, :resend_webhook_secret, env.("RESEND_WEBHOOK_SECRET")

  # Push no app Android (Firebase Cloud Messaging). JSON da chave da service
  # account do projeto Firebase; sem ele nenhum push é enviado.
  config :dissonance, :firebase_service_account_json, System.get_env("FIREBASE_SERVICE_ACCOUNT_JSON")

  # Assisted moderation (Dissonance.AutoMod): with an Anthropic API key, messages the local
  # rules find suspect are read by Claude; without one, servers that turn it on get the rules.
  config :dissonance, :automod,
    api_key: System.get_env("ANTHROPIC_API_KEY"),
    model: System.get_env("AUTOMOD_MODEL", "claude-opus-5-5")

  # Outside checks for people setting up an instance with ./dissonance (Dissonance.SelfhostCheck):
  # on unless SELFHOST_CHECKS=off.
  config :dissonance, :selfhost_checks, env.("SELFHOST_CHECKS") not in ["off", "false", "0"]

  # S3 (LocalStack in development, S3 or R2 in production) only keeps a best-effort copy of
  # what is stored on disk (`Dissonance.Storage`). Without S3_ACCESS_KEY and S3_SECRET_KEY
  # there is no copy at all, and nothing tries Amazon's servers, which ExAws would by default
  # (a self-hosted instance, docs/setup-wizard.md).
  s3_key = env.("S3_ACCESS_KEY")
  s3_secret = env.("S3_SECRET_KEY")
  s3_endpoint = if url = env.("S3_ENDPOINT"), do: URI.parse(url)

  # In production LocalStack is on the server's own disk, where the uploads already are.
  localstack_in_prod? = config_env() == :prod and match?(%URI{host: "localstack"}, s3_endpoint)

  config :dissonance,
         :s3_mirror,
         not is_nil(s3_key) and not is_nil(s3_secret) and not localstack_in_prod?

  if s3_key && s3_secret do
    config :ex_aws, access_key_id: s3_key, secret_access_key: s3_secret
  end

  # Without S3_ENDPOINT: Amazon S3 in S3_REGION.
  config :ex_aws, :s3, region: System.get_env("S3_REGION", "us-east-1")

  if s3_endpoint do
    config :ex_aws, :s3,
      scheme: "#{s3_endpoint.scheme}://",
      host: s3_endpoint.host,
      port: s3_endpoint.port || 443
  end
end
