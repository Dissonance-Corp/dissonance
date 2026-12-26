defmodule Dissonance.Federation.Typing do
  @moduledoc """
  "Someone is typing" in conversations across instances (docs/federation.md section 10):
  relayed by the hub, sent once and forgotten, never queued.

    * Someone of this instance types in a conversation that spans instances (`local/3`): a
      follower tells the hub; the hub tells its followers.
    * Another instance says so (`remote/3`, `POST /api/federation/v1/dm/:id/typing`): the
      apps with the conversation open hear it as from that person's account here, and the
      hub passes it on to its other followers.

  The apps say "typing" with every key; another instance is told at most every 3 seconds
  per person and conversation, and when they stop. The apps show it until they hear the
  stop; one that was lost, or overtook its start on the way, would leave it shown for
  good, so here someone of another instance stops typing by themselves when nothing came
  for 8 seconds. People are named by their home and their id there
  (`DirectGroups.ref/1`); typing never makes a card for someone this instance does not
  know.
  """

  use GenServer

  alias Dissonance.{DirectMessaging, Repo}
  alias Dissonance.Accounts.User
  alias Dissonance.DirectMessaging.Conversation
  alias Dissonance.Federation
  alias Dissonance.Federation.{Cards, Client, Direct, DirectGroups}

  @table :federation_typing
  @every_ms 3_000

  def start_link(_opts), do: GenServer.start_link(__MODULE__, nil, name: __MODULE__)

  @impl true
  def init(nil) do
    :ets.new(@table, [:named_table, :public, :set])
    {:ok, %{}}
  end

  # `timers`: {conversation, user} => the timer that makes them stop typing.
  @impl true
  def handle_cast({:heard, key, true}, timers) do
    cancel(timers[key])
    {:noreply, Map.put(timers, key, Process.send_after(self(), {:expired, key}, expire_ms()))}
  end

  def handle_cast({:heard, key, false}, timers) do
    cancel(timers[key])
    {:noreply, Map.delete(timers, key)}
  end

  @impl true
  def handle_info({:expired, {conversation_id, user_id} = key}, timers) do
    stopped(conversation_id, user_id)
    {:noreply, Map.delete(timers, key)}
  end

  # Someone of another instance with no news for this long stopped typing.
  defp expire_ms, do: Application.get_env(:dissonance, :federation_typing_expire_ms, 8_000)

  defp cancel(ref) when is_reference(ref), do: Process.cancel_timer(ref)
  defp cancel(_), do: :ok

  defp stopped(conversation_id, user_id) do
    case Repo.get(User, user_id) do
      %User{} = user -> show(conversation_id, user, false)
      nil -> :ok
    end
  end

  defp show(conversation_id, %User{} = user, typing) do
    DissonanceWeb.Endpoint.broadcast("dm:#{conversation_id}", "typing", %{
      userId: user.id,
      displayName: user.display_name,
      typing: typing
    })
  end

  @doc "`user`, of this instance, started (`true`) or stopped typing in `conversation_id`."
  def local(conversation_id, %User{} = user, typing?) when is_boolean(typing?) do
    with true <- due?(conversation_id, user.id, typing?),
         true <- Direct.federated?(conversation_id),
         %Conversation{} = c <- Repo.get(Conversation, conversation_id) do
      domains = if c.hub_domain, do: [c.hub_domain], else: Direct.followers(c)
      tell(domains, c.id, DirectGroups.ref(user), typing?)
    end

    :ok
  end

  # A start at most every few seconds; a stop only after a start went out.
  defp due?(conversation_id, user_id, true) do
    key = {conversation_id, user_id}
    now = System.monotonic_time(:millisecond)

    case :ets.lookup(@table, key) do
      [{_, at}] when now - at < @every_ms ->
        false

      _ ->
        :ets.insert(@table, {key, now})
        true
    end
  end

  defp due?(conversation_id, user_id, false),
    do: :ets.take(@table, {conversation_id, user_id}) != []

  @doc false
  # POST /api/federation/v1/dm/:id/typing {person, typing}: someone of a conversation `domain`
  # takes part in typed. `:ok` or `{:error, :not_found}`.
  def remote(domain, conversation_id, %{"person" => %{} = person, "typing" => typing})
      when is_boolean(typing) do
    with {:ok, c} <- Direct.related_conversation(domain, conversation_id),
         true <- may_speak_for?(c, domain, person),
         %User{} = user <- known(person),
         true <- DirectMessaging.member?(c.id, user.id) do
      show(c.id, user, typing)
      GenServer.cast(__MODULE__, {:heard, {c.id, user.id}, typing})

      # The hub passes it on to the other instances that share the conversation.
      if is_nil(c.hub_domain), do: tell(Direct.followers(c) -- [domain], c.id, person, typing)
      :ok
    else
      _ -> {:error, :not_found}
    end
  end

  def remote(_domain, _conversation_id, _body), do: {:error, :not_found}

  # To the hub, a follower speaks for its own people; to a follower, the hub for anyone else.
  defp may_speak_for?(%Conversation{hub_domain: nil}, domain, %{"domain" => d}), do: d == domain
  defp may_speak_for?(%Conversation{}, _domain, %{"domain" => d}), do: d != Federation.domain()
  defp may_speak_for?(_c, _domain, _person), do: false

  defp known(%{"domain" => domain, "id" => id}) when is_binary(domain) and is_binary(id) do
    if domain == Federation.domain() do
      with {:ok, id} <- Ecto.UUID.cast(id),
           %User{home_domain: nil} = u <- Repo.get(User, id),
           do: u,
           else: (_ -> nil)
    else
      Cards.get(domain, id)
    end
  end

  defp known(_person), do: nil

  # Once, off the caller: a lost one is simply not shown.
  defp tell([], _conversation_id, _person, _typing), do: :ok

  defp tell(domains, conversation_id, person, typing) do
    body = %{"person" => person, "typing" => typing}

    send_all = fn ->
      for domain <- domains,
          do:
            Client.request(
              domain,
              "POST",
              "/api/federation/v1/dm/#{conversation_id}/typing",
              body
            )
    end

    if Application.get_env(:dissonance, :federation_typing_async, true),
      do: Task.Supervisor.start_child(Dissonance.TaskSupervisor, send_all),
      else: send_all.()

    :ok
  end
end
