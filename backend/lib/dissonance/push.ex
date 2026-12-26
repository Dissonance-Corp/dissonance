defmodule Dissonance.Push do
  @moduledoc """
  Push no celular (app Android) para avisar de mensagens quando o app está fechado.

  O aparelho registra o token FCM em `POST /api/me/push-token`. Ao chegar uma
  mensagem, quem não está com o app em uso (sem presença, ou com o app do celular
  em segundo plano) e não está em "não perturbar" recebe um push. Quem está com o
  app aberto recebe pelo socket, como sempre. As regras
  de modo foco (canal silenciado, "só menções") já foram aplicadas por quem chama.

  ## O token vale enquanto a sessão vale

  Um push leva o nome de quem escreveu e o começo da mensagem para a tela de um aparelho.
  Por isso o token fica ligado à sessão que o registrou (`push_tokens.session_id`):

    * quando a sessão acaba (sair, ser desconectada em Configurações › Sessões, "sair de
      todos os outros", o admin revogar o acesso, suspensão, troca de senha), a linha do
      token some junto, pela chave estrangeira;
    * um token cuja sessão venceu, ou de uma conta suspensa, não recebe nada (`deliver/2`).

  Tokens registrados antes dessa ligação não têm sessão. Continuam valendo até o app abrir
  de novo (ele registra o token a cada abertura, agora com a sessão), mas só por um tempo
  de sessão desde o último registro, e somem quando qualquer sessão da conta é encerrada
  de outro lugar (`forget_unbound/1`): não dá para saber de qual aparelho eram.
  """

  import Ecto.Query, warn: false

  require Logger

  alias Dissonance.Accounts.{Session, User}
  alias Dissonance.Push.Token
  alias Dissonance.Repo
  alias DissonanceWeb.Presence

  @preview_length 120

  # ---------------------------------------------------------------------------
  # Tokens
  # ---------------------------------------------------------------------------

  @doc """
  Guarda o token do aparelho para o usuário. Um token pertence a uma conta só, e à sessão
  `session_id` (a do pedido que o registrou): ele acaba com ela.
  """
  def register_token(%User{id: user_id}, token, platform \\ "android", session_id \\ nil) do
    %Token{}
    |> Token.changeset(%{
      user_id: user_id,
      token: token,
      platform: platform,
      session_id: session_id
    })
    |> Repo.insert(
      on_conflict: {:replace, [:user_id, :platform, :session_id, :updated_at]},
      conflict_target: :token
    )
  end

  @doc """
  Remove os tokens de `user_id` que não têm sessão (registrados antes de o token ser ligado
  à sessão). Chamado quando uma sessão da conta é encerrada de outro lugar: sem a ligação
  não dá para saber qual aparelho era, então todos precisam se registrar de novo, o que o
  app faz sozinho na próxima abertura.
  """
  def forget_unbound(user_id) do
    Repo.delete_all(from t in Token, where: t.user_id == ^user_id and is_nil(t.session_id))
    :ok
  end

  @doc "Remove o token do aparelho (só se for deste usuário). Idempotente."
  def delete_token(%User{id: user_id}, token) when is_binary(token) do
    Repo.delete_all(from t in Token, where: t.user_id == ^user_id and t.token == ^token)
    :ok
  end

  @doc "Remove tokens que o FCM disse que não existem mais."
  def delete_tokens(tokens) when is_list(tokens) do
    Repo.delete_all(from t in Token, where: t.token in ^tokens)
    :ok
  end

  # ---------------------------------------------------------------------------
  # Avisos
  # ---------------------------------------------------------------------------

  @doc "Nova mensagem direta para `recipient_ids`. Num grupo, `group` é o nome dele."
  def notify_dm(recipient_ids, conversation_id, message, group \\ nil) do
    author = message[:authorName] || "Nova mensagem"

    deliver(recipient_ids, %{
      title: if(group, do: "#{author} em #{group}", else: author),
      body: preview(message),
      url: "/app/dm/#{conversation_id}",
      tag: "dm:#{conversation_id}"
    })
  end

  @doc "Uma chamada direta (`Dissonance.DmCalls`) tocando para `user_id`."
  def notify_call(user_id, conversation_id, caller_name, video?) do
    deliver([user_id], %{
      title: caller_name || "Chamada",
      body: if(video?, do: "Chamada de vídeo", else: "Chamada de voz"),
      url: "/app/dm/#{conversation_id}",
      tag: "call:#{conversation_id}"
    })
  end

  @doc "Nova mensagem num canal de servidor para `user_ids` (já filtrados pelo modo foco)."
  def notify_channel(user_ids, server, channel, message) do
    # Quem desligou os avisos no celular para este servidor.
    user_ids = Dissonance.FocusMode.with_mobile_push(user_ids, server.id)
    # Convidados de outras instâncias: quem os avisa é a instância deles (só menções).
    Dissonance.Federation.Notify.channel(user_ids, server, channel, message)
    author = message[:authorName] || "Alguém"

    deliver(user_ids, %{
      title: "##{channel.name} (#{server.name})",
      body: "#{author}: #{preview(message)}",
      url: "/app/servers/#{server.id}/channels/#{channel.id}",
      tag: "channel:#{channel.id}"
    })
  end

  @doc """
  Alguém mencionou `user_id` num servidor de outra instância que a pessoa visita
  (`Dissonance.Federation.Notify`): o nome do servidor e da instância, nunca o texto.
  """
  def notify_elsewhere(user_id, %{title: server, instance: instance, url: url, tag: tag}) do
    deliver([user_id], %{
      title: "#{server} (#{instance})",
      body: "Mencionaram você",
      url: url,
      tag: tag
    })
  end

  @doc "Algo da agenda (`Dissonance.Calendar`): evento marcado, cancelado, perto, alguém desistiu."
  def notify_calendar([], _event, _title, _body), do: :ok

  def notify_calendar(user_ids, event, title, body) do
    deliver(user_ids, %{
      title: title,
      body: body,
      url: "/app/calendar?event=#{event.id}",
      tag: "calendar:#{event.id}"
    })
  end

  defp deliver(user_ids, payload) do
    recipients = user_ids |> Enum.reject(&Presence.active?/1) |> reject_dnd()

    tokens = if recipients == [], do: [], else: live_tokens(recipients)

    if tokens != [] do
      sender().deliver(Enum.map(tokens, &Map.put(payload, :token, &1)))
    end

    :ok
  rescue
    # Um problema no push nunca pode atrapalhar o envio da mensagem de chat.
    e ->
      Logger.warning("[Push] falha ao preparar o aviso: #{Exception.message(e)}")
      :ok
  end

  # Os tokens que podem receber: de uma conta que não está suspensa, e de uma sessão que
  # ainda vale. Um token sem sessão (de antes da ligação) vale por um tempo de sessão desde
  # a última vez em que o app o registrou.
  defp live_tokens(user_ids) do
    now = DateTime.utc_now()

    unbound_since =
      NaiveDateTime.add(NaiveDateTime.utc_now(), -Dissonance.Accounts.session_max_age(), :second)

    Repo.all(
      from t in Token,
        join: u in User,
        on: u.id == t.user_id,
        left_join: s in Session,
        on: s.id == t.session_id,
        where: t.user_id in ^user_ids and is_nil(u.suspended_at),
        where:
          (not is_nil(s.id) and s.expires_at > ^now) or
            (is_nil(t.session_id) and t.updated_at > ^unbound_since),
        select: t.token
    )
  end

  defp reject_dnd([]), do: []

  defp reject_dnd(user_ids) do
    dnd = Repo.all(from u in User, where: u.id in ^user_ids and u.status == "dnd", select: u.id)
    user_ids -- dnd
  end

  defp preview(message) do
    content = message[:content] |> to_string() |> String.trim()

    cond do
      content != "" -> String.slice(content, 0, @preview_length)
      (message[:attachments] || []) != [] -> "Enviou um anexo"
      true -> "Nova mensagem"
    end
  end

  defp sender, do: Application.get_env(:dissonance, :push_sender, Dissonance.Push.Fcm)
end
