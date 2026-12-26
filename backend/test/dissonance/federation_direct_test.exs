defmodule Dissonance.FederationDirectTest.Peer do
  @moduledoc """
  The other instance, on 127.0.0.1. Each route answers what the test put in
  `:persistent_term` and tells the test what it was asked.
  """
  use Plug.Router

  plug Plug.Parsers, parsers: [:json], json_decoder: Jason
  plug :match
  plug :dispatch

  get("/api/federation/instance", do: answer(conn, :card, 200))
  post("/api/federation/v1/dm", do: scripted(conn, :open))
  get("/api/federation/v1/e2ee/devices", do: devices(conn))
  post("/api/federation/v1/e2ee/key-packages", do: scripted(conn, :key_packages))
  post("/api/federation/v1/dm/:id/events", do: scripted(conn, :append))
  get("/api/federation/v1/dm/:id/events", do: scripted(conn, :events))
  post("/api/federation/v1/dm/:id/messages/:message_id", do: scripted(conn, :message))
  post("/api/federation/v1/dm/:id/files", do: scripted(conn, :files))
  post("/api/federation/v1/dm/:id/group", do: scripted(conn, :group))
  post("/api/federation/v1/dm/:id/typing", do: scripted(conn, :typing))
  post("/api/federation/v1/dm/:id/call", do: scripted(conn, :call))
  get("/api/federation/v1/dm/:id/call", do: scripted(conn, :current_call))
  post("/api/federation/v1/dm/:id/call-state", do: scripted(conn, :call_state))
  get("/api/federation/v1/dm/:id/uploads/:upload_id", do: bytes(conn, :upload))
  get("/api/federation/v1/dm/:id/messages/:message_id/files/:index", do: bytes(conn, :file))

  # Devices: per person when the test put a list for them, else the scripted answer.
  defp devices(conn) do
    by_user = :persistent_term.get({__MODULE__, :devices_by_user}, %{})

    case by_user[conn.query_params["user"]] do
      nil ->
        scripted(conn, :devices)

      %{} = answer ->
        send(:persistent_term.get({__MODULE__, :test}), {:peer, :devices, conn.query_string, nil})

        conn
        |> put_resp_content_type("application/json")
        |> send_resp(200, Jason.encode!(answer))

      list ->
        send(:persistent_term.get({__MODULE__, :test}), {:peer, :devices, conn.query_string, nil})

        conn
        |> put_resp_content_type("application/json")
        |> send_resp(200, Jason.encode!(%{devices: list, accountKey: nil}))
    end
  end

  # A sealed file: the bytes the test put there, or 404.
  defp bytes(conn, name) do
    send(:persistent_term.get({__MODULE__, :test}), {:peer, name, conn.request_path, nil})

    case :persistent_term.get({__MODULE__, :bytes}, nil) do
      nil -> send_resp(conn, 404, "")
      bytes -> conn |> put_resp_content_type("application/octet-stream") |> send_resp(200, bytes)
    end
  end

  defp scripted(conn, name) do
    send(
      :persistent_term.get({__MODULE__, :test}),
      {:peer, name, conn.query_string, conn.body_params}
    )

    {status, body} = :persistent_term.get({__MODULE__, name}, {404, %{error: :not_found}})
    conn |> put_resp_content_type("application/json") |> send_resp(status, Jason.encode!(body))
  end

  defp answer(conn, name, status) do
    conn
    |> put_resp_content_type("application/json")
    |> send_resp(status, Jason.encode!(:persistent_term.get({__MODULE__, name})))
  end
end

defmodule Dissonance.FederationDirectTest do
  @moduledoc """
  Direct messages across instances (docs/federation.md section 9). This instance is `a.test`;
  `FederationDirectTest.Peer` is the other one. Each test takes one side: the hub (a
  conversation hosted here with someone of the peer) or the follower (one hosted there,
  mirrored here). What the peer delivers is handed to the inbox handlers directly.
  """
  use DissonanceWeb.ConnCase, async: false

  import Ecto.Query

  alias Dissonance.{Accounts, DirectMessaging, E2ee, Federation}
  alias Dissonance.Accounts.User
  alias Dissonance.DirectMessaging.{Conversation, ConversationMember, DirectMessage}
  alias Dissonance.E2ee.{Conversations, Device, Event, Welcome}

  alias Dissonance.Federation.{
    Cards,
    DeviceLists,
    Direct,
    DirectCalls,
    DirectFiles,
    DirectGroups,
    GroupAdds,
    Keys,
    Outbox,
    Peers
  }

  alias Dissonance.Friendships.Friendship
  alias Dissonance.FederationDirectTest.Peer

  setup do
    before = Application.get_env(:dissonance, Federation)

    Application.put_env(:dissonance, Federation,
      mode: :allowlist,
      domain: "a.test",
      insecure_http: true
    )

    on_exit(fn -> Application.put_env(:dissonance, Federation, before) end)

    {:ok, pid} =
      start_supervised({Bandit, plug: Peer, scheme: :http, ip: {127, 0, 0, 1}, port: 0})

    {:ok, {_ip, port}} = ThousandIsland.listener_info(pid)
    domain = "127.0.0.1:#{port}"
    {public, _} = :crypto.generate_key(:eddsa, :ed25519)

    :persistent_term.put({Peer, :card}, %{
      protocol: "dissonance-federation",
      versions: [1],
      domain: domain,
      keys: [%{id: Keys.key_id(public), publicKey: Base.url_encode64(public, padding: false)}]
    })

    :persistent_term.put({Peer, :test}, self())

    for name <- [
          :open,
          :devices,
          :devices_by_user,
          :key_packages,
          :append,
          :events,
          :message,
          :files,
          :bytes,
          :group,
          :typing,
          :call,
          :current_call,
          :call_state
        ],
        do: :persistent_term.erase({Peer, name})

    {:ok, _} = Peers.add(domain, nil, nil)
    ana = local("ana")

    {:ok, bruno} =
      Cards.upsert(domain, %{"id" => bruno_id(), "username" => "bruno", "displayName" => "Bruno"})

    friends!(ana, bruno)
    %{domain: domain, ana: ana, bruno: bruno}
  end

  defp bruno_id, do: "6f1c0d7e-8a52-4a8e-9d6f-0e3b3c2f1a10"
  defp bruno_device, do: "1d4e2c6a-7b8f-4c0d-9e1a-2b3c4d5e6f70"

  defp local(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "#{name}_#{n}@example.com",
      google_sub: "#{name}_#{n}",
      display_name: name
    })
    |> Ecto.Changeset.put_change(:username, "#{name}#{n}")
    |> Repo.insert!()
  end

  defp friends!(a, b),
    do: Repo.insert!(%Friendship{requester_id: a.id, addressee_id: b.id, status: "accepted"})

  defp device!(user) do
    {:ok, {_token, session}} = Accounts.create_session(user)

    {:ok, device} =
      E2ee.register_device(user, session.id, :crypto.strong_rand_bytes(32), Ecto.UUID.generate())

    device
  end

  @uploads Path.expand("priv/static/uploads")

  defp upload!(bytes) do
    id = Ecto.UUID.generate()
    File.mkdir_p!(@uploads)
    File.write!(Path.join(@uploads, id <> ".bin"), bytes)
    on_exit(fn -> File.rm(Path.join(@uploads, id <> ".bin")) end)
    id
  end

  defp stored(url), do: File.read!(Path.join(@uploads, Path.basename(url)))

  defp with_files(event, sizes),
    do: put_in(event, ["message", "files"], Enum.map(sizes, &%{"size" => &1}))

  defp enabled_here!(ctx) do
    c = open_here!(ctx)
    bruno_devices()
    Direct.refresh_devices(c.id)
    mine = device!(ctx.ana)

    {:ok, _} =
      Conversations.enable(c.id, mine, %{
        generation: 0,
        epoch: 1,
        group_info: "gi",
        welcome: "w",
        devices: [mine.id, bruno_device()]
      })

    c
  end

  defp celia_id, do: "7a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d"

  defp celia_ref,
    do: %{
      "domain" => "c.test",
      "id" => celia_id(),
      "username" => "celia",
      "displayName" => "Célia"
    }

  # c.test, celia's home: a key this instance remembers for it.
  defp celia_home! do
    {public, private} = :crypto.generate_key(:eddsa, :ed25519)
    key = %{"id" => Keys.key_id(public), "publicKey" => Base.url_encode64(public, padding: false)}

    Repo.insert!(%Dissonance.Federation.Peer{domain: "c.test", status: "seen", keys: [key]},
      on_conflict: {:replace, [:keys]},
      conflict_target: :domain
    )

    %{public: public, private: private}
  end

  defp home_opts(home, now \\ System.os_time(:second)) do
    [
      domain: "c.test",
      now: now,
      signer:
        {Keys.key_id(home.public), &:crypto.sign(:eddsa, :none, &1, [home.private, :ed25519])}
    ]
  end

  defp celia_list(home, devices, account_key),
    do: DeviceLists.sign(celia_id(), devices, account_key, home_opts(home))

  defp bruno_ref(ctx),
    do: %{
      "domain" => ctx.domain,
      "id" => bruno_id(),
      "username" => "bruno",
      "displayName" => "Bruno"
    }

  defp message!(c, author),
    do: Repo.insert!(%DirectMessage{conversation_id: c.id, author_id: author.id, encrypted: true})

  defp script(name, status, body), do: :persistent_term.put({Peer, name}, {status, body})

  defp b64(bytes), do: Base.encode64(bytes)

  defp bruno_devices do
    script(:devices, 200, %{
      devices: [%{device: bruno_device(), signatureKey: b64(<<7::256>>), accountSignature: nil}],
      accountKey: b64(<<9::256>>)
    })
  end

  defp open_here!(ctx) do
    script(:open, 201, %{conversation: "x"})
    {:ok, c} = DirectMessaging.open_conversation(ctx.ana.id, ctx.bruno.id)
    c
  end

  # A conversation of the peer's, mirrored here.
  defp mirror!(ctx) do
    id = Ecto.UUID.generate()
    from = %{"id" => bruno_id(), "username" => "bruno", "displayName" => "Bruno"}

    assert {:ok, ^id} =
             Direct.handle_open(ctx.domain, %{
               "conversation" => id,
               "from" => from,
               "to" => ctx.ana.id
             })

    Repo.get!(Conversation, id)
  end

  defp state(seq, epoch, generation \\ 0) do
    %{
      "protocol" => "mls1",
      "generation" => generation,
      "epoch" => epoch,
      "seq" => seq,
      "groupInfo" => b64("gi#{seq}")
    }
  end

  defp wire_message(seq, message_id, opts \\ []) do
    %{
      "seq" => seq,
      "generation" => 0,
      "kind" => "message",
      "epoch" => 1,
      "data" => b64("ciphertext #{seq}"),
      "sender" => Keyword.get(opts, :sender, %{"domain" => "peer", "id" => bruno_id()}),
      "senderDevice" => bruno_device(),
      "messageId" => message_id,
      "message" => %{
        "id" => message_id,
        "replyToId" => nil,
        "insertedAt" => "2026-11-18T10:00:00Z"
      }
    }
  end

  describe "the hub: hosted here" do
    test "a friend of another instance gets a conversation hosted here, mirrored there at once",
         ctx do
      c = open_here!(ctx)
      assert_received {:peer, :open, _, %{"conversation" => id, "to" => to, "from" => from}}
      assert {id, to, from["id"]} == {c.id, bruno_id(), ctx.ana.id}
      assert Repo.get!(Conversation, c.id).hub_domain == nil

      # Never in the clear, and the apps are told so; bruno is named as the conversation does.
      assert {:error, :encrypted} =
               DirectMessaging.create_message(c.id, ctx.ana, %{content: "oi"})

      view =
        DirectMessaging.conversation_view(
          DirectMessaging.get_conversation_by_id(c.id),
          ctx.ana.id
        )

      assert view.e2eeRequired

      assert Enum.find(view.members, &(&1.id == ctx.bruno.id)).person ==
               bruno_id() <> "@" <> ctx.domain

      assert Enum.find(view.members, &(&1.id == ctx.ana.id)).person == ctx.ana.id
    end

    test "nothing is created when their instance does not answer", ctx do
      script(:open, 500, %{error: :boom})
      assert {:error, :remote} = DirectMessaging.open_conversation(ctx.ana.id, ctx.bruno.id)
      refute DirectMessaging.direct_between(ctx.ana.id, ctx.bruno.id)
    end

    test "their devices are mirrored from their home, named as the conversation does", ctx do
      c = open_here!(ctx)
      bruno_devices()
      Direct.refresh_devices(c.id)

      assert [%Device{id: id, session_id: nil}] =
               E2ee.conversation_devices(c.id) |> Enum.filter(&(&1.user_id == ctx.bruno.id))

      assert id == bruno_device()

      naming = Direct.naming(c.id)
      devices = E2ee.conversation_devices(c.id)
      keys = E2ee.account_keys_of(devices)

      view =
        devices
        |> Enum.map(&Direct.device_view(&1, keys, naming))
        |> Enum.find(&(&1.device == bruno_device()))

      assert {view.user, view.domain, view.accountKey} ==
               {bruno_id(), ctx.domain, b64(<<9::256>>)}

      # A device their home no longer lists goes.
      script(:devices, 200, %{devices: [], accountKey: nil})
      Direct.refresh_devices(c.id, true)
      assert E2ee.conversation_devices(c.id) |> Enum.filter(&(&1.user_id == ctx.bruno.id)) == []
    end

    test "turning encryption on sends the state, then the welcome for their device, to their instance",
         ctx do
      c = open_here!(ctx)
      bruno_devices()
      Direct.refresh_devices(c.id)
      mine = device!(ctx.ana)

      {:ok, %{conversation: conversation, welcomes: welcomes}} =
        Conversations.enable(c.id, mine, %{
          generation: 0,
          epoch: 1,
          group_info: "gi",
          welcome: "w",
          devices: [mine.id, bruno_device()]
        })

      Direct.after_enable(conversation, welcomes)

      # In the order they are delivered.
      assert [%{kind: "dm.state"}, %{kind: "dm.welcome", body: welcome}] =
               Enum.sort_by(Outbox.list(), & &1.inserted_at, DateTime)

      assert {welcome["device"], welcome["welcome"]} == {bruno_device(), b64("w")}
    end

    test "their person sends through their instance: numbered here, and delivered back", ctx do
      c = open_here!(ctx)
      bruno_devices()
      Direct.refresh_devices(c.id)
      mine = device!(ctx.ana)

      {:ok, _} =
        Conversations.enable(c.id, mine, %{
          generation: 0,
          epoch: 1,
          group_info: "gi",
          welcome: "w",
          devices: [mine.id, bruno_device()]
        })

      body = %{
        "as" => bruno_id(),
        "device" => bruno_device(),
        "kind" => "message",
        "generation" => 0,
        "epoch" => 1,
        "data" => b64("hi")
      }

      # The apps with the conversation open hear it live, with its sender named as the
      # conversation does (what they compare with what MLS proves).
      DissonanceWeb.Endpoint.subscribe("dm:#{c.id}")
      assert {:ok, %{event: event, state: state}} = Direct.append_for(ctx.domain, c.id, body)

      assert_receive %Phoenix.Socket.Broadcast{
        event: "e2ee_event",
        payload: %{senderPerson: sender}
      }

      assert sender == bruno_id() <> "@" <> ctx.domain

      assert {event["seq"], event["sender"], state.seq} ==
               {1, %{"domain" => ctx.domain, "id" => bruno_id()}, 1}

      assert Repo.get!(DirectMessage, event["messageId"]).author_id == ctx.bruno.id

      assert [%{kind: "dm.event", body: %{"event" => %{"seq" => 1}}}] = Outbox.list()

      # Not as someone else, not from a device that is not theirs, not in another epoch.
      assert {:error, :not_found} =
               Direct.append_for(ctx.domain, c.id, %{body | "as" => Ecto.UUID.generate()})

      assert {:error, {:wrong_epoch, _}} =
               Direct.append_for(ctx.domain, c.id, %{body | "epoch" => 0})

      # A commit (a device joining or leaving) has the mirrored device lists read again.
      assert Repo.get!(User, ctx.bruno.id).home_devices_at

      commit =
        %{body | "kind" => "commit", "data" => b64("c")} |> Map.put("groupInfo", b64("gi2"))

      assert {:ok, _} = Direct.append_for(ctx.domain, c.id, commit)
      refute Repo.get!(User, ctx.bruno.id).home_devices_at

      # A follower that found a gap reads the sequence.
      assert {:ok, %{events: [%{"seq" => 1}, %{"seq" => 2}]}} =
               Direct.events_for(ctx.domain, c.id, 0)

      assert {:error, :not_found} = Direct.events_for("elsewhere.test", c.id, 0)
    end

    test "deleting and pinning here reach their instance; their person's are decided here",
         ctx do
      c = open_here!(ctx)
      mine = message!(c, ctx.ana)
      theirs = message!(c, ctx.bruno)
      DissonanceWeb.Endpoint.subscribe("dm:#{c.id}")

      assert :ok = Direct.change_message(mine, ctx.ana, "pin")
      assert_receive %Phoenix.Socket.Broadcast{event: "message_pinned"}
      assert Repo.get!(DirectMessage, mine.id).pinned
      assert [%{kind: "dm.message", body: %{"action" => "pin", "message" => id}}] = Outbox.list()
      assert id == mine.id

      # Their person deletes their own message through their instance, which keeps it from
      # the answer: nothing is queued back to it.
      assert :ok =
               Direct.message_for(ctx.domain, c.id, theirs.id, %{
                 "as" => bruno_id(),
                 "action" => "delete"
               })

      assert_receive %Phoenix.Socket.Broadcast{event: "message_deleted", payload: %{id: deleted}}
      assert deleted == theirs.id
      assert Repo.get!(DirectMessage, theirs.id).deleted
      assert length(Outbox.list()) == 1

      # Not someone else's message, and not from an instance with no part in it.
      assert {:error, :not_author} =
               Direct.message_for(ctx.domain, c.id, mine.id, %{
                 "as" => bruno_id(),
                 "action" => "delete"
               })

      assert {:error, :not_found} =
               Direct.message_for("elsewhere.test", c.id, mine.id, %{
                 "as" => bruno_id(),
                 "action" => "pin"
               })

      refute Repo.get!(DirectMessage, mine.id).deleted
    end
  end

  describe "the follower: hosted there, mirrored here" do
    test "their person opens one with a friend here; with a stranger it is refused", ctx do
      c = mirror!(ctx)
      assert c.hub_domain == ctx.domain

      assert DirectMessaging.member?(c.id, ctx.ana.id) and
               DirectMessaging.member?(c.id, ctx.bruno.id)

      # The same again is the same conversation; another one for the same two is not.
      from = %{"id" => bruno_id(), "username" => "bruno", "displayName" => "Bruno"}

      assert {:ok, _} =
               Direct.handle_open(ctx.domain, %{
                 "conversation" => c.id,
                 "from" => from,
                 "to" => ctx.ana.id
               })

      assert {:error, {:exists, _}} =
               Direct.handle_open(ctx.domain, %{
                 "conversation" => Ecto.UUID.generate(),
                 "from" => from,
                 "to" => ctx.ana.id
               })

      stranger = local("carla")

      assert {:error, :not_friends} =
               Direct.handle_open(ctx.domain, %{
                 "conversation" => Ecto.UUID.generate(),
                 "from" => from,
                 "to" => stranger.id
               })

      # Here the hub's people are named short, and this instance's as user@domain.
      naming = Direct.naming(c.id)
      assert Direct.person(naming[ctx.bruno.id]) == bruno_id()
      assert Direct.person(naming[ctx.ana.id]) == ctx.ana.id <> "@a.test"
    end

    test "what the hub accepted is kept in order, with the same ids; a gap is fetched", ctx do
      c = mirror!(ctx)
      :ok = Direct.handle_state(ctx.domain, %{"conversation" => c.id, "state" => state(0, 1)})
      assert Conversations.state(c.id).epoch == 1

      m1 = Ecto.UUID.generate()
      sender = %{"domain" => ctx.domain, "id" => bruno_id()}

      :ok =
        Direct.handle_event(ctx.domain, %{
          "conversation" => c.id,
          "event" => wire_message(1, m1, sender: sender),
          "state" => state(1, 1)
        })

      # Twice is once.
      :ok =
        Direct.handle_event(ctx.domain, %{
          "conversation" => c.id,
          "event" => wire_message(1, m1, sender: sender),
          "state" => state(1, 1)
        })

      assert [%Event{seq: 1, message_id: ^m1, sender_id: sender_id}] =
               Repo.all(from e in Event, where: e.conversation_id == ^c.id)

      assert sender_id == ctx.bruno.id
      assert %DirectMessage{encrypted: true, author_id: author} = Repo.get!(DirectMessage, m1)
      assert author == ctx.bruno.id

      # Item 3 before item 2: the mirror asks the hub for what follows 1.
      {m2, m3} = {Ecto.UUID.generate(), Ecto.UUID.generate()}

      script(:events, 200, %{
        events: [wire_message(2, m2, sender: sender), wire_message(3, m3, sender: sender)],
        hasMore: false,
        state: state(3, 1)
      })

      :ok =
        Direct.handle_event(ctx.domain, %{
          "conversation" => c.id,
          "event" => wire_message(3, m3, sender: sender),
          "state" => state(3, 1)
        })

      assert_received {:peer, :events, "after=1", _}

      assert Repo.all(
               from e in Event, where: e.conversation_id == ^c.id, select: e.seq, order_by: e.seq
             ) == [1, 2, 3]

      assert Conversations.state(c.id).seq == 3

      # Only the conversation's hub delivers to it.
      :ok =
        Direct.handle_event("elsewhere.test", %{
          "conversation" => c.id,
          "event" => wire_message(4, Ecto.UUID.generate()),
          "state" => state(4, 1)
        })

      assert Conversations.state(c.id).seq == 3
    end

    test "a welcome for a device here waits for it", ctx do
      c = mirror!(ctx)
      :ok = Direct.handle_state(ctx.domain, %{"conversation" => c.id, "state" => state(0, 1)})
      mine = device!(ctx.ana)

      :ok =
        Direct.handle_welcome(ctx.domain, %{
          "conversation" => c.id,
          "generation" => 0,
          "seq" => 0,
          "device" => mine.id,
          "welcome" => b64("w")
        })

      assert [%Welcome{data: "w"}] = Conversations.list_welcomes(mine)
    end

    test "what an app here sends goes to the hub, and its answer is kept", ctx do
      c = mirror!(ctx)
      :ok = Direct.handle_state(ctx.domain, %{"conversation" => c.id, "state" => state(0, 1)})
      mine = device!(ctx.ana)
      m1 = Ecto.UUID.generate()

      event = wire_message(1, m1, sender: %{"domain" => "a.test", "id" => ctx.ana.id})
      script(:append, 201, %{event: %{event | "senderDevice" => mine.id}, state: state(1, 1)})

      params = %{"kind" => "message", "generation" => 0, "epoch" => 1, "data" => b64("oi")}

      assert {:ok, %{event: %Event{seq: 1, message_id: ^m1}}} =
               Direct.forward_append(c, ctx.ana, mine, "message", params)

      assert_received {:peer, :append, _, %{"as" => as, "device" => device, "kind" => "message"}}
      assert {as, device} == {ctx.ana.id, mine.id}
      assert Repo.get!(DirectMessage, m1).author_id == ctx.ana.id

      # Only uploads of this instance go with a message; only the hub starts the group.
      assert {:error, :invalid} =
               Direct.forward_append(
                 c,
                 ctx.ana,
                 mine,
                 "message",
                 Map.put(params, "attachments", ["/uploads/x.bin"])
               )

      {:ok, {token, session}} = Accounts.create_session(ctx.ana)

      {:ok, _} =
        E2ee.register_device(
          ctx.ana,
          session.id,
          :crypto.strong_rand_bytes(32),
          Ecto.UUID.generate()
        )

      assert build_conn()
             |> put_req_header("authorization", "Bearer " <> token)
             |> post("/api/dm/#{c.id}/e2ee", %{
               generation: 0,
               epoch: 1,
               groupInfo: b64("g"),
               welcome: b64("w"),
               devices: []
             })
             |> json_response(403) == %{"error" => "hub_only"}
    end
  end

  describe "the follower: deleting and pinning" do
    setup ctx do
      c = mirror!(ctx)
      :ok = Direct.handle_state(ctx.domain, %{"conversation" => c.id, "state" => state(0, 1)})
      m1 = Ecto.UUID.generate()

      :ok =
        Direct.handle_event(ctx.domain, %{
          "conversation" => c.id,
          "event" => wire_message(1, m1, sender: %{"domain" => "a.test", "id" => ctx.ana.id}),
          "state" => state(1, 1)
        })

      %{c: c, m1: m1}
    end

    test "deleting or pinning here is asked of the hub, and kept once it agreed", ctx do
      msg = Repo.get!(DirectMessage, ctx.m1)
      assert msg.author_id == ctx.ana.id

      script(:message, 403, %{error: :not_author})
      assert {:error, :not_author} = Direct.change_message(msg, ctx.ana, "delete")
      refute Repo.get!(DirectMessage, ctx.m1).deleted

      script(:message, 200, %{ok: true})
      DissonanceWeb.Endpoint.subscribe("dm:#{ctx.c.id}")
      assert :ok = Direct.change_message(msg, ctx.ana, "delete")
      assert_received {:peer, :message, _, %{"as" => as, "action" => "delete"}}
      assert as == ctx.ana.id
      assert_receive %Phoenix.Socket.Broadcast{event: "message_deleted"}

      # Its ciphertext goes here too; nothing is queued, the hub decided.
      assert Repo.get!(DirectMessage, ctx.m1).deleted
      assert [%Event{data: nil}] = Repo.all(from e in Event, where: e.message_id == ^ctx.m1)
      assert Outbox.list() == []

      script(:message, 500, %{error: :boom})
      assert {:error, :unreachable} = Direct.change_message(msg, ctx.ana, "pin")
      refute Repo.get!(DirectMessage, ctx.m1).pinned
    end

    test "what the hub did to a message is done here; an item read later comes as it is now",
         ctx do
      body = %{"conversation" => ctx.c.id, "message" => ctx.m1, "action" => "pin"}
      :ok = Direct.handle_message(ctx.domain, body)
      assert Repo.get!(DirectMessage, ctx.m1).pinned

      # Only the conversation's hub says so.
      :ok = Direct.handle_message("elsewhere.test", %{body | "action" => "unpin"})
      assert Repo.get!(DirectMessage, ctx.m1).pinned

      # A message the hub deleted before this mirror read it arrives deleted.
      m2 = Ecto.UUID.generate()
      event = wire_message(2, m2, sender: %{"domain" => ctx.domain, "id" => bruno_id()})
      event = put_in(event, ["message", "deleted"], true)

      :ok =
        Direct.handle_event(ctx.domain, %{
          "conversation" => ctx.c.id,
          "event" => event,
          "state" => state(2, 1)
        })

      assert Repo.get!(DirectMessage, m2).deleted
      assert [%Event{data: nil}] = Repo.all(from e in Event, where: e.message_id == ^m2)
    end
  end

  describe "files" do
    test "the hub takes their person's files from their instance, then the message names them",
         ctx do
      c = enabled_here!(ctx)
      bytes = :crypto.strong_rand_bytes(5000)
      :persistent_term.put({Peer, :bytes}, bytes)
      upload = Ecto.UUID.generate()
      offer = %{"as" => bruno_id(), "files" => [%{"id" => upload, "size" => 5000}]}

      assert {:ok, [path]} = DirectFiles.receive_files(ctx.domain, c.id, offer)
      on_exit(fn -> File.rm(Path.join(@uploads, Path.basename(path))) end)
      assert_received {:peer, :upload, route, _}
      assert route == "/api/federation/v1/dm/#{c.id}/uploads/#{upload}"
      assert stored(path) == bytes

      # Exactly the size offered, or nothing is kept; not for someone outside it.
      wrong = put_in(offer, ["files", Access.at(0), "size"], 4000)
      assert {:error, :unreachable} = DirectFiles.receive_files(ctx.domain, c.id, wrong)

      assert {:error, :not_found} =
               DirectFiles.receive_files(ctx.domain, c.id, %{offer | "as" => Ecto.UUID.generate()})

      body = %{
        "as" => bruno_id(),
        "device" => bruno_device(),
        "kind" => "message",
        "generation" => 0,
        "epoch" => 1,
        "data" => b64("a file"),
        "attachments" => [path]
      }

      assert {:ok, %{event: event}} = Direct.append_for(ctx.domain, c.id, body)

      # The followers learn its files by size, and fetch each by its place in the message.
      assert event["message"]["files"] == [%{"size" => 5000}]
      assert {:ok, file} = DirectFiles.file_for(ctx.domain, c.id, event["messageId"], "0")
      assert File.read!(file) == bytes

      assert {:error, :not_found} =
               DirectFiles.file_for(ctx.domain, c.id, event["messageId"], "1")

      assert {:error, :not_found} =
               DirectFiles.file_for("elsewhere.test", c.id, event["messageId"], "0")

      # Gone with its message.
      {:ok, _} = DirectMessaging.soft_delete_message(Repo.get!(DirectMessage, event["messageId"]))

      assert {:error, :not_found} =
               DirectFiles.file_for(ctx.domain, c.id, event["messageId"], "0")
    end

    test "a follower keeps an item with files once they are fetched from the hub", ctx do
      c = mirror!(ctx)
      :ok = Direct.handle_state(ctx.domain, %{"conversation" => c.id, "state" => state(0, 1)})
      bytes = :crypto.strong_rand_bytes(3000)
      :persistent_term.put({Peer, :bytes}, bytes)
      {m1, m2} = {Ecto.UUID.generate(), Ecto.UUID.generate()}
      sender = %{"domain" => ctx.domain, "id" => bruno_id()}
      first = with_files(wire_message(1, m1, sender: sender), [3000])

      script(:events, 200, %{
        events: [first, wire_message(2, m2, sender: sender)],
        hasMore: false,
        state: state(2, 1)
      })

      :ok =
        Direct.handle_event(ctx.domain, %{
          "conversation" => c.id,
          "event" => first,
          "state" => state(1, 1)
        })

      # Read from the hub's sequence, with the file fetched first, then what follows it.
      assert_received {:peer, :events, "after=0", _}
      assert_received {:peer, :file, route, _}
      assert route == "/api/federation/v1/dm/#{c.id}/messages/#{m1}/files/0"

      assert %DirectMessage{attachments: [%{"url" => url, "size" => 3000}]} =
               Repo.get!(DirectMessage, m1)

      on_exit(fn -> File.rm(Path.join(@uploads, Path.basename(url))) end)
      assert stored(url) == bytes
      assert Conversations.state(c.id).seq == 2
    end

    test "a file the hub does not give holds its item, and the ones after it", ctx do
      c = mirror!(ctx)
      :ok = Direct.handle_state(ctx.domain, %{"conversation" => c.id, "state" => state(0, 1)})
      sender = %{"domain" => ctx.domain, "id" => bruno_id()}
      first = with_files(wire_message(1, Ecto.UUID.generate(), sender: sender), [3000])

      script(:events, 200, %{
        events: [first, wire_message(2, Ecto.UUID.generate(), sender: sender)],
        hasMore: false,
        state: state(2, 1)
      })

      :ok =
        Direct.handle_event(ctx.domain, %{
          "conversation" => c.id,
          "event" => first,
          "state" => state(1, 1)
        })

      assert_received {:peer, :file, _, _}
      assert Conversations.state(c.id).seq == 0
      assert Repo.all(from e in Event, where: e.conversation_id == ^c.id) == []
    end

    test "an app here sends files: they go to the hub first, and the message keeps its own",
         ctx do
      c = mirror!(ctx)
      :ok = Direct.handle_state(ctx.domain, %{"conversation" => c.id, "state" => state(0, 1)})
      mine = device!(ctx.ana)
      upload = upload!(:crypto.strong_rand_bytes(2000))
      m1 = Ecto.UUID.generate()

      event =
        wire_message(1, m1, sender: %{"domain" => "a.test", "id" => ctx.ana.id})
        |> with_files([2000])

      script(:files, 200, %{paths: ["/uploads/#{Ecto.UUID.generate()}.bin"]})
      script(:append, 201, %{event: %{event | "senderDevice" => mine.id}, state: state(1, 1)})

      params = %{
        "kind" => "message",
        "generation" => 0,
        "epoch" => 1,
        "data" => b64("oi"),
        "attachments" => ["/uploads/#{upload}.bin"]
      }

      assert {:ok, %{event: %Event{seq: 1}}} =
               Direct.forward_append(c, ctx.ana, mine, "message", params)

      assert_received {:peer, :files, _, %{"as" => as, "files" => [offered]}}
      assert {as, offered} == {ctx.ana.id, %{"id" => upload, "size" => 2000}}
      assert_received {:peer, :append, _, %{"attachments" => [hub_path]}}
      assert String.starts_with?(hub_path, "/uploads/")

      # Only the hub may fetch it, while the offer lasts.
      assert {:ok, path} = DirectFiles.upload_for(ctx.domain, c.id, upload)
      assert path == Path.join(@uploads, upload <> ".bin")
      assert {:error, :not_found} = DirectFiles.upload_for("elsewhere.test", c.id, upload)

      # Nothing fetched back: the message here holds the upload as it came.
      refute_received {:peer, :file, _, _}
      assert [%{"url" => url, "size" => 2000}] = Repo.get!(DirectMessage, m1).attachments
      assert url == "/uploads/#{upload}.bin"

      # Sent again (after a new epoch, say): the hub has the file already.
      script(:append, 409, %{error: :wrong_epoch})
      script(:events, 200, %{events: [], hasMore: false, state: state(1, 1)})
      Direct.forward_append(Repo.get!(Conversation, c.id), ctx.ana, mine, "message", params)
      refute_received {:peer, :files, _, _}
      assert_received {:peer, :append, _, %{"attachments" => [^hub_path]}}
    end
  end

  describe "groups: the hub" do
    setup ctx do
      carla = local("carla")
      friends!(ctx.ana, carla)
      %{carla: carla}
    end

    test "made with a friend of another instance: their instance takes a copy first", ctx do
      script(:open, 201, %{conversation: "x"})

      assert {:ok, c} =
               DirectMessaging.create_group(ctx.ana, [ctx.carla.id, ctx.bruno.id], "Trio")

      assert_received {:peer, :open, _,
                       %{
                         "kind" => "group",
                         "conversation" => id,
                         "group" => group,
                         "from" => from
                       }}

      assert id == c.id
      assert {from["domain"], from["id"]} == {"a.test", ctx.ana.id}
      assert group["name"] == "Trio"

      assert Enum.map(group["members"], &{&1["domain"], &1["id"]}) ==
               [{"a.test", ctx.ana.id}, {"a.test", ctx.carla.id}, {ctx.domain, bruno_id()}]

      view =
        DirectMessaging.conversation_view(
          DirectMessaging.get_conversation_by_id(c.id),
          ctx.ana.id
        )

      assert view.e2eeRequired

      # Their instance does not take it: nothing is made.
      script(:open, 500, %{error: :boom})
      count = Repo.aggregate(Conversation, :count)

      assert {:error, :unreachable} =
               DirectMessaging.create_group(ctx.ana, [ctx.carla.id, ctx.bruno.id], "Trio")

      assert Repo.aggregate(Conversation, :count) == count
    end

    test "adding someone of another instance: an encrypted group only; the followers hear of changes",
         ctx do
      dani = local("dani")
      friends!(ctx.ana, dani)
      {:ok, c} = DirectMessaging.create_group(ctx.ana, [ctx.carla.id, dani.id], "Local")
      {:ok, {token, _}} = Accounts.create_session(ctx.ana)
      api = fn -> build_conn() |> put_req_header("authorization", "Bearer " <> token) end

      assert api.()
             |> post("/api/dm/#{c.id}/members", %{userIds: [ctx.bruno.id]})
             |> json_response(422) == %{"error" => "group_not_encrypted"}

      Repo.get!(Conversation, c.id) |> Ecto.Changeset.change(e2ee: "mls1") |> Repo.update!()
      script(:open, 201, %{conversation: c.id})

      assert api.()
             |> post("/api/dm/#{c.id}/members", %{userIds: [ctx.bruno.id]})
             |> json_response(200)

      assert_received {:peer, :open, _, %{"kind" => "group", "group" => %{"members" => members}}}
      assert length(members) == 4

      assert [
               %{
                 kind: "dm.group",
                 body: %{"group" => group, "line" => %{"kind" => "member_added"} = line}
               }
             ] =
               Outbox.list(ctx.domain)

      assert length(group["members"]) == 4
      # The names a line shows carry who they are.
      assert [%{"ref" => %{"domain" => domain}}] = line["meta"]["users"]
      assert domain == ctx.domain

      # Removed: their instance hears it, and drops its copy.
      assert api.() |> delete("/api/dm/#{c.id}/members/#{ctx.bruno.id}") |> response(204)

      assert %{body: %{"group" => %{"members" => members}}} =
               Outbox.list(ctx.domain) |> Enum.max_by(& &1.inserted_at, DateTime)

      refute Enum.any?(members, &(&1["id"] == bruno_id()))
    end

    test "their person changes it through their instance, by the same rules", ctx do
      script(:open, 201, %{conversation: "x"})
      {:ok, c} = DirectMessaging.create_group(ctx.ana, [ctx.carla.id, ctx.bruno.id], nil)

      assert {:ok, %{group: %{"name" => "Novo"}, line: %{"kind" => "renamed"}}} =
               DirectGroups.change_for(ctx.domain, c.id, %{
                 "as" => bruno_id(),
                 "action" => "rename",
                 "name" => "Novo"
               })

      # The instance that asked keeps the answer: nothing queued back to it.
      assert Outbox.list(ctx.domain) == []

      assert {:error, :not_owner} =
               DirectGroups.change_for(ctx.domain, c.id, %{
                 "as" => bruno_id(),
                 "action" => "remove",
                 "user" => DirectGroups.ref(ctx.carla)
               })

      assert {:ok, %{group: %{"members" => members}}} =
               DirectGroups.change_for(ctx.domain, c.id, %{
                 "as" => bruno_id(),
                 "action" => "remove",
                 "user" => %{"domain" => ctx.domain, "id" => bruno_id(), "username" => "bruno"}
               })

      refute Enum.any?(members, &(&1["id"] == bruno_id()))
      refute DirectMessaging.member?(c.id, ctx.bruno.id)
    end

    test "a follower reads a third instance's person's devices and key packages here", ctx do
      script(:open, 201, %{conversation: "x"})
      {:ok, celia} = Cards.upsert("c.test", %{"id" => celia_id(), "username" => "celia"})
      {:ok, c} = DirectMessaging.create_group(ctx.ana, [ctx.carla.id, ctx.bruno.id], nil)
      Repo.insert!(%ConversationMember{conversation_id: c.id, user_id: celia.id})

      device =
        %Device{id: Ecto.UUID.generate()}
        |> Device.mirror_changeset(%{user_id: celia.id, signature_key: <<5::256>>})
        |> Repo.insert!()

      Repo.update!(
        Ecto.Changeset.change(celia,
          home_devices_at: DateTime.utc_now() |> DateTime.truncate(:second)
        )
      )

      params = %{"user" => celia_id(), "domain" => "c.test", "conversation" => c.id}
      assert {:ok, %{devices: [%{device: id}]}} = Direct.devices_for(ctx.domain, params)
      assert id == device.id

      # Not its own people (it has them), and not for an instance with no part in it.
      assert {:error, :not_found} =
               Direct.devices_for(ctx.domain, %{
                 params
                 | "user" => bruno_id(),
                   "domain" => ctx.domain
               })

      assert {:error, :not_found} = Direct.devices_for("elsewhere.test", params)
    end

    test "their person adds someone of a third instance only with what their instance signed",
         ctx do
      # A third instance (the same stand-in, on another port), and dora, of it.
      {:ok, pid} =
        start_supervised({Bandit, plug: Peer, scheme: :http, ip: {127, 0, 0, 1}, port: 0},
          id: :third
        )

      {:ok, {_ip, port}} = ThousandIsland.listener_info(pid)
      third = "127.0.0.1:#{port}"
      Repo.insert!(%Dissonance.Federation.Peer{domain: third, status: "allowed", keys: []})
      dora_ref = %{"domain" => third, "id" => Ecto.UUID.generate(), "username" => "dora"}
      {:ok, dora} = Cards.upsert(third, dora_ref)

      # A key of bruno's instance, to sign as it does.
      {public, private} = :crypto.generate_key(:eddsa, :ed25519)

      key = %{
        "id" => Keys.key_id(public),
        "publicKey" => Base.url_encode64(public, padding: false)
      }

      Peers.get(ctx.domain) |> Ecto.Changeset.change(keys: [key]) |> Repo.update!()

      theirs = [
        domain: ctx.domain,
        signer: {key["id"], &:crypto.sign(:eddsa, :none, &1, [private, :ed25519])}
      ]

      script(:open, 201, %{conversation: "x"})
      {:ok, c} = DirectMessaging.create_group(ctx.ana, [ctx.carla.id, ctx.bruno.id], nil)
      assert_received {:peer, :open, _, _}

      ask = fn extra ->
        DirectGroups.change_for(
          ctx.domain,
          c.id,
          Map.merge(%{"as" => bruno_id(), "action" => "add", "users" => [dora_ref]}, extra)
        )
      end

      # Nothing signed, signed about someone else, about another group, or by another person.
      carla = [DirectGroups.ref(ctx.carla)]

      for extra <- [
            %{},
            %{"signed" => GroupAdds.sign(c.id, bruno_id(), carla, theirs)},
            %{"signed" => GroupAdds.sign(Ecto.UUID.generate(), bruno_id(), [dora_ref], theirs)},
            %{"signed" => GroupAdds.sign(c.id, "someone-else", [dora_ref], theirs)}
          ] do
        assert {:error, :unsigned} = ask.(extra)
      end

      refute DirectMessaging.member?(c.id, dora.id)
      refute_received {:peer, :open, _, _}

      # With it: dora's instance takes the group with what bruno's instance signed, unchanged,
      # and so does every change after it.
      signed = GroupAdds.sign(c.id, bruno_id(), [dora_ref], theirs)
      assert {:ok, %{group: %{"members" => members}}} = ask.(%{"signed" => signed})
      assert length(members) == 4
      assert DirectMessaging.member?(c.id, dora.id)

      assert_received {:peer, :open, _,
                       %{"kind" => "group", "from" => %{"id" => from}, "signed" => ^signed}}

      assert from == bruno_id()

      assert [%{kind: "dm.group", body: %{"signed" => ^signed, "by" => %{"id" => ^from}}}] =
               Outbox.list(third)
    end
  end

  describe "groups: the follower" do
    setup do
      carla = local("carla")
      %{carla: carla, id: Ecto.UUID.generate()}
    end

    defp group!(ctx, members, extra \\ %{}) do
      Map.merge(
        %{
          "conversation" => ctx.id,
          "kind" => "group",
          "from" => bruno_ref(ctx),
          "group" => %{"name" => "Trio", "owner" => bruno_ref(ctx), "members" => members}
        },
        extra
      )
    end

    test "made elsewhere with people here: kept with friends of whoever added them", ctx do
      members = [
        bruno_ref(ctx),
        DirectGroups.ref(ctx.ana),
        DirectGroups.ref(ctx.carla),
        celia_ref()
      ]

      assert {:ok, id} = Direct.handle_open(ctx.domain, group!(ctx, members))
      c = Repo.get!(Conversation, id)
      assert {c.kind, c.hub_domain, c.name} == {"group", ctx.domain, "Trio"}

      # carla is not bruno's friend: not in it here. celia, of a third instance, is a card.
      assert DirectMessaging.member?(id, ctx.ana.id)
      refute DirectMessaging.member?(id, ctx.carla.id)
      celia = Cards.get("c.test", celia_id())
      assert DirectMessaging.member?(id, celia.id)
      assert Repo.get!(Conversation, id).owner_id == ctx.bruno.id

      # Named as the hub names them.
      naming = Direct.naming(id)
      assert Direct.person(naming[celia.id]) == celia_id() <> "@c.test"
      assert Direct.person(naming[ctx.bruno.id]) == bruno_id()

      # Nobody here who is bruno's friend: refused.
      assert {:error, :not_friends} =
               Direct.handle_open(
                 ctx.domain,
                 group!(%{ctx | id: Ecto.UUID.generate()}, [
                   bruno_ref(ctx),
                   DirectGroups.ref(ctx.carla)
                 ])
               )

      # Only its hub changes it; without anyone of here any more, the copy goes.
      :ok =
        DirectGroups.handle_group("elsewhere.test", group!(ctx, [bruno_ref(ctx), celia_ref()]))

      assert DirectMessaging.member?(id, ctx.ana.id)

      line = %{
        "id" => Ecto.UUID.generate(),
        "kind" => "member_removed",
        "author" => bruno_ref(ctx),
        "meta" => %{
          "users" => [%{"id" => "x", "name" => "ana", "ref" => DirectGroups.ref(ctx.ana)}]
        },
        "insertedAt" => "2026-11-18T10:00:00"
      }

      :ok =
        DirectGroups.handle_group(
          ctx.domain,
          group!(ctx, [bruno_ref(ctx), celia_ref()], %{"line" => line})
        )

      refute Repo.get(Conversation, id)
    end

    test "a change here goes to the hub, and its answer is kept", ctx do
      members = [bruno_ref(ctx), DirectGroups.ref(ctx.ana), celia_ref()]
      {:ok, id} = Direct.handle_open(ctx.domain, group!(ctx, members))
      c = Repo.get!(Conversation, id)
      line_id = Ecto.UUID.generate()

      script(:group, 200, %{
        group: %{"name" => "Novo", "owner" => bruno_ref(ctx), "members" => members},
        line: %{
          "id" => line_id,
          "kind" => "renamed",
          "author" => DirectGroups.ref(ctx.ana),
          "meta" => %{"name" => "Novo"},
          "insertedAt" => "2026-11-18T10:00:00"
        }
      })

      assert {:ok, %Conversation{name: "Novo"}} =
               DirectGroups.forward(c, ctx.ana, "rename", "Novo")

      assert_received {:peer, :group, _, %{"as" => as, "action" => "rename", "name" => "Novo"}}
      assert as == ctx.ana.id

      assert %DirectMessage{kind: "renamed", author_id: author} =
               Repo.get!(DirectMessage, line_id)

      assert author == ctx.ana.id

      # The hub says no: nothing changes here.
      script(:group, 403, %{error: :not_owner})
      assert {:error, :not_owner} = DirectGroups.forward(c, ctx.ana, "remove", ctx.bruno.id)

      # Adding: only friends of theirs, which only this instance can tell.
      assert {:error, :not_friends} = DirectGroups.forward(c, ctx.ana, "add", [ctx.carla.id])

      # Leaving: the hub's answer no longer has them, and the copy goes.
      script(:group, 200, %{
        group: %{
          "name" => "Novo",
          "owner" => bruno_ref(ctx),
          "members" => [bruno_ref(ctx), celia_ref()]
        }
      })

      assert {:ok, nil} = DirectGroups.forward(c, ctx.ana, "remove", ctx.ana.id)
      refute Repo.get(Conversation, id)
    end

    test "the hub's answer to a change brings in, of the people here, only who was asked for",
         ctx do
      dani = local("dani")
      friends!(ctx.ana, dani)
      members = [bruno_ref(ctx), DirectGroups.ref(ctx.ana)]
      {:ok, id} = Direct.handle_open(ctx.domain, group!(ctx, members))
      c = Repo.get!(Conversation, id)

      with_dani = %{
        "name" => "Trio",
        "owner" => bruno_ref(ctx),
        "members" => members ++ [DirectGroups.ref(dani)]
      }

      # ana renames it; the hub's answer lists dani, a friend of hers she did not add.
      script(:group, 200, %{group: with_dani})
      assert {:ok, %Conversation{}} = DirectGroups.forward(c, ctx.ana, "rename", "Novo")
      refute DirectMessaging.member?(id, dani.id)

      # She adds dani: this instance signs it, and dani is in.
      assert {:ok, %Conversation{}} = DirectGroups.forward(c, ctx.ana, "add", [dani.id])

      assert_received {:peer, :group, _,
                       %{"action" => "add", "users" => [%{"id" => added}], "signed" => signed}}

      assert added == dani.id
      own = fn _key_id -> {:ok, Keys.current().public_key} end

      assert {:ok, [{"a.test", ^added}], _at} =
               GroupAdds.verify(signed, "a.test", ctx.ana.id, id, key: own)

      assert DirectMessaging.member?(id, dani.id)
    end

    test "the devices and key packages of a third instance's person come through the hub", ctx do
      {:ok, id} =
        Direct.handle_open(
          ctx.domain,
          group!(ctx, [bruno_ref(ctx), DirectGroups.ref(ctx.ana), celia_ref()])
        )

      celia_device = Ecto.UUID.generate()

      devices = [
        %{"device" => celia_device, "signatureKey" => b64(<<6::256>>), "accountSignature" => nil}
      ]

      # The hub passes on the list celia's home signed; this instance knows c.test's key.
      home = celia_home!()

      :persistent_term.put({Peer, :devices_by_user}, %{
        bruno_id() => [],
        celia_id() => %{
          devices: devices,
          accountKey: b64("ak"),
          signed: celia_list(home, devices, b64("ak"))
        }
      })

      Direct.refresh_devices(id, true)

      asked =
        for _ <- 1..2 do
          assert_received {:peer, :devices, query, _}
          URI.decode_query(query)
        end

      assert Enum.find(asked, &(&1["user"] == celia_id()))["domain"] == "c.test"
      celia = Cards.get("c.test", celia_id())

      assert [%Device{id: ^celia_device}] =
               Repo.all(from d in Device, where: d.user_id == ^celia.id)

      script(:key_packages, 200, %{keyPackages: [%{device: celia_device, keyPackage: b64("kp")}]})

      assert [{%Device{id: ^celia_device}, "kp", false}] =
               Direct.claim(Repo.get!(Conversation, id), [Repo.get!(Device, celia_device)])

      assert_received {:peer, :key_packages, _, %{"devices" => [^celia_device]}}
    end
  end

  describe "device lists of a third instance's people" do
    setup ctx do
      {:ok, id} =
        Direct.handle_open(ctx.domain, %{
          "conversation" => Ecto.UUID.generate(),
          "kind" => "group",
          "from" => bruno_ref(ctx),
          "group" => %{
            "name" => "Trio",
            "owner" => bruno_ref(ctx),
            "members" => [bruno_ref(ctx), DirectGroups.ref(ctx.ana), celia_ref()]
          }
        })

      %{group: id, home: celia_home!()}
    end

    defp celia_devices(ctx, answer) do
      :persistent_term.put({Peer, :devices_by_user}, %{bruno_id() => [], celia_id() => answer})
      Direct.refresh_devices(ctx.group, true)
      celia = Cards.get("c.test", celia_id())

      {Repo.all(from d in Device, where: d.user_id == ^celia.id, select: d.id),
       celia.home_account_key}
    end

    test "only what their home signed is taken from the hub", ctx do
      real = [%{"device" => Ecto.UUID.generate(), "signatureKey" => b64(<<6::256>>)}]
      invented = [%{"device" => Ecto.UUID.generate(), "signatureKey" => b64(<<5::256>>)}]

      # No signature, or another key's: nothing is taken.
      assert {[], nil} = celia_devices(ctx, %{devices: invented, accountKey: b64("evil")})

      {forger, forger_private} = :crypto.generate_key(:eddsa, :ed25519)
      forged = celia_list(%{public: forger, private: forger_private}, invented, nil)
      assert {[], nil} = celia_devices(ctx, %{devices: invented, accountKey: nil, signed: forged})

      # A real list, with the hub's own devices beside it: the signed one counts.
      [%{"device" => id}] = real

      assert {[^id], "ak"} =
               celia_devices(ctx, %{
                 devices: invented,
                 accountKey: b64("evil"),
                 signed: celia_list(ctx.home, real, b64("ak"))
               })

      # One about another person, or too old, is not taken.
      other = DeviceLists.sign("someone-else", invented, nil, home_opts(ctx.home))
      assert {[^id], "ak"} = celia_devices(ctx, %{devices: [], accountKey: nil, signed: other})

      long_ago = System.os_time(:second) - DeviceLists.max_age() - 10
      old = DeviceLists.sign(celia_id(), invented, nil, home_opts(ctx.home, long_ago))
      assert {[^id], "ak"} = celia_devices(ctx, %{devices: [], accountKey: nil, signed: old})
    end

    test "a list is checked with the key remembered for its home, not one its card shows later",
         ctx do
      # The other instance's card now shows a key nobody it had signed: a reinstall, or someone
      # else answering for the domain.
      {forger, forger_private} = :crypto.generate_key(:eddsa, :ed25519)
      card = :persistent_term.get({Peer, :card})
      new_key = %{id: Keys.key_id(forger), publicKey: Base.url_encode64(forger, padding: false)}
      :persistent_term.put({Peer, :card}, %{card | keys: [new_key]})

      signed =
        DeviceLists.sign(bruno_id(), [], nil,
          domain: ctx.domain,
          signer:
            {Keys.key_id(forger), &:crypto.sign(:eddsa, :none, &1, [forger_private, :ed25519])}
        )

      assert {:error, _} = DeviceLists.verify(signed, ctx.domain, bruno_id())
    end

    test "this instance's own people's lists are signed by it", ctx do
      mine = device!(ctx.ana)

      assert {:ok, %{signed: signed}} =
               Direct.devices_for(ctx.domain, %{"user" => ctx.ana.id, "conversation" => ctx.group})

      assert {:ok, %{"devices" => [%{"device" => device}]}} =
               DeviceLists.verify(signed, "a.test", ctx.ana.id)

      assert device == mine.id
      assert {:error, _} = DeviceLists.verify(signed, "a.test", "someone-else")
    end
  end

  describe "what another instance may not do" do
    defp group_body(ctx, from, members) do
      %{
        "conversation" => Ecto.UUID.generate(),
        "kind" => "group",
        "from" => from,
        "group" => %{"name" => "x", "owner" => bruno_ref(ctx), "members" => members}
      }
    end

    test "a group's adder is one of its members, of another instance", ctx do
      # Friends of ana's, but not who adds her: one here, one of a third instance.
      carla = local("carla")
      friends!(ctx.ana, carla)
      {:ok, celia} = Cards.upsert("c.test", celia_ref())
      friends!(ctx.ana, celia)
      members = [bruno_ref(ctx), DirectGroups.ref(ctx.ana)]

      for from <- [DirectGroups.ref(carla), celia_ref()] do
        body = group_body(ctx, from, members)
        assert {:error, :not_friends} = Direct.handle_open(ctx.domain, body)
        refute Repo.get(Conversation, body["conversation"])
      end

      # Bruno, a member and ana's friend, may.
      assert {:ok, _} = Direct.handle_open(ctx.domain, group_body(ctx, bruno_ref(ctx), members))
    end

    test "a hub adds someone here in the name of a third instance's person only with what their home signed",
         ctx do
      # celia, of c.test, is a friend of ana's and of carla's. The hub lists her in the
      # group and says she added them.
      carla = local("carla")
      {:ok, celia} = Cards.upsert("c.test", celia_ref())
      friends!(ctx.ana, celia)
      friends!(carla, celia)
      home = celia_home!()
      peer = from(p in Dissonance.Federation.Peer, where: p.domain == "c.test")
      Repo.update_all(peer, set: [status: "allowed"])

      ana = [DirectGroups.ref(ctx.ana)]
      members = [bruno_ref(ctx), celia_ref(), DirectGroups.ref(ctx.ana)]
      body = group_body(ctx, celia_ref(), members)
      id = body["conversation"]

      refused = fn signed ->
        body = if signed, do: Map.put(body, "signed", signed), else: body
        assert {:error, :not_friends} = Direct.handle_open(ctx.domain, body)
        refute Repo.get(Conversation, id)
      end

      # The hub's word alone.
      refused.(nil)

      # Signed with another key, under the key id of celia's home.
      {_, forger} = :crypto.generate_key(:eddsa, :ed25519)

      forged =
        GroupAdds.sign(id, celia_id(), ana,
          domain: "c.test",
          signer: {Keys.key_id(home.public), &:crypto.sign(:eddsa, :none, &1, [forger, :ed25519])}
        )

      refused.(forged)

      # What her home did sign: another group, another person adding, someone else added,
      # or long ago.
      refused.(GroupAdds.sign(Ecto.UUID.generate(), celia_id(), ana, home_opts(home)))
      refused.(GroupAdds.sign(id, "someone-else", ana, home_opts(home)))
      refused.(GroupAdds.sign(id, celia_id(), [DirectGroups.ref(carla)], home_opts(home)))
      long_ago = System.os_time(:second) - GroupAdds.max_age() - 10
      refused.(GroupAdds.sign(id, celia_id(), ana, home_opts(home, long_ago)))

      # An instance this one doesn't talk to (any more) signs nothing here.
      signed = GroupAdds.sign(id, celia_id(), ana, home_opts(home))
      Repo.update_all(peer, set: [status: "paused"])
      refused.(signed)
      Repo.update_all(peer, set: [status: "allowed"])

      # Her home signed that she added ana: ana is in. carla, whom the hub lists too, is not.
      with_carla = put_in(body, ["group", "members"], members ++ [DirectGroups.ref(carla)])
      assert {:ok, ^id} = Direct.handle_open(ctx.domain, Map.put(with_carla, "signed", signed))
      assert DirectMessaging.member?(id, ctx.ana.id)
      refute DirectMessaging.member?(id, carla.id)

      # The same for a later change: carla joins only when celia's home says celia added her.
      change = %{"conversation" => id, "group" => with_carla["group"], "by" => celia_ref()}
      :ok = DirectGroups.handle_group(ctx.domain, change)
      :ok = DirectGroups.handle_group(ctx.domain, Map.put(change, "signed", signed))
      refute DirectMessaging.member?(id, carla.id)

      for_carla = GroupAdds.sign(id, celia_id(), [DirectGroups.ref(carla)], home_opts(home))
      :ok = DirectGroups.handle_group(ctx.domain, Map.put(change, "signed", for_carla))
      assert DirectMessaging.member?(id, carla.id)
      assert DirectMessaging.member?(id, ctx.ana.id)
    end

    test "what a third instance's home signed brings nobody back once they left: not through another instance, not from before",
         ctx do
      # celia, of c.test, adds ana to the hub's group, with what her home signed.
      {:ok, celia} = Cards.upsert("c.test", celia_ref())
      friends!(ctx.ana, celia)
      home = celia_home!()
      peer = from(p in Dissonance.Federation.Peer, where: p.domain == "c.test")
      Repo.update_all(peer, set: [status: "allowed"])
      Repo.insert!(%Dissonance.Federation.Peer{domain: "f.test", status: "allowed", keys: []})

      ana = DirectGroups.ref(ctx.ana)
      body = group_body(ctx, celia_ref(), [bruno_ref(ctx), celia_ref(), ana])
      id = body["conversation"]
      signed = GroupAdds.sign(id, celia_id(), [ana], home_opts(home))
      assert {:ok, ^id} = Direct.handle_open(ctx.domain, Map.put(body, "signed", signed))
      assert DirectMessaging.member?(id, ctx.ana.id)

      # She leaves: nobody of this instance is in it any more, its copy goes.
      :ok =
        DirectGroups.handle_group(ctx.domain, %{
          "conversation" => id,
          "group" => %{"members" => [bruno_ref(ctx), celia_ref()]}
        })

      refute Repo.get(Conversation, id)

      # f.test, another follower, got the statement with the group. It can't host the group
      # here with it and put her back.
      fulano = %{"domain" => "f.test", "id" => Ecto.UUID.generate(), "username" => "fulano"}

      replay =
        body
        |> put_in(["group"], %{
          "name" => "x",
          "owner" => fulano,
          "members" => [celia_ref(), ana, fulano]
        })
        |> Map.put("signed", signed)

      assert {:error, :not_found} = Direct.handle_open("f.test", replay)
      refute Repo.get(Conversation, id)

      # Nor the hub, with what was signed before she left.
      assert {:error, :not_friends} =
               Direct.handle_open(ctx.domain, Map.put(body, "signed", signed))

      refute DirectMessaging.member?(id, ctx.ana.id)

      # celia adds her again: a new statement.
      again = GroupAdds.sign(id, celia_id(), [ana], home_opts(home, System.os_time(:second) + 1))
      assert {:ok, ^id} = Direct.handle_open(ctx.domain, Map.put(body, "signed", again))
      assert DirectMessaging.member?(id, ctx.ana.id)

      # A group hosted here, gone (the last one left): no other instance takes its id over.
      gone = Ecto.UUID.generate()
      :ok = DirectGroups.changed(gone, nil, ctx.ana)

      by_bruno = %{
        group_body(ctx, bruno_ref(ctx), [bruno_ref(ctx), ana])
        | "conversation" => gone
      }

      assert {:error, :not_found} = Direct.handle_open(ctx.domain, by_bruno)
      refute Repo.get(Conversation, gone)
    end

    test "a hub never brings in someone of an instance the team blocked", ctx do
      Repo.insert!(%Dissonance.Federation.Peer{domain: "c.test", status: "blocked", keys: []})
      members = [bruno_ref(ctx), DirectGroups.ref(ctx.ana), celia_ref()]

      assert {:error, _} =
               Direct.handle_open(ctx.domain, group_body(ctx, bruno_ref(ctx), members))

      refute Cards.get("c.test", celia_id())
    end

    test "a hub names a third instance's people, but never renames them", ctx do
      {:ok, celia} = Cards.upsert("c.test", celia_ref())
      fake = %{celia_ref() | "displayName" => "Admin", "username" => "admin"}

      assert {:ok, _} =
               Direct.handle_open(
                 ctx.domain,
                 group_body(ctx, bruno_ref(ctx), [bruno_ref(ctx), DirectGroups.ref(ctx.ana), fake])
               )

      assert {Repo.reload(celia).display_name, Repo.reload(celia).username} ==
               {"Célia", "celia@c.test"}
    end

    test "only someone's home takes their name for a card", _ctx do
      squat = %{"id" => "fake", "username" => "dani", "displayName" => "Dani"}
      {:ok, squatter} = Cards.ensure("c.test", squat)
      assert squatter.username == "dani@c.test"

      # Their home names the real dani: she takes it, the other card steps aside.
      {:ok, dani} =
        Cards.upsert("c.test", %{"id" => "real", "username" => "dani", "displayName" => "Dani"})

      assert dani.username == "dani@c.test"
      refute Repo.reload(squatter).username == "dani@c.test"

      # Anyone else naming someone with her name gets a name of their own.
      {:ok, other} = Cards.ensure("c.test", %{squat | "id" => "other"})
      refute other.username == "dani@c.test"

      # And a malformed domain makes no card.
      assert {:error, :invalid} = Cards.ensure("C.TEST", %{squat | "id" => "x"})
    end

    test "a follower adds this instance's people only when they are friends of whoever adds",
         ctx do
      script(:open, 201, %{conversation: "x"})
      dani = local("dani")
      friends!(ctx.ana, dani)
      {:ok, group} = DirectMessaging.create_group(ctx.ana, [dani.id, ctx.bruno.id], nil)
      carla = local("carla")

      assert {:error, :not_friends} =
               DirectGroups.change_for(ctx.domain, group.id, %{
                 "as" => bruno_id(),
                 "action" => "add",
                 "users" => [DirectGroups.ref(carla)]
               })

      refute DirectMessaging.member?(group.id, carla.id)

      # A friend of bruno's may be added.
      friends!(carla, ctx.bruno)

      assert {:ok, _} =
               DirectGroups.change_for(ctx.domain, group.id, %{
                 "as" => bruno_id(),
                 "action" => "add",
                 "users" => [DirectGroups.ref(carla)]
               })

      assert DirectMessaging.member?(group.id, carla.id)
    end

    test "a hub's items touch only that conversation's messages, sent by its members", ctx do
      c = mirror!(ctx)
      :ok = Direct.handle_state(ctx.domain, %{"conversation" => c.id, "state" => state(0, 1)})
      carla = local("carla")
      other = Repo.insert!(%Conversation{kind: "direct"})
      theirs = message!(other, carla)
      sender = %{"domain" => ctx.domain, "id" => bruno_id()}

      # The id of a message of another conversation, "deleted".
      event = wire_message(1, theirs.id, sender: sender) |> put_in(["message", "deleted"], true)

      :ok =
        Direct.handle_event(ctx.domain, %{
          "conversation" => c.id,
          "event" => event,
          "state" => state(1, 1)
        })

      edit = %{
        "seq" => 2,
        "generation" => 0,
        "kind" => "edit",
        "epoch" => 1,
        "data" => b64("e"),
        "sender" => sender,
        "senderDevice" => bruno_device(),
        "messageId" => theirs.id
      }

      :ok =
        Direct.handle_event(ctx.domain, %{
          "conversation" => c.id,
          "event" => edit,
          "state" => state(2, 1)
        })

      theirs = Repo.reload(theirs)
      assert {theirs.conversation_id, theirs.deleted, theirs.edited_at} == {other.id, false, nil}

      # A message by someone who isn't in it is not kept.
      m3 = Ecto.UUID.generate()

      :ok =
        Direct.handle_event(ctx.domain, %{
          "conversation" => c.id,
          "event" => wire_message(3, m3, sender: %{"domain" => "a.test", "id" => carla.id}),
          "state" => state(3, 1)
        })

      refute Repo.get(DirectMessage, m3)
      assert Conversations.state(c.id).seq == 3
    end

    test "a hub's call names, and rings, only people in that conversation", ctx do
      c = mirror!(ctx)
      carla = local("carla")
      DissonanceWeb.Endpoint.subscribe("user:#{carla.id}")

      call = %{
        "state" => "ringing",
        "caller" => bruno_ref(ctx),
        "callee" => DirectGroups.ref(carla),
        "video" => false,
        "startedAt" => "2026-11-18T10:00:00Z",
        "participants" => [bruno_ref(ctx), DirectGroups.ref(carla)]
      }

      :ok = DirectCalls.handle_state(ctx.domain, c.id, %{"call" => call, "version" => 1})
      refute_received %Phoenix.Socket.Broadcast{event: "dm_call"}
      assert DirectCalls.list_for(carla) == []
    end
  end

  describe "typing" do
    test "the hub tells the other instance, at most every few seconds, and when they stop", ctx do
      c = open_here!(ctx)
      script(:typing, 204, %{})

      Dissonance.Federation.Typing.local(c.id, ctx.ana, true)
      assert_received {:peer, :typing, _, %{"person" => person, "typing" => true}}
      assert {person["domain"], person["id"]} == {"a.test", ctx.ana.id}

      # Every key says "typing": not every one crosses.
      Dissonance.Federation.Typing.local(c.id, ctx.ana, true)
      refute_received {:peer, :typing, _, _}

      Dissonance.Federation.Typing.local(c.id, ctx.ana, false)
      assert_received {:peer, :typing, _, %{"typing" => false}}
      Dissonance.Federation.Typing.local(c.id, ctx.ana, false)
      refute_received {:peer, :typing, _, _}

      # A conversation within this instance tells nobody.
      carla = local("carla")
      friends!(ctx.ana, carla)
      {:ok, plain} = DirectMessaging.open_conversation(ctx.ana.id, carla.id)
      Dissonance.Federation.Typing.local(plain.id, ctx.ana, true)
      refute_received {:peer, :typing, _, _}
    end

    test "the hub shows their person typing, only as one of theirs", ctx do
      c = open_here!(ctx)
      DissonanceWeb.Endpoint.subscribe("dm:#{c.id}")
      body = %{"person" => bruno_ref(ctx), "typing" => true}

      assert :ok = Dissonance.Federation.Typing.remote(ctx.domain, c.id, body)

      assert_receive %Phoenix.Socket.Broadcast{
        event: "typing",
        payload: %{userId: id, typing: true}
      }

      assert id == ctx.bruno.id

      # Not for someone of this instance, and not from an instance with no part in it.
      ana = %{"domain" => "a.test", "id" => ctx.ana.id}

      assert {:error, :not_found} =
               Dissonance.Federation.Typing.remote(ctx.domain, c.id, %{body | "person" => ana})

      assert {:error, :not_found} =
               Dissonance.Federation.Typing.remote("elsewhere.test", c.id, body)
    end

    test "a follower tells the hub, and shows what the hub says", ctx do
      c = mirror!(ctx)
      script(:typing, 204, %{})

      Dissonance.Federation.Typing.local(c.id, ctx.ana, true)
      assert_received {:peer, :typing, _, %{"person" => %{"id" => id}, "typing" => true}}
      assert id == ctx.ana.id

      DissonanceWeb.Endpoint.subscribe("dm:#{c.id}")

      assert :ok =
               Dissonance.Federation.Typing.remote(ctx.domain, c.id, %{
                 "person" => bruno_ref(ctx),
                 "typing" => false
               })

      assert_receive %Phoenix.Socket.Broadcast{event: "typing", payload: %{typing: false}}

      # A stop that never comes (lost, or overtaken): they stop by themselves.
      Application.put_env(:dissonance, :federation_typing_expire_ms, 50)
      on_exit(fn -> Application.delete_env(:dissonance, :federation_typing_expire_ms) end)

      :ok =
        Dissonance.Federation.Typing.remote(ctx.domain, c.id, %{
          "person" => bruno_ref(ctx),
          "typing" => true
        })

      assert_receive %Phoenix.Socket.Broadcast{event: "typing", payload: %{typing: true}}

      assert_receive %Phoenix.Socket.Broadcast{
                       event: "typing",
                       payload: %{typing: false, userId: id}
                     },
                     1_000

      assert id == ctx.bruno.id

      # The hub never speaks for this instance's own people.
      assert {:error, :not_found} =
               Dissonance.Federation.Typing.remote(ctx.domain, c.id, %{
                 "person" => %{"domain" => "a.test", "id" => ctx.ana.id},
                 "typing" => true
               })
    end
  end

  describe "calls" do
    setup do
      Dissonance.DmCalls.reset()
      on_exit(fn -> Dissonance.DmCalls.reset() end)
      :ok
    end

    # The room token's identity.
    defp identity(token) do
      [_, payload, _] = String.split(token, ".")
      Jason.decode!(Base.url_decode64!(payload, padding: false))["sub"]
    end

    defp wire_call(ctx, state, extra \\ %{}) do
      Map.merge(
        %{
          "state" => state,
          "caller" => DirectGroups.ref(ctx.ana),
          "callee" => bruno_ref(ctx),
          "video" => true,
          "startedAt" => "2026-11-18T10:00:00Z",
          "answeredAt" => nil,
          "participants" => [DirectGroups.ref(ctx.ana)],
          "reason" => nil
        },
        extra
      )
    end

    test "their person calls through their instance: hosted here, in the room under their id at home",
         ctx do
      c = open_here!(ctx)
      script(:call_state, 204, %{})

      assert {:ok, %{call: call, voice: voice}} =
               DirectCalls.call_for(ctx.domain, c.id, %{
                 "as" => bruno_id(),
                 "action" => "start",
                 "video" => false
               })

      assert {call["state"], call["caller"]["id"], call["callee"]["id"]} ==
               {"ringing", bruno_id(), ctx.ana.id}

      # Their app knows itself in the room.
      assert identity(voice.token) == bruno_id()
      assert voice.room == "dm:" <> c.id

      # Their instance hears every change, the line included when it is over.
      assert_received {:peer, :call_state, _, %{"call" => %{"state" => "ringing"}}}
      {:ok, _} = Dissonance.DmCalls.accept(c.id, ctx.ana)
      assert_received {:peer, :call_state, _, %{"call" => %{"state" => "active"}}}
      assert {:ok, %{call: %{"state" => "active"}}} = DirectCalls.current_for(ctx.domain, c.id)

      # LiveKit names them by their id at home: they left.
      Dissonance.Federation.DirectCalls.relay(Dissonance.DmCalls.current(c.id), nil)
      assert_received {:peer, :call_state, _, _}
      Dissonance.DmCalls.participant_left("dm:" <> c.id, bruno_id())
      assert_receive {:peer, :call_state, _, %{"call" => %{"participants" => [only]}}}
      assert only["id"] == ctx.ana.id

      :ok = Dissonance.DmCalls.leave(c.id, ctx.ana)

      assert_received {:peer, :call_state, _,
                       %{"call" => %{"state" => "ended"}, "line" => %{"meta" => meta}}}

      assert meta["missed"] == false
      assert {:error, :not_found} = DirectCalls.current_for(ctx.domain, c.id)

      # Not from an instance with no part in it.
      assert {:error, :not_found} =
               DirectCalls.call_for("elsewhere.test", c.id, %{
                 "as" => bruno_id(),
                 "action" => "start"
               })
    end

    test "a follower asks the hub, and its people's apps get every change in their own ids",
         ctx do
      c = mirror!(ctx)
      :ok = Direct.handle_state(ctx.domain, %{"conversation" => c.id, "state" => state(0, 1)})
      DissonanceWeb.Endpoint.subscribe("user:#{ctx.ana.id}")

      script(:call, 200, %{
        call: wire_call(ctx, "ringing"),
        version: 1,
        voice: %{token: "t", url: "wss://hub", room: "dm:" <> c.id}
      })

      # Through the apps' route, as they call.
      {:ok, {token, _}} = Accounts.create_session(ctx.ana)

      assert %{"data" => %{"call" => call, "voice" => %{"url" => "wss://hub"}}} =
               build_conn()
               |> put_req_header("authorization", "Bearer " <> token)
               |> post("/api/dm/#{c.id}/call", %{video: true, e2ee: "mls1"})
               |> json_response(200)

      assert_received {:peer, :call, _, %{"as" => as, "action" => "start", "video" => true}}
      assert as == ctx.ana.id
      assert {call["callerId"], call["calleeId"]} == {ctx.ana.id, ctx.bruno.id}
      assert_receive %Phoenix.Socket.Broadcast{event: "dm_call", payload: %{state: "ringing"}}
      assert [%{state: "ringing"}] = DirectCalls.list_for(ctx.ana)

      # Answered there; an older word arriving late changes nothing.
      answered = wire_call(ctx, "active", %{"answeredAt" => "2026-11-18T10:00:05Z"})
      :ok = DirectCalls.handle_state(ctx.domain, c.id, %{"call" => answered, "version" => 5})
      assert_receive %Phoenix.Socket.Broadcast{event: "dm_call", payload: %{state: "active"}}

      :ok =
        DirectCalls.handle_state(ctx.domain, c.id, %{
          "call" => wire_call(ctx, "ringing"),
          "version" => 3
        })

      assert [%{state: "active"}] = DirectCalls.list_for(ctx.ana)

      # Over, with its line; and not from another instance.
      line_id = Ecto.UUID.generate()

      ended = %{
        "call" => wire_call(ctx, "ended", %{"reason" => "ended"}),
        "version" => 9,
        "line" => %{
          "id" => line_id,
          "author" => DirectGroups.ref(ctx.ana),
          "meta" => %{"video" => true, "missed" => false, "seconds" => 12},
          "insertedAt" => "2026-11-18T10:00:17"
        }
      }

      assert {:error, :not_found} = DirectCalls.handle_state("elsewhere.test", c.id, ended)
      :ok = DirectCalls.handle_state(ctx.domain, c.id, ended)
      assert DirectCalls.list_for(ctx.ana) == []
      assert %DirectMessage{kind: "call", author_id: author} = Repo.get!(DirectMessage, line_id)
      assert author == ctx.ana.id
    end

    test "a call the hub no longer has is over here", ctx do
      c = mirror!(ctx)
      DissonanceWeb.Endpoint.subscribe("user:#{ctx.ana.id}")

      :ok =
        DirectCalls.handle_state(ctx.domain, c.id, %{
          "call" => wire_call(ctx, "active"),
          "version" => 1
        })

      assert [_] = DirectCalls.list_for(ctx.ana)

      script(:current_call, 404, %{error: :no_call})
      DirectCalls.check_now()
      assert DirectCalls.list_for(ctx.ana) == []
      assert_receive %Phoenix.Socket.Broadcast{event: "dm_call", payload: %{state: "ended"}}
    end
  end

  describe "key packages" do
    test "a device keeps a second set for conversations hosted elsewhere, which those get", ctx do
      mine = device!(ctx.ana)
      {:ok, _} = E2ee.put_key_packages(mine, ["plain"], "plain-last")
      {:ok, status} = E2ee.put_key_packages(mine, ["fed-1", "fed-2"], "fed-last", true)
      assert status == %{count: 2, last_resort: true}
      assert E2ee.key_package_status(mine) == %{count: 1, last_resort: true}

      # Hosted by the peer: it gets the set that names this instance.
      c = mirror!(ctx)

      assert {:ok, [%{keyPackage: kp}]} =
               Direct.key_packages_for(ctx.domain, %{
                 "conversation" => c.id,
                 "devices" => [mine.id]
               })

      assert Base.decode64!(kp) in ["fed-1", "fed-2"]

      # Not for a conversation it has no part in.
      assert {:error, :not_found} =
               Direct.key_packages_for("elsewhere.test", %{
                 "conversation" => c.id,
                 "devices" => [mine.id]
               })
    end
  end
end
