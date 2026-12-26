defmodule DissonanceWeb.PresenceVoiceTest do
  @moduledoc """
  Quem está em cada sala de voz, do ponto de vista de quem observa (`presence:global`).

  Os "atores" (quem entra, sai, muda de estado) usam o canal de verdade, no processo de teste.
  Cada "observador" é um processo que assina o tópico como o canal faz no join (assina,
  lê o estado) e depois aplica cada `presence_diff` como o `Presence.syncDiff` do cliente JS,
  guardando uma foto da sala a cada mensagem aplicada. Assim os testes provam o que um
  observador enxerga ao longo do tempo (ninguém some no meio), e não só o estado final.
  """
  use ExUnit.Case, async: false

  import Phoenix.ChannelTest
  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.Repo
  alias DissonanceWeb.Presence
  alias DissonanceWeb.UserSocket

  @endpoint DissonanceWeb.Endpoint
  @topic "presence:global"
  @room "11111111-1111-4111-8111-111111111111"
  @other_room "22222222-2222-4222-8222-222222222222"

  setup do
    :ok = Ecto.Adapters.SQL.Sandbox.checkout(Repo)
    Ecto.Adapters.SQL.Sandbox.mode(Repo, {:shared, self()})

    # Both rooms are real voice channels of one server, and every user created here joins
    # it: presence only shows people who share a server (or are friends).
    owner = insert_user()
    room = Dissonance.DataCase.voice_room(owner, @room)
    server = Repo.get!(Dissonance.Servers.Server, room.server_id)
    Repo.insert!(%Dissonance.Channels.Channel{id: @other_room, server_id: server.id, name: "voz 2", type: "voice"})
    Process.put(:voice_server, server)
    :ok
  end

  # ---------------------------------------------------------------------------
  # Observador
  # ---------------------------------------------------------------------------

  defmodule Observer do
    @moduledoc false

    def start do
      parent = self()

      pid =
        spawn_link(fn ->
          :ok = Phoenix.PubSub.subscribe(Dissonance.PubSub, "presence:global")
          state = from_list(DissonanceWeb.Presence.list("presence:global"))
          send(parent, {:observing, self()})
          loop(%{state: state, snapshots: [to_view(state)], waiting: nil})
        end)

      receive do
        {:observing, ^pid} -> pid
      after
        5_000 -> raise "observador não iniciou"
      end
    end

    def snapshots(pid), do: call(pid, :snapshots)
    def current(pid), do: call(pid, :current)

    @doc "Bloqueia até a visão do observador satisfazer `fun` (sem polling: reavalia a cada diff)."
    def await(pid, fun, timeout \\ 5_000) do
      ref = make_ref()
      send(pid, {:await, self(), ref, fun})

      receive do
        {^ref, :ok, view} -> view
      after
        timeout ->
          ExUnit.Assertions.flunk(
            "o observador nunca viu o estado esperado. Visão final: #{inspect(current(pid))}"
          )
      end
    end

    defp call(pid, msg) do
      ref = make_ref()
      send(pid, {:call, self(), ref, msg})

      receive do
        {^ref, reply} -> reply
      after
        5_000 -> raise "observador não respondeu a #{inspect(msg)}"
      end
    end

    defp loop(st) do
      receive do
        {:call, from, ref, :snapshots} ->
          send(from, {ref, Enum.reverse(st.snapshots)})
          loop(st)

        {:call, from, ref, :current} ->
          send(from, {ref, to_view(st.state)})
          loop(st)

        {:await, from, ref, fun} ->
          loop(check_waiting(%{st | waiting: {from, ref, fun}}))

        %Phoenix.Socket.Broadcast{event: "presence_diff", payload: diff} ->
          state = apply_diff(st.state, diff)
          st = %{st | state: state, snapshots: [to_view(state) | st.snapshots]}
          loop(check_waiting(st))

        _other ->
          loop(st)
      end
    end

    defp check_waiting(%{waiting: nil} = st), do: st

    defp check_waiting(%{waiting: {from, ref, fun}} = st) do
      view = to_view(st.state)

      if fun.(view) do
        send(from, {ref, :ok, view})
        %{st | waiting: nil}
      else
        st
      end
    end

    defp from_list(list), do: Map.new(list, fn {key, %{metas: metas}} -> {to_string(key), metas} end)

    # Igual ao syncDiff do JS: joins somam metas (trocando as de mesmo phx_ref),
    # leaves removem por phx_ref.
    defp apply_diff(state, %{joins: joins, leaves: leaves}) do
      state =
        Enum.reduce(joins, state, fn {key, %{metas: metas}}, acc ->
          key = to_string(key)
          refs = Enum.map(metas, & &1.phx_ref)
          kept = Enum.reject(Map.get(acc, key, []), &(&1.phx_ref in refs))
          Map.put(acc, key, kept ++ metas)
        end)

      Enum.reduce(leaves, state, fn {key, %{metas: metas}}, acc ->
        key = to_string(key)
        refs = Enum.map(metas, & &1.phx_ref)

        case Enum.reject(Map.get(acc, key, []), &(&1.phx_ref in refs)) do
          [] -> Map.delete(acc, key)
          rest -> Map.put(acc, key, rest)
        end
      end)
    end

    # O que a UI faz: por pessoa, a sala de voz (qualquer conexão em voz vale),
    # e quantas conexões ela tem (para achar duplicatas).
    defp to_view(state) do
      Map.new(state, fn {key, metas} ->
        voice = Enum.find_value(metas, fn m -> m[:voice_channel_id] end)
        {key, %{voice: voice, connections: length(metas)}}
      end)
    end
  end

  # ---------------------------------------------------------------------------
  # Utilidades
  # ---------------------------------------------------------------------------

  defp insert_user(overrides \\ %{}) do
    attrs =
      %{
        email: "user_#{System.unique_integer([:positive])}@example.com",
        google_sub: "sub_#{System.unique_integer([:positive])}",
        display_name: "User #{System.unique_integer([:positive])}"
      }
      |> Map.merge(overrides)

    user = %User{} |> User.changeset(attrs) |> Repo.insert!()

    case Process.get(:voice_server) do
      nil -> :ok
      server -> {:ok, _} = Dissonance.Servers.add_member(server, user)
    end

    user
  end

  # Abre uma conexão (socket + canal presence:global) como o app faz.
  defp open(user, join_payload \\ %{}) do
    {:ok, {token, _}} = Accounts.create_session(user)
    {:ok, socket} = connect(UserSocket, %{"token" => token})
    {:ok, _reply, socket} = subscribe_and_join(socket, @topic, join_payload)
    socket
  end

  defp close_connection(socket) do
    Process.unlink(socket.channel_pid)
    close(socket)
  end

  defp voice(socket, room, extra \\ %{}) do
    ref = push(socket, "update_voice_channel", Map.merge(%{"voice_channel_id" => room}, extra))
    assert_reply ref, :ok
  end

  defp push_ok(socket, event, payload) do
    ref = push(socket, event, payload)
    assert_reply ref, :ok
  end

  defp join_voice(user, room \\ @room) do
    socket = open(user)
    voice(socket, room)
    socket
  end

  defp in_room(view, room \\ @room), do: for({id, %{voice: ^room}} <- view, do: id)

  defp room_is?(ids, room \\ @room) do
    expected = Enum.sort(ids)
    fn view -> Enum.sort(in_room(view, room)) == expected end
  end

  # Depois de `ids` aparecerem juntos na sala, nenhuma foto seguinte pode perder algum deles.
  defp assert_never_missing(snapshots, ids, room \\ @room) do
    first_full = Enum.find_index(snapshots, fn v -> ids -- in_room(v, room) == [] end)
    assert first_full != nil, "o observador nunca viu #{inspect(ids)} juntos na sala"

    snapshots
    |> Enum.with_index()
    |> Enum.drop(first_full)
    |> Enum.each(fn {v, i} ->
      missing = ids -- in_room(v, room)
      assert missing == [], "foto ##{i}: sumiram #{inspect(missing)} da sala; foto: #{inspect(v)}"
    end)
  end

  # ---------------------------------------------------------------------------
  # A. Quem está fora do canal vê os 3 conectados
  # ---------------------------------------------------------------------------

  test "A: um observador que chega depois enxerga os 3 já conectados na sala" do
    [a, b, c] = for _ <- 1..3, do: insert_user()
    for u <- [a, b, c], do: join_voice(u)

    viewer = Observer.start()
    view = Observer.await(viewer, room_is?([a.id, b.id, c.id]))

    assert Enum.sort(in_room(view)) == Enum.sort([a.id, b.id, c.id])
  end

  # ---------------------------------------------------------------------------
  # B. O 4º entra e os 3 primeiros continuam visíveis o tempo todo
  # ---------------------------------------------------------------------------

  test "B: quando o 4º entra, os 3 primeiros não somem em nenhum momento" do
    [a, b, c, d] = for _ <- 1..4, do: insert_user()
    for u <- [a, b, c], do: join_voice(u)

    viewer = Observer.start()
    Observer.await(viewer, room_is?([a.id, b.id, c.id]))

    join_voice(d)
    Observer.await(viewer, room_is?([a.id, b.id, c.id, d.id]))

    assert_never_missing(Observer.snapshots(viewer), [a.id, b.id, c.id])
  end

  # ---------------------------------------------------------------------------
  # C. Entradas simultâneas
  # ---------------------------------------------------------------------------

  test "C: entradas simultâneas não duplicam nem derrubam ninguém" do
    [a, b, c] = for _ <- 1..3, do: insert_user()
    newcomers = for _ <- 1..6, do: insert_user()
    for u <- [a, b, c], do: join_voice(u)

    viewer = Observer.start()
    Observer.await(viewer, room_is?([a.id, b.id, c.id]))

    # Os canais são abertos em sequência (ChannelTest exige o processo de teste),
    # mas as entradas na sala são disparadas todas de uma vez, sem esperar resposta.
    sockets = Enum.map(newcomers, &open/1)
    refs = Enum.map(sockets, &push(&1, "update_voice_channel", %{"voice_channel_id" => @room}))
    for ref <- refs, do: assert_reply(ref, :ok)

    everyone = Enum.map([a, b, c] ++ newcomers, & &1.id)
    view = Observer.await(viewer, room_is?(everyone))

    assert length(in_room(view)) == 9
    assert Enum.all?(view, fn {_id, %{connections: n}} -> n == 1 end), "conexão duplicada: #{inspect(view)}"
    assert_never_missing(Observer.snapshots(viewer), [a.id, b.id, c.id])
  end

  # ---------------------------------------------------------------------------
  # D. Saída remove só quem saiu
  # ---------------------------------------------------------------------------

  test "D: quem sai da sala some sozinho; os outros ficam" do
    [a, b, c] = for _ <- 1..3, do: insert_user()
    [sa, _sb, _sc] = for u <- [a, b, c], do: join_voice(u)

    viewer = Observer.start()
    Observer.await(viewer, room_is?([a.id, b.id, c.id]))

    voice(sa, nil)
    Observer.await(viewer, room_is?([b.id, c.id]))

    assert_never_missing(Observer.snapshots(viewer), [b.id, c.id])
  end

  test "D: quem fecha o app (cai a conexão) some sozinho; os outros ficam" do
    [a, b] = for _ <- 1..2, do: insert_user()
    sa = join_voice(a)
    join_voice(b)

    viewer = Observer.start()
    Observer.await(viewer, room_is?([a.id, b.id]))

    close_connection(sa)
    Observer.await(viewer, room_is?([b.id]))

    assert_never_missing(Observer.snapshots(viewer), [b.id])
  end

  # ---------------------------------------------------------------------------
  # E. Reconexão
  # ---------------------------------------------------------------------------

  test "E: o observador que reconecta recebe o estado completo, sem duplicar ninguém" do
    [a, b, c, d] = for _ <- 1..4, do: insert_user()
    for u <- [a, b, c], do: join_voice(u)

    first = Observer.start()
    Observer.await(first, room_is?([a.id, b.id, c.id]))

    # Enquanto o observador está fora, o D entra.
    join_voice(d)

    second = Observer.start()
    view = Observer.await(second, room_is?([a.id, b.id, c.id, d.id]))

    assert Enum.all?(view, fn {_id, %{connections: n}} -> n == 1 end)
  end

  test "E: quem reconecta com a chamada em andamento volta na sala sem passar por 'fora da sala'" do
    a = insert_user()
    b = insert_user()
    join_voice(b)

    viewer = Observer.start()

    # Conexão antiga do A, ainda "de pé" no servidor (celular que perdeu a rede sem fechar).
    old = join_voice(a)
    Observer.await(viewer, room_is?([a.id, b.id]))

    # O app reconecta informando o estado de voz no próprio join.
    fresh =
      open(a, %{
        "voice" => %{"voice_channel_id" => @room, "is_muted" => true, "is_deafened" => false}
      })

    close_connection(old)

    view =
      Observer.await(viewer, fn v -> v[a.id] && v[a.id].connections == 1 && v[a.id].voice == @room end)

    assert room_is?([a.id, b.id]).(view)
    assert_never_missing(Observer.snapshots(viewer), [a.id, b.id])

    meta = Presence.get_by_key(@topic, a.id).metas |> hd()
    assert meta.voice_muted == true
    assert fresh.channel_pid
  end

  test "E: quem entra já em chamada (join com estado de voz) nunca aparece fora da sala" do
    a = insert_user()
    viewer = Observer.start()

    open(a, %{"voice" => %{"voice_channel_id" => @room}})
    Observer.await(viewer, room_is?([a.id]))

    snaps = Observer.snapshots(viewer)

    assert Enum.all?(snaps, fn v -> not Map.has_key?(v, a.id) or v[a.id].voice == @room end),
           "apareceu online sem voz antes de aparecer na sala: #{inspect(snaps)}"
  end

  test "E: quem reconecta mantém a hora em que entrou na sala (o tempo da sala não zera)" do
    viewer = Observer.start()
    now = System.system_time(:second)
    entered = now - 3 * 60 * 60

    joined_at = fn user, sent ->
      open(user, %{"voice" => %{"voice_channel_id" => @room, "voice_joined_at" => sent}})
      Observer.await(viewer, fn v -> v[user.id] && v[user.id].voice == @room end)
      hd(Presence.get_by_key(@topic, user.id).metas).voice_joined_at
    end

    assert joined_at.(insert_user(), entered) == entered

    # Mudar mute na mesma sala mantém a hora, mesmo sem mandá-la.
    b = insert_user()
    sb = open(b, %{"voice" => %{"voice_channel_id" => @room, "voice_joined_at" => entered}})
    voice(sb, @room, %{"is_muted" => true})
    Observer.await(viewer, fn v -> v[b.id] && v[b.id].voice == @room end)
    assert hd(Presence.get_by_key(@topic, b.id).metas).voice_joined_at == entered

    # Hora no futuro, velha demais ou que não é número: vale "agora".
    for bad <- [now + 3600, now - 30 * 24 * 60 * 60, "ontem"] do
      assert joined_at.(insert_user(), bad) >= now
    end
  end

  test "E: o estado de voz do join é validado (id que não é texto vira 'fora da sala')" do
    a = insert_user()
    viewer = Observer.start()

    open(a, %{"voice" => %{"voice_channel_id" => %{"x" => 1}}})
    view = Observer.await(viewer, fn v -> Map.has_key?(v, a.id) end)

    assert view[a.id].voice == nil
  end

  # ---------------------------------------------------------------------------
  # Várias conexões da mesma pessoa e status
  # ---------------------------------------------------------------------------

  test "usuário com outra aba já rastreada: a aba que entra na chamada publica a sala" do
    a = insert_user()
    viewer = Observer.start()

    _tab1 = open(a)
    tab2 = open(a)
    voice(tab2, @room)

    view = Observer.await(viewer, room_is?([a.id]))
    assert view[a.id].connections == 2
  end

  test "quem fica invisível e depois entra na chamada continua aparecendo na sala" do
    a = insert_user()
    viewer = Observer.start()

    tab = open(a)
    push_ok(tab, "update_status", %{"status" => "invisible"})
    voice(tab, @room)

    Observer.await(viewer, room_is?([a.id]))
  end

  test "quem entra invisível e depois entra na chamada aparece na sala" do
    a = insert_user(%{status: "invisible"})
    viewer = Observer.start()

    tab = open(a)
    voice(tab, @room)

    Observer.await(viewer, room_is?([a.id]))
  end

  # ---------------------------------------------------------------------------
  # F. Vários observadores recebem o mesmo
  # ---------------------------------------------------------------------------

  test "F: vários observadores fora da sala recebem as mesmas atualizações" do
    [a, b, c, d] = for _ <- 1..4, do: insert_user()
    for u <- [a, b, c], do: join_voice(u)

    viewers = for _ <- 1..5, do: Observer.start()
    for v <- viewers, do: Observer.await(v, room_is?([a.id, b.id, c.id]))

    sd = join_voice(d)
    for v <- viewers, do: Observer.await(v, room_is?([a.id, b.id, c.id, d.id]))

    voice(sd, nil)
    for v <- viewers, do: Observer.await(v, room_is?([a.id, b.id, c.id]))

    for v <- viewers, do: assert_never_missing(Observer.snapshots(v), [a.id, b.id, c.id])

    finals = for v <- viewers, do: v |> Observer.current() |> in_room() |> Enum.sort()
    assert finals |> Enum.uniq() |> length() == 1
  end

  test "salas diferentes não se misturam para o observador" do
    [a, b] = for _ <- 1..2, do: insert_user()
    join_voice(a, @room)
    join_voice(b, @other_room)

    viewer = Observer.start()
    view = Observer.await(viewer, fn v -> in_room(v, @room) != [] and in_room(v, @other_room) != [] end)

    assert in_room(view, @room) == [a.id]
    assert in_room(view, @other_room) == [b.id]
  end

  test "o estado de voz (mute etc.) é limpo ao sair da sala" do
    a = insert_user()
    sa = open(a)
    voice(sa, @room, %{"is_muted" => true})
    voice(sa, nil)

    meta = Presence.get_by_key(@topic, a.id).metas |> hd()
    assert meta.voice_channel_id == nil
    assert meta.voice_muted == false
  end
end
