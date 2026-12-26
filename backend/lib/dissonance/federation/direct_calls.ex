defmodule Dissonance.Federation.DirectCalls do
  @moduledoc """
  Calls in a direct conversation with someone of another instance (docs/federation.md 9.4).

  **The hub hosts the call** in its own LiveKit, with its own `Dissonance.DmCalls`: the other
  person is their card there. A follower's people never call there themselves: their apps ask
  their own instance, as for any call, and it asks the hub as them (`forward/4`,
  `POST /api/federation/v1/dm/:id/call {as, action, video}`). The hub answers with the call and
  a token for its room, in which they go by their id at home (`DmCalls.identity/1`), so their
  app knows itself; the room's address is one the other instance's apps can reach
  (`livekit_url/0`). The call stays encrypted with the key from the conversation's group, as
  any call in an encrypted conversation (docs/e2ee.md section 16): the hub's LiveKit sees who
  is in it, and no audio or video.

  **Every change goes to the follower** (`relay/2`, `POST …/dm/:id/call-state`), at once and
  not queued (a ring cannot wait for the outbox), stamped with when it was sent so a late one
  never undoes a newer one. The follower keeps the call for its people's apps (`GET
  /api/dm-calls`), tells them (`dm_call` on their topics, with their ids here), rings their
  phone, and keeps the call's line when it is over. A change can still be lost: while it keeps
  a call, the follower asks the hub how it is every 20 seconds (`GET …/dm/:id/call`), and
  one the hub no longer has is over.
  """

  use GenServer
  import Ecto.Query
  require Logger

  alias Dissonance.{DirectMessaging, DmCalls, Repo, Voice}
  alias Dissonance.Accounts.User
  alias Dissonance.DirectMessaging.{Conversation, DirectMessage}
  alias Dissonance.Federation
  alias Dissonance.Federation.{Cards, Client, Direct, DirectGroups}
  alias DissonanceWeb.DmEvents

  def start_link(_opts), do: GenServer.start_link(__MODULE__, nil, name: __MODULE__)

  defp check_ms, do: Application.get_env(:dissonance, :federation_calls_check_ms, 20_000)

  @impl true
  def init(nil) do
    schedule_check()
    # conversation id => %{view: the call as this instance's apps read it, version, hub}
    {:ok, %{}}
  end

  defp schedule_check do
    case check_ms() do
      ms when is_integer(ms) and ms > 0 -> Process.send_after(self(), :check, ms)
      _ -> :ok
    end
  end

  # ---------------------------------------------------------------------------
  # People
  # ---------------------------------------------------------------------------

  # Someone a call names: one of this instance's people, or a card it already has.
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

  defp known(_ref), do: nil

  # Someone a call of `conversation_id` names, only if they are in that conversation: the hub
  # can't name, or ring, anyone else here.
  defp member(conversation_id, ref) do
    case known(ref) do
      %User{} = u -> if DirectMessaging.member?(conversation_id, u.id), do: u
      nil -> nil
    end
  end

  # ---------------------------------------------------------------------------
  # The hub
  # ---------------------------------------------------------------------------

  @doc """
  A call hosted here changed (`view` as `DmCalls.view/1`; `line` its line, once over): the
  instances of its people of other instances hear it.
  """
  def relay(view, line) do
    people = Repo.all(from u in User, where: u.id in ^[view.callerId, view.calleeId])
    domains = people |> Enum.map(& &1.home_domain) |> Enum.reject(&is_nil/1) |> Enum.uniq()

    if domains != [] and Federation.enabled?() do
      body = %{
        "call" => wire(view, people),
        "line" => line_wire(line),
        "version" => System.system_time(:microsecond)
      }

      for domain <- domains,
          do: send_off(fn -> tell(domain, view.conversationId, body) end)
    end

    :ok
  end

  # Once more a second later if it did not get there: a ring that never arrives is a missed
  # call for nobody's fault.
  defp tell(domain, conversation_id, body) do
    path = "/api/federation/v1/dm/#{conversation_id}/call-state"

    case Client.request(domain, "POST", path, body) do
      {:ok, status, _} when status in 200..299 ->
        :ok

      _ ->
        Process.sleep(1_000)
        Client.request(domain, "POST", path, body)
    end
  end

  defp send_off(fun) do
    if Application.get_env(:dissonance, :federation_calls_async, true),
      do: Task.Supervisor.start_child(Dissonance.TaskSupervisor, fun),
      else: fun.()
  end

  # The call between instances: people by their home and id there.
  defp wire(view, people) do
    by_id = Map.new(people, &{&1.id, &1})
    ref = fn id -> by_id[id] && DirectGroups.ref(by_id[id]) end

    %{
      "conversationId" => view.conversationId,
      "state" => view.state,
      "caller" => ref.(view.callerId),
      "callee" => ref.(view.calleeId),
      "video" => view.video,
      "startedAt" => view.startedAt,
      "answeredAt" => view.answeredAt,
      "participants" => view.participants |> Enum.map(ref) |> Enum.reject(&is_nil/1),
      "reason" => view.reason
    }
  end

  defp line_wire(nil), do: nil

  defp line_wire(%DirectMessage{} = line) do
    line = Repo.preload(line, :author)

    %{
      "id" => line.id,
      "author" => line.author && DirectGroups.ref(line.author),
      "meta" => line.meta,
      "insertedAt" => line.inserted_at
    }
  end

  @doc false
  # POST /api/federation/v1/dm/:id/call {as, action, video}: one of `domain`'s people calls,
  # answers, rejoins, declines or leaves a call of a conversation hosted here.
  # `{:ok, %{call, voice}}`, `:ok` or `{:error, reason}` as `DmCalls` gives it.
  def call_for(domain, conversation_id, %{"as" => as, "action" => action} = body) do
    with {:ok, c} <- Direct.related_conversation(domain, conversation_id),
         nil <- c.hub_domain,
         %User{} = card <- Cards.get(domain, as),
         true <- DirectMessaging.member?(c.id, card.id) do
      case action do
        "start" -> c.id |> DmCalls.start(card, body["video"] == true) |> with_voice(c, card)
        "accept" -> c.id |> DmCalls.accept(card) |> with_voice(c, card)
        "join" -> c.id |> DmCalls.rejoin(card) |> with_voice(c, card)
        "decline" -> DmCalls.decline(c.id, card)
        "leave" -> DmCalls.leave(c.id, card)
        _ -> {:error, :invalid}
      end
    else
      {:error, _} = error -> error
      _ -> {:error, :not_found}
    end
  end

  def call_for(_domain, _conversation_id, _body), do: {:error, :invalid}

  defp with_voice({:ok, view}, c, card) do
    room = DmCalls.room(c.id)
    people = Repo.all(from u in User, where: u.id in ^[view.callerId, view.calleeId])

    {:ok,
     %{
       call: wire(view, people),
       version: System.system_time(:microsecond),
       voice: %{
         token:
           Voice.generate_livekit_token(room, card,
             can_speak: true,
             can_video: true,
             identity: DmCalls.identity(card)
           ),
         url: livekit_url(),
         room: room,
         canSpeak: true,
         canVideo: true,
         serverMuted: false
       }
     }}
  end

  defp with_voice(error, _c, _card), do: error

  @doc """
  The address of this instance's LiveKit for apps of other instances: `LIVEKIT_PUBLIC_URL`,
  else `LIVEKIT_URL`. One on this machine or its private network can't be reached from
  elsewhere: then this instance's own address, where the web app also finds it (behind the
  same proxy), unless federation runs over plain HTTP (two instances on one machine).
  """
  def livekit_url do
    url =
      System.get_env("LIVEKIT_PUBLIC_URL") ||
        System.get_env("LIVEKIT_URL", "http://localhost:7880")

    %URI{host: host} = URI.parse(url)

    if Federation.insecure_http?() or not local_host?(host),
      do: url,
      else: String.replace(Federation.base_url(), ~r/\Ahttp/, "ws")
  end

  defp local_host?(host) when host in ["localhost", "livekit"], do: true

  defp local_host?(host) when is_binary(host) do
    case :inet.parse_address(String.to_charlist(host)) do
      {:ok, ip} -> not Dissonance.LinkPreviews.public_ip?(ip)
      _ -> not String.contains?(host, ".")
    end
  end

  defp local_host?(_host), do: true

  @doc false
  # GET /api/federation/v1/dm/:id/call: the call of a conversation hosted here, for a
  # follower checking it is still on. `{:ok, %{call, version}}` or `{:error, :not_found}`.
  def current_for(domain, conversation_id) do
    with {:ok, c} <- Direct.related_conversation(domain, conversation_id),
         nil <- c.hub_domain,
         %{} = view <- DmCalls.current(c.id) do
      people = Repo.all(from u in User, where: u.id in ^[view.callerId, view.calleeId])
      {:ok, %{call: wire(view, people), version: System.system_time(:microsecond)}}
    else
      _ -> {:error, :not_found}
    end
  end

  # ---------------------------------------------------------------------------
  # The follower
  # ---------------------------------------------------------------------------

  @doc "The conversation `id` when it is hosted elsewhere and `user` is in it, else nil."
  def elsewhere(id, %User{id: user_id}) do
    with {:ok, id} <- Ecto.UUID.cast(id),
         %Conversation{hub_domain: hub} = c when is_binary(hub) <- Repo.get(Conversation, id),
         true <- DirectMessaging.member?(c.id, user_id) do
      c
    else
      _ -> nil
    end
  end

  @doc """
  `user` calls, answers, rejoins, declines or leaves (`action`) the call of a conversation
  hosted elsewhere: the hub decides. `{:ok, %{call, voice}}` (the call as this instance's apps
  read it), `:ok`, or `{:error, :no_call | :not_found | :not_direct | :not_friends |
  :unreachable}`.
  """
  def forward(%Conversation{hub_domain: hub} = c, %User{} = user, action, params) do
    body = %{"as" => user.id, "action" => action, "video" => params["video"] in [true, "true"]}

    case Client.request(hub, "POST", "/api/federation/v1/dm/#{c.id}/call", body, timeout: 15_000) do
      {:ok, 200, %{"call" => call, "voice" => voice} = answer} ->
        view = keep(hub, c.id, call, answer["version"])
        {:ok, %{call: view, voice: voice}}

      {:ok, status, _} when status in 200..299 ->
        :ok

      {:ok, _status, %{"error" => error}}
      when error in ~w(no_call not_found not_direct not_friends) ->
        {:error, String.to_existing_atom(error)}

      _ ->
        {:error, :unreachable}
    end
  end

  @doc "The calls of conversations hosted elsewhere that `user` is part of, as `DmCalls.view/1`."
  def list_for(%User{id: user_id}), do: GenServer.call(__MODULE__, {:list, user_id})

  @doc false
  # POST /api/federation/v1/dm/:id/call-state {call, line, version}: the hub says how a call
  # is. `:ok` or `{:error, :not_found}`.
  def handle_state(domain, conversation_id, %{"call" => %{} = call} = body) do
    with {:ok, id} <- Ecto.UUID.cast(conversation_id),
         %Conversation{hub_domain: ^domain} <- Repo.get(Conversation, id) do
      keep(domain, id, call, body["version"])
      insert_line(id, body["line"])
      :ok
    else
      _ -> {:error, :not_found}
    end
  end

  def handle_state(_domain, _conversation_id, _body), do: {:error, :invalid}

  # The hub's call, kept and told to this instance's people (unless a newer one is here).
  defp keep(hub, id, call, version) do
    view = local_view(id, call)
    version = if is_integer(version), do: version, else: System.system_time(:microsecond)

    case GenServer.call(__MODULE__, {:keep, id, hub, view, version}) do
      {:fresh, first?} ->
        publish(view)

        # It rings for one of this instance's people: their phone too (within limits, per
        # instance and per person, so a hub can't make a phone ring on and on).
        if first? and view.state == "ringing" and local?(view.calleeId) and rings?(hub, view),
          do: Dissonance.Push.notify_call(view.calleeId, id, view.callerName, view.video)

      :stale ->
        :ok
    end

    view
  end

  defp rings?(hub, view) do
    Dissonance.RateLimit.check(:federation_ring, "peer:" <> hub) == :ok and
      Dissonance.RateLimit.check(:federation_ring_person, view.calleeId) == :ok
  end

  # As this instance's apps read a call: people by their account here.
  defp local_view(id, call) do
    caller = member(id, call["caller"])
    callee = member(id, call["callee"])

    %{
      conversationId: id,
      state: call["state"],
      callerId: caller && caller.id,
      callerName: caller && caller.display_name,
      callerAvatar: caller && caller.avatar_url,
      calleeId: callee && callee.id,
      video: call["video"] == true,
      startedAt: call["startedAt"],
      answeredAt: call["answeredAt"],
      participants:
        for(ref <- call["participants"] || [], u = member(id, ref), do: u.id) |> Enum.sort(),
      reason: call["reason"]
    }
  end

  defp local?(nil), do: false
  defp local?(id), do: match?(%User{home_domain: nil}, Repo.get(User, id))

  defp publish(view) do
    for id <- [view.callerId, view.calleeId],
        id,
        do: DissonanceWeb.Endpoint.broadcast("user:#{id}", "dm_call", view)

    :ok
  end

  # The call's line ("missed call", how long it lasted), with the hub's id.
  defp insert_line(conversation_id, %{"id" => id} = line) do
    with {:ok, id} <- Ecto.UUID.cast(id),
         nil <- Repo.get(DirectMessage, id),
         %User{} = author <- member(conversation_id, line["author"]) do
      line =
        Repo.insert!(%DirectMessage{
          id: id,
          conversation_id: conversation_id,
          author_id: author.id,
          kind: "call",
          meta: if(is_map(line["meta"]), do: line["meta"], else: %{}),
          inserted_at: naive(line["insertedAt"])
        })
        |> Repo.preload(:author)

      DmEvents.call_line(conversation_id, line)
    end

    :ok
  end

  defp insert_line(_conversation_id, _line), do: :ok

  defp naive(value) when is_binary(value) do
    case NaiveDateTime.from_iso8601(value) do
      {:ok, at} -> NaiveDateTime.truncate(at, :second)
      _ -> NaiveDateTime.utc_now() |> NaiveDateTime.truncate(:second)
    end
  end

  defp naive(_), do: NaiveDateTime.utc_now() |> NaiveDateTime.truncate(:second)

  @doc false
  # Tests: every call kept here is checked with its hub now (the timer does it every 20 s).
  def check_now do
    for {id, hub} <- GenServer.call(__MODULE__, :kept), do: check(hub, id)
    :ok
  end

  # Asks the hub how a call is: gone there is over here.
  defp check(hub, id) do
    case Client.request(hub, "GET", "/api/federation/v1/dm/#{id}/call") do
      {:ok, 200, %{"call" => call} = answer} ->
        keep(hub, id, call, answer["version"])

      {:ok, 404, _} ->
        case GenServer.call(__MODULE__, {:over, id}) do
          %{} = view -> publish(%{view | state: "ended", reason: view.reason || "ended"})
          nil -> :ok
        end

      _ ->
        :ok
    end
  end

  @impl true
  def handle_call({:keep, id, hub, view, version}, _from, calls) do
    case calls[id] do
      %{version: v} when v >= version ->
        {:reply, :stale, calls}

      old ->
        calls =
          if view.state == "ended",
            do: Map.delete(calls, id),
            else: Map.put(calls, id, %{view: view, version: version, hub: hub})

        {:reply, {:fresh, is_nil(old)}, calls}
    end
  end

  def handle_call({:list, user_id}, _from, calls) do
    mine =
      for {_, %{view: v}} <- calls, user_id in [v.callerId, v.calleeId], do: v

    {:reply, mine, calls}
  end

  def handle_call(:kept, _from, calls),
    do: {:reply, for({id, %{hub: hub}} <- calls, do: {id, hub}), calls}

  def handle_call({:over, id}, _from, calls),
    do: {:reply, calls[id] && calls[id].view, Map.delete(calls, id)}

  @impl true
  def handle_info(:check, calls) do
    schedule_check()

    for {id, %{hub: hub}} <- calls,
        do: Task.Supervisor.start_child(Dissonance.TaskSupervisor, fn -> check(hub, id) end)

    {:noreply, calls}
  end

  def handle_info(_msg, calls), do: {:noreply, calls}
end
