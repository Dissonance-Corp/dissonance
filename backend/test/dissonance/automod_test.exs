defmodule Dissonance.AutoModTest do
  use Dissonance.DataCase, async: false

  alias Dissonance.Accounts.User
  alias Dissonance.{AutoMod, Channels, Messaging, Servers}
  alias Dissonance.AutoMod.Flag

  # Stands in for Claude: flags anything with "matar", refuses anything with "recusa".
  defmodule FakeClassifier do
    def classify(%{content: content}, context) do
      send(self(), {:classified, content, context})

      cond do
        content =~ "recusa" -> {:ok, :refused}
        content =~ "matar" -> {:ok, %{flag: true, categories: ["threat"], severity: "high", reason: "Ameaça de morte."}}
        true -> {:ok, %{flag: false, categories: [], severity: "low", reason: ""}}
      end
    end
  end

  setup do
    previous = Application.get_env(:dissonance, :automod)
    Application.put_env(:dissonance, :automod, api_key: "test", module: FakeClassifier)
    on_exit(fn -> Application.put_env(:dissonance, :automod, previous) end)

    ana = insert_user("Ana")
    bruno = insert_user("Bruno")
    {:ok, server} = Servers.create_server(ana, %{name: "Gaming Night"})
    {:ok, _} = Servers.add_member(server, bruno)
    channel = hd(Channels.list_channels(server))
    {:ok, server} = AutoMod.update_settings(server, %{automod_enabled: true, automod_words: ["noob lixo"]})
    %{ana: ana, bruno: bruno, server: server, channel: channel}
  end

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "automod_#{n}@example.com", google_sub: "automod_#{n}", display_name: name})
    |> Repo.insert!()
  end

  # Posts without the background check (tests run it in place).
  defp post(channel, author, content) do
    {:ok, msg} =
      %Messaging.Message{}
      |> Messaging.Message.changeset(%{content: content, channel_id: channel.id, author_id: author.id})
      |> Repo.insert()

    msg
  end

  test "a banned word is flagged by the rules, without asking Claude", %{bruno: bruno, channel: channel, server: server} do
    msg = post(channel, bruno, "que NOOB LIXO")
    assert {:ok, %Flag{source: "rules", categories: ["words"], severity: "medium"}} = AutoMod.check_message(msg.id)
    refute_received {:classified, _, _}
    assert AutoMod.open_count(server.id) == 1
  end

  test "a suspect message goes to Claude with the messages before it", %{ana: ana, bruno: bruno, channel: channel} do
    post(channel, ana, "você roubou meu kill")
    msg = post(channel, bruno, "vou te matar na saída")
    assert {:ok, %Flag{source: "ai", categories: ["threat"], severity: "high", reason: "Ameaça de morte."} = flag} =
             AutoMod.check_message(msg.id)

    assert_received {:classified, "vou te matar na saída", [%{author: "Ana", content: "você roubou meu kill"}]}
    assert [%{"author" => "Ana"}] = flag.context
  end

  test "what Claude finds fine, or won't judge", %{bruno: bruno, channel: channel} do
    ok = post(channel, bruno, "seu idiota kkk")
    assert :ok = AutoMod.check_message(ok.id)

    refused = post(channel, bruno, "idiota recusa")
    assert {:ok, %Flag{categories: ["unclassified"], severity: "medium"}} = AutoMod.check_message(refused.id)
  end

  test "harmless messages are not sent anywhere", %{bruno: bruno, channel: channel} do
    msg = post(channel, bruno, "bora jogar uma ranked?")
    assert :ok = AutoMod.check_message(msg.id)
    refute_received {:classified, _, _}
  end

  test "nothing when it is off, nor for the owner", %{ana: ana, bruno: bruno, channel: channel, server: server} do
    owners = post(channel, ana, "noob lixo")
    assert :ok = AutoMod.check_message(owners.id)

    {:ok, _} = AutoMod.update_settings(server, %{automod_enabled: false})
    msg = post(channel, bruno, "noob lixo")
    assert :ok = AutoMod.check_message(msg.id)
  end

  test "one flag per message, and a moderator's decision closes it", %{ana: ana, bruno: bruno, channel: channel, server: server} do
    msg = post(channel, bruno, "noob lixo")
    {:ok, flag} = AutoMod.check_message(msg.id)
    assert :ok = AutoMod.check_message(msg.id)

    assert {:ok, %Flag{status: "actioned", action: "delete"}} = AutoMod.resolve(flag, "delete", ana.id)
    assert Repo.get(Messaging.Message, msg.id).deleted
    assert AutoMod.open_count(server.id) == 0
    assert {:error, :already_reviewed} = AutoMod.resolve(Repo.get(Flag, flag.id), "dismiss", ana.id)
    assert [%Flag{id: id}] = AutoMod.list_flags(server.id, "closed")
    assert id == flag.id
  end
end
