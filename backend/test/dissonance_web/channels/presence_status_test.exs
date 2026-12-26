defmodule DissonanceWeb.PresenceStatusTest do
  @moduledoc """
  Status e presença: preferência manual (persistida), inatividade (por conexão, nunca
  persistida) e conexão (Presence). Cada teste é um dos cenários pedidos.
  """
  use ExUnit.Case, async: false

  import Phoenix.ChannelTest
  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.PresenceStatus
  alias Dissonance.Repo
  alias DissonanceWeb.Presence
  alias DissonanceWeb.UserSocket

  @endpoint DissonanceWeb.Endpoint
  @topic "presence:global"

  setup do
    :ok = Ecto.Adapters.SQL.Sandbox.checkout(Repo)
    Ecto.Adapters.SQL.Sandbox.mode(Repo, {:shared, self()})
    :ok
  end

  defp insert_user(overrides \\ %{}) do
    attrs =
      %{
        email: "user_#{System.unique_integer([:positive])}@example.com",
        google_sub: "sub_#{System.unique_integer([:positive])}",
        display_name: "User #{System.unique_integer([:positive])}"
      }
      |> Map.merge(overrides)

    %User{} |> User.changeset(attrs) |> Repo.insert!()
  end

  # Opens a connection the way a client does. Returns `{socket, join_reply}`.
  defp open(user, payload \\ %{}) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    {:ok, socket} = connect(UserSocket, %{"token" => token})
    {:ok, reply, socket} = subscribe_and_join(socket, @topic, payload)
    assert_push "presence_state", %{}
    {socket, reply}
  end

  defp metas(user) do
    case Presence.get_by_key(@topic, user.id) do
      %{metas: metas} -> metas
      _ -> []
    end
  end
  defp shown(user), do: user |> metas() |> Enum.map(& &1.status) |> Enum.uniq()
  defp stored(user), do: Repo.get!(User, user.id).status

  # Waits for the channel process to have handled everything sent to it so far.
  defp sync(socket), do: :sys.get_state(socket.channel_pid)

  # The status `user_id` shows in the next presence diff carrying `wanted`, or :nothing within
  # 2 s. Earlier diffs are skipped: the join's own "online" is broadcast in the background
  # and can reach an observer that subscribed just after it (seen once in CI).
  defp await_status(user_id, wanted, deadline \\ System.monotonic_time(:millisecond) + 2_000) do
    left = max(deadline - System.monotonic_time(:millisecond), 0)

    receive do
      %Phoenix.Socket.Broadcast{event: "presence_diff", payload: %{joins: %{^user_id => %{metas: metas}}}} ->
        case metas |> hd() |> Map.get(:status) do
          ^wanted -> wanted
          _ -> await_status(user_id, wanted, deadline)
        end

      %Phoenix.Socket.Broadcast{} ->
        await_status(user_id, wanted, deadline)
    after
      left -> :nothing
    end
  end

  defp push_ok(socket, event, payload) do
    ref = push(socket, event, payload)
    assert_reply ref, :ok
  end

  describe "1. usuário novo" do
    test "nasce disponível: guardado como online e mostrado como online" do
      user = insert_user()
      assert stored(user) == "online"

      {_socket, reply} = open(user)

      assert reply == %{status: "online"}
      assert shown(user) == ["online"]
    end

    test "quem ficou com o antigo default \"offline\" também entra como disponível" do
      user = insert_user()
      # Linha antiga, de antes da migração: o default da coluna era "offline".
      Ecto.Adapters.SQL.query!(Repo, "UPDATE users SET status = 'offline' WHERE id = $1", [
        Ecto.UUID.dump!(user.id)
      ])

      {_socket, reply} = open(user)

      assert reply == %{status: "online"}
      assert shown(user) == ["online"]
    end
  end

  describe "2/3/10. a preferência manual persiste" do
    test "ocupado: fecha, volta e continua ocupado" do
      user = insert_user()
      {socket, _} = open(user)
      push_ok(socket, "update_status", %{"status" => "dnd"})
      assert stored(user) == "dnd"
      assert shown(user) == ["dnd"]

      Process.unlink(socket.channel_pid)
      close(socket)
      assert metas(user) == []

      {_socket, reply} = open(user)
      assert reply == %{status: "dnd"}
      assert shown(user) == ["dnd"]
    end

    test "invisível: atualizar a página (nova conexão) continua invisível e fica fora da lista" do
      user = insert_user()
      {socket, _} = open(user)
      push_ok(socket, "update_status", %{"status" => "invisible"})
      assert metas(user) == []

      Process.unlink(socket.channel_pid)
      close(socket)
      {_socket, reply} = open(user)

      assert reply == %{status: "invisible"}
      assert metas(user) == []
      assert stored(user) == "invisible"
    end

    test "o cliente não decide o estado inicial: o join não aceita status" do
      user = insert_user(%{status: "dnd"})
      {_socket, reply} = open(user, %{"status" => "invisible"})

      assert reply == %{status: "dnd"}
      assert shown(user) == ["dnd"]
    end

    test "status inválido é recusado e nada muda" do
      user = insert_user()
      {socket, _} = open(user)

      ref = push(socket, "update_status", %{"status" => "banana"})
      assert_reply ref, :error, %{reason: "invalid_status"}
      assert stored(user) == "online"
      assert shown(user) == ["online"]
    end
  end

  describe "4/5. inatividade quando disponível" do
    test "fica ausente sozinho e volta a disponível" do
      user = insert_user()
      {socket, _} = open(user)

      push_ok(socket, "set_idle", %{"idle" => true})
      assert shown(user) == ["away"]
      # É temporário: o que está salvo continua sendo a escolha do usuário.
      assert stored(user) == "online"

      push_ok(socket, "set_idle", %{"idle" => false})
      assert shown(user) == ["online"]
      assert stored(user) == "online"
    end

    test "entrar já inativo (reconexão durante a ausência) entra como ausente" do
      user = insert_user()
      {_socket, reply} = open(user, %{"idle" => true})

      assert reply == %{status: "online"}
      assert shown(user) == ["away"]
    end

    test "o mesmo estado repetido não gera atualização para os outros" do
      user = insert_user()
      {socket, _} = open(user)
      push_ok(socket, "set_idle", %{"idle" => true})

      :ok = Phoenix.PubSub.subscribe(Dissonance.PubSub, @topic)
      # Diffs of the earlier steps may still be on their way: let them arrive, then start clean.
      flush_diffs()
      push_ok(socket, "set_idle", %{"idle" => true})
      sync(socket)

      refute_receive %Phoenix.Socket.Broadcast{event: "presence_diff"}, 100
    end
  end

  describe "6/7/8. a atividade nunca sobrescreve uma escolha manual" do
    for {pref, label} <- [{"dnd", "ocupado"}, {"invisible", "invisível"}, {"away", "ausente"}] do
      test "#{label}: inatividade e volta não mudam nada" do
        user = insert_user()
        {socket, _} = open(user)
        push_ok(socket, "update_status", %{"status" => unquote(pref)})
        before_idle = shown(user)

        push_ok(socket, "set_idle", %{"idle" => true})
        assert shown(user) == before_idle
        assert stored(user) == unquote(pref)

        push_ok(socket, "set_idle", %{"idle" => false})
        assert shown(user) == before_idle
        assert stored(user) == unquote(pref)
      end
    end

    test "ausente manual continua ausente ao mexer o mouse" do
      user = insert_user()
      {socket, _} = open(user)
      push_ok(socket, "update_status", %{"status" => "away"})
      push_ok(socket, "set_idle", %{"idle" => false})

      assert shown(user) == ["away"]
    end

    test "escolher disponível enquanto ausente automático volta a disponível e continua monitorado" do
      user = insert_user()
      {socket, _} = open(user)
      push_ok(socket, "set_idle", %{"idle" => true})
      assert shown(user) == ["away"]

      push_ok(socket, "update_status", %{"status" => "online"})
      # Continua inativo no computador: a escolha é "disponível", e o detector vale de novo.
      assert shown(user) == ["away"]

      push_ok(socket, "set_idle", %{"idle" => false})
      assert shown(user) == ["online"]
    end
  end

  describe "9. conexão perdida" do
    test "ao cair a conexão a pessoa fica offline para os outros" do
      user = insert_user()
      {socket, _} = open(user)
      assert shown(user) == ["online"]

      Process.unlink(socket.channel_pid)
      close(socket)

      assert metas(user) == []
      assert PresenceStatus.shared(user.id) == "offline"
      # A preferência não é tocada por cair a conexão.
      assert stored(user) == "online"
    end
  end

  describe "11. duas sessões do mesmo usuário" do
    test "a escolha numa sessão chega na outra e as duas mostram o mesmo" do
      user = insert_user()
      {tab1, _} = open(user)
      {tab2, _} = open(user)

      push_ok(tab1, "update_status", %{"status" => "dnd"})
      assert_push "status_preference", %{status: "dnd"}, 2_000
      sync(tab2)

      assert shown(user) == ["dnd"]
      assert length(metas(user)) == 2
    end

    test "só vira ausente quando TODAS as sessões estão inativas" do
      user = insert_user()
      {tab1, _} = open(user)
      {tab2, _} = open(user)

      push_ok(tab1, "set_idle", %{"idle" => true})
      sync(tab2)
      assert shown(user) == ["online"]

      push_ok(tab2, "set_idle", %{"idle" => true})
      sync(tab1)
      assert shown(user) == ["away"]

      # Voltar a usar qualquer uma devolve as duas a disponível.
      push_ok(tab1, "set_idle", %{"idle" => false})
      sync(tab2)
      assert shown(user) == ["online"]
    end

    test "fechar a única sessão ativa deixa o usuário ausente (as outras estão inativas)" do
      user = insert_user()
      {idle_tab, _} = open(user)
      {active_tab, _} = open(user)
      push_ok(idle_tab, "set_idle", %{"idle" => true})
      assert shown(user) == ["online"]

      Process.unlink(active_tab.channel_pid)
      close(active_tab)
      sync(idle_tab)

      assert shown(user) == ["away"]
    end

    test "uma sessão nova e ativa tira as outras de ausente" do
      user = insert_user()
      {tab1, _} = open(user)
      push_ok(tab1, "set_idle", %{"idle" => true})
      assert shown(user) == ["away"]

      {_tab2, _} = open(user)
      sync(tab1)

      assert shown(user) == ["online"]
    end
  end

  describe "12. vários observadores" do
    test "todos recebem a mesma atualização em tempo real" do
      user = insert_user()
      {socket, _} = open(user)

      observers =
        for _ <- 1..3 do
          parent = self()

          spawn_link(fn ->
            :ok = Phoenix.PubSub.subscribe(Dissonance.PubSub, @topic)
            send(parent, {:ready, self()})
            send(parent, {:saw, self(), await_status(user.id, "dnd")})
          end)
        end

      for pid <- observers, do: assert_receive({:ready, ^pid})

      push_ok(socket, "update_status", %{"status" => "dnd"})

      seen = for pid <- observers, do: (assert_receive({:saw, ^pid, status}, 3_000); status)
      assert seen == ["dnd", "dnd", "dnd"]
    end

    test "o status mostrado em amigos/DMs vem da presença, não da preferência guardada" do
      user = insert_user()
      {socket, _} = open(user)

      push_ok(socket, "update_status", %{"status" => "invisible"})
      assert stored(user) == "invisible"
      # Quem está invisível aparece offline para os outros, nunca "invisible".
      assert PresenceStatus.shared(user.id) == "offline"

      push_ok(socket, "update_status", %{"status" => "dnd"})
      assert PresenceStatus.shared(user.id) == "dnd"
    end
  end

  describe "regras puras (PresenceStatus)" do
    test "effective/2" do
      assert PresenceStatus.effective("online", [true]) == "away"
      assert PresenceStatus.effective("online", [true, false]) == "online"
      assert PresenceStatus.effective("online", []) == "online"
      assert PresenceStatus.effective("dnd", [true]) == "dnd"
      assert PresenceStatus.effective("invisible", [true]) == "invisible"
      assert PresenceStatus.effective("away", [false]) == "away"
    end

    test "normalize/1 e preference/1" do
      assert PresenceStatus.normalize("offline") == "invisible"
      assert PresenceStatus.normalize("dnd") == "dnd"
      assert PresenceStatus.normalize("idle") == nil
      assert PresenceStatus.preference(%{status: "offline"}) == "online"
      assert PresenceStatus.preference(%{status: "dnd"}) == "dnd"
    end
  end

  defp flush_diffs do
    receive do
      %Phoenix.Socket.Broadcast{} -> flush_diffs()
    after
      300 -> :ok
    end
  end
end
