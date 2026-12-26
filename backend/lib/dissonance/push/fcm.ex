defmodule Dissonance.Push.Fcm do
  @moduledoc """
  Envio de push pelo Firebase Cloud Messaging (API HTTP v1).

  A credencial é a chave de uma service account do Firebase, no JSON da variável
  de ambiente `FIREBASE_SERVICE_ACCOUNT_JSON` (ver `config/runtime.exs`). Sem ela,
  nada é enviado e o resto do app funciona igual.

  O token de acesso do Google é pedido assinando um JWT (RS256) com a chave
  privada da service account; fica em cache até perto de expirar.
  """

  @behaviour Dissonance.Push.Sender

  require Logger

  # Canal de notificação do Android (criado pelo app, importância alta, com o som do
  # Dissonance): faz a mensagem aparecer como banner com som, como no Discord. O
  # Android não deixa mudar o som de um canal já criado, por isso o id mudou de
  # "messages" para "messages_v2". Mantenha igual a MESSAGES_CHANNEL_ID do app.
  @channel_id "messages_v2"
  # Arquivo em res/raw do app; vale nos Androids sem canais (< 8). Se o app não tiver, usa o padrão.
  @sound "dissonance_notify"

  @scope "https://www.googleapis.com/auth/firebase.messaging"
  @token_uri "https://oauth2.googleapis.com/token"
  @cache_key {__MODULE__, :access_token}

  @impl true
  def deliver(messages) do
    case credentials() do
      nil ->
        :ok

      creds ->
        # Não segura o envio da mensagem de chat enquanto o Google responde.
        Task.start(fn -> Enum.each(messages, &send_one(creds, &1)) end)
        :ok
    end
  end

  @doc "Credenciais da service account (mapa do JSON) ou nil se não configurada."
  def credentials do
    with json when is_binary(json) <- Application.get_env(:dissonance, :firebase_service_account_json),
         {:ok, %{"client_email" => _, "private_key" => _, "project_id" => _} = creds} <-
           Jason.decode(json) do
      creds
    else
      _ -> nil
    end
  end

  @doc "Corpo da requisição `messages:send` para uma mensagem."
  def build_message(%{token: token, title: title, body: body, url: url, tag: tag}) do
    %{
      "message" => %{
        "token" => token,
        "notification" => %{"title" => title, "body" => body},
        # O app lê `url` ao tocar na notificação e abre a conversa certa.
        "data" => %{"url" => url},
        "android" => %{
          "priority" => "HIGH",
          "notification" => %{"tag" => tag, "channel_id" => @channel_id, "sound" => @sound}
        }
      }
    }
  end

  @doc "JWT (RS256) que o Google troca por um token de acesso."
  def build_assertion(%{"client_email" => email, "private_key" => pem}, now) do
    header = %{"alg" => "RS256", "typ" => "JWT"}

    claims = %{
      "iss" => email,
      "scope" => @scope,
      "aud" => @token_uri,
      "iat" => now,
      "exp" => now + 3600
    }

    input = b64(Jason.encode!(header)) <> "." <> b64(Jason.encode!(claims))
    [entry | _] = :public_key.pem_decode(pem)
    key = :public_key.pem_entry_decode(entry)
    input <> "." <> b64(:public_key.sign(input, :sha256, key))
  end

  defp b64(data), do: Base.url_encode64(data, padding: false)

  defp send_one(creds, %{token: token} = message) do
    with {:ok, access_token} <- access_token(creds) do
      url = "https://fcm.googleapis.com/v1/projects/#{creds["project_id"]}/messages:send"

      case Req.post(url,
             json: build_message(message),
             auth: {:bearer, access_token},
             retry: false
           ) do
        {:ok, %{status: 200}} ->
          :ok

        # Token de um app desinstalado ou que renovou o token: não serve mais.
        {:ok, %{status: 404}} ->
          Dissonance.Push.delete_tokens([token])

        other ->
          Logger.warning("[Push] FCM recusou o envio: #{inspect(other, limit: 5)}")
      end
    end
  rescue
    e -> Logger.warning("[Push] falha ao enviar para o FCM: #{Exception.message(e)}")
  end

  defp access_token(creds) do
    now = System.system_time(:second)

    case :persistent_term.get(@cache_key, nil) do
      {token, expires_at} when expires_at > now + 60 -> {:ok, token}
      _ -> fetch_access_token(creds, now)
    end
  end

  defp fetch_access_token(creds, now) do
    response =
      Req.post(@token_uri,
        form: [
          grant_type: "urn:ietf:params:oauth:grant-type:jwt-bearer",
          assertion: build_assertion(creds, now)
        ],
        retry: false
      )

    case response do
      {:ok, %{status: 200, body: %{"access_token" => token, "expires_in" => ttl}}} ->
        :persistent_term.put(@cache_key, {token, now + ttl})
        {:ok, token}

      other ->
        Logger.warning("[Push] não consegui o token de acesso do Google: #{inspect(other, limit: 5)}")
        {:error, :no_access_token}
    end
  end
end
