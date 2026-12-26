defmodule DissonanceWeb.E2eeConversationControllerTest do
  @moduledoc """
  Encrypted conversations: turning encryption on, the conversation's sequence and its two
  ordering rules, welcomes, and what stops reading the text (docs/e2ee.md §4, §9).

  The bytes are opaque to the server, so the tests send any bytes.
  """
  use DissonanceWeb.ConnCase, async: true

  import Ecto.Query

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.{DirectMessaging, E2ee, Friendships}
  alias Dissonance.E2ee.{Conversations, Event, Welcome}
  alias DissonanceWeb.Endpoint

  @placeholder "Mensagem criptografada. Atualize o Dissonance para ler."

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "#{name}_#{n}@example.com",
      google_sub: "#{name}_#{n}",
      display_name: name
    })
    |> Repo.insert!()
  end

  defp b64(bytes), do: Base.encode64(bytes)

  # A signed-in app with a registered device: its conn and the device's id.
  defp device(conn, user) do
    {:ok, {token, session}} = Accounts.create_session(user)
    {:ok, device} = E2ee.register_device(user, session.id, :crypto.strong_rand_bytes(32))
    {init_test_session(conn, %{token: token}), device.id}
  end

  defp enable_body(devices, overrides \\ %{}) do
    Map.merge(
      %{
        generation: 0,
        epoch: 1,
        groupInfo: b64("group info 1"),
        welcome: b64("welcome 1"),
        devices: devices
      },
      overrides
    )
  end

  defp send_event(conn, conv, body), do: post(conn, ~p"/api/dm/#{conv.id}/e2ee/events", body)

  defp message(conn, conv, epoch, text \\ "ciphertext") do
    conn
    |> send_event(conv, %{kind: "message", generation: 0, epoch: epoch, data: b64(text)})
    |> json_response(201)
    |> Map.fetch!("data")
  end

  defp commit(conn, conv, epoch, extra \\ %{}) do
    body =
      Map.merge(
        %{
          kind: "commit",
          generation: 0,
          epoch: epoch,
          data: b64("commit"),
          groupInfo: b64("info after #{epoch}")
        },
        extra
      )

    send_event(conn, conv, body)
  end

  defp state(conn, conv),
    do: conn |> get(~p"/api/dm/#{conv.id}/e2ee") |> json_response(200) |> Map.fetch!("data")

  setup %{conn: conn} do
    {ana, bruno} = {insert_user("Ana"), insert_user("Bruno")}
    :ok = Dissonance.DataCase.befriend(ana, bruno)
    {:ok, conv} = DirectMessaging.open_conversation(ana.id, bruno.id)
    {ana_pc, ana_pc_id} = device(conn, ana)
    {bruno_pc, bruno_pc_id} = device(conn, bruno)
    {bruno_phone, bruno_phone_id} = device(conn, bruno)

    %{
      ana: ana,
      bruno: bruno,
      conv: conv,
      ana_pc: ana_pc,
      ana_pc_id: ana_pc_id,
      bruno_pc: bruno_pc,
      bruno_pc_id: bruno_pc_id,
      bruno_phone: bruno_phone,
      bruno_phone_id: bruno_phone_id
    }
  end

  # Ana's PC turns encryption on, with both of Bruno's devices in the group.
  defp encrypted(ctx) do
    ctx.ana_pc
    |> post(~p"/api/dm/#{ctx.conv.id}/e2ee", enable_body([ctx.bruno_pc_id, ctx.bruno_phone_id]))
    |> json_response(201)

    ctx
  end

  describe "turning encryption on" do
    test "marks the conversation, keeps the group information and leaves a welcome for each device",
         ctx do
      assert state(ctx.ana_pc, ctx.conv) == nil

      assert ctx.ana_pc
             |> get(~p"/api/dm/#{ctx.conv.id}")
             |> json_response(200)
             |> get_in(["data", "e2ee"]) == nil

      Endpoint.subscribe("user:#{ctx.bruno.id}")

      created =
        ctx.ana_pc
        |> post(
          ~p"/api/dm/#{ctx.conv.id}/e2ee",
          enable_body([ctx.bruno_pc_id, ctx.bruno_phone_id])
        )
        |> json_response(201)

      group = "#{ctx.conv.id}:0"

      assert %{
               "protocol" => "mls1",
               "generation" => 0,
               "group" => ^group,
               "epoch" => 1,
               "seq" => 0,
               "since" => since,
               "groupInfo" => info
             } = created["data"]

      assert info == b64("group info 1")
      assert since
      assert state(ctx.bruno_pc, ctx.conv) == created["data"]

      # Everyone in the conversation is told it changed, and Bruno that welcomes wait.
      conv_id = ctx.conv.id
      assert_receive %{event: "conversation_updated", payload: %{conversation_id: ^conv_id}}
      assert_receive %{event: "e2ee_welcome", payload: %{conversationId: ^conv_id, device: first}}

      assert_receive %{
        event: "e2ee_welcome",
        payload: %{conversationId: ^conv_id, device: second}
      }

      assert Enum.sort([first, second]) == Enum.sort([ctx.bruno_pc_id, ctx.bruno_phone_id])

      # The conversation says it is encrypted wherever it is listed.
      summary =
        ctx.bruno_pc
        |> get(~p"/api/dm/#{ctx.conv.id}")
        |> json_response(200)
        |> get_in(["data", "e2ee"])

      assert summary == %{
               "protocol" => "mls1",
               "generation" => 0,
               "group" => group,
               "since" => since
             }

      # Each of Bruno's devices finds its welcome; the creator's has none.
      for device <- [ctx.bruno_pc, ctx.bruno_phone] do
        assert [
                 %{
                   "id" => _,
                   "conversationId" => ^conv_id,
                   "generation" => 0,
                   "seq" => 0,
                   "welcome" => welcome
                 }
               ] =
                 device |> get(~p"/api/e2ee/welcomes") |> json_response(200) |> Map.fetch!("data")

        assert welcome == b64("welcome 1")
      end

      assert ctx.ana_pc |> get(~p"/api/e2ee/welcomes") |> json_response(200) == %{"data" => []}
    end

    test "a device drops its welcome once it joined, and only its own", ctx do
      encrypted(ctx)

      [%{"id" => id}] =
        ctx.bruno_pc |> get(~p"/api/e2ee/welcomes") |> json_response(200) |> Map.fetch!("data")

      # Another device cannot drop it.
      assert ctx.bruno_phone |> delete(~p"/api/e2ee/welcomes/#{id}") |> response(204)

      assert [_still] =
               ctx.bruno_pc
               |> get(~p"/api/e2ee/welcomes")
               |> json_response(200)
               |> Map.fetch!("data")

      assert ctx.bruno_pc |> delete(~p"/api/e2ee/welcomes/#{id}") |> response(204)
      assert ctx.bruno_pc |> get(~p"/api/e2ee/welcomes") |> json_response(200) == %{"data" => []}

      assert [_phone] =
               ctx.bruno_phone
               |> get(~p"/api/e2ee/welcomes")
               |> json_response(200)
               |> Map.fetch!("data")

      assert ctx.bruno_pc |> delete(~p"/api/e2ee/welcomes/nonsense") |> response(204)
    end

    test "is refused when someone in the conversation has no device, and says who",
         %{conn: conn} = ctx do
      carla = insert_user("Carla")
      :ok = Dissonance.DataCase.befriend(ctx.ana, carla)
      {:ok, group} = DirectMessaging.create_group(ctx.ana, [ctx.bruno.id, carla.id])

      refused =
        ctx.ana_pc
        |> post(~p"/api/dm/#{group.id}/e2ee", enable_body([ctx.bruno_pc_id]))
        |> json_response(422)

      assert refused == %{"error" => "members_without_devices", "users" => [carla.id]}
      assert state(ctx.ana_pc, group) == nil

      # Once Carla has an app that can read encrypted messages, it goes through.
      {_carla_pc, carla_pc_id} = device(conn, carla)

      assert ctx.ana_pc
             |> post(
               ~p"/api/dm/#{group.id}/e2ee",
               enable_body([ctx.bruno_pc_id, ctx.bruno_phone_id, carla_pc_id])
             )
             |> json_response(201)
    end

    test "happens once: whoever comes second is told the state and gives way", ctx do
      encrypted(ctx)

      second =
        ctx.bruno_pc
        |> post(
          ~p"/api/dm/#{ctx.conv.id}/e2ee",
          enable_body([ctx.ana_pc_id], %{groupInfo: b64("another group")})
        )
        |> json_response(409)

      assert second["error"] == "conflict"
      assert second["data"]["groupInfo"] == b64("group info 1")
      assert second["data"]["generation"] == 0
    end

    test "is refused for someone outside, an app with no device, and malformed requests",
         %{conn: conn} = ctx do
      {stranger, _id} = device(conn, insert_user("Fora"))
      body = enable_body([ctx.bruno_pc_id, ctx.bruno_phone_id])
      path = ~p"/api/dm/#{ctx.conv.id}/e2ee"

      assert stranger |> post(path, body) |> json_response(403)
      assert stranger |> get(path) |> json_response(403)

      {:ok, {token, _}} = Accounts.create_session(ctx.ana)
      no_device = init_test_session(conn, %{token: token})
      assert no_device |> post(path, body) |> json_response(404) == %{"error" => "no_device"}

      # A device that is not of this conversation's people.
      {_other, outsider_id} = device(conn, insert_user("Outro"))

      assert ctx.ana_pc
             |> post(path, enable_body([ctx.bruno_pc_id, outsider_id]))
             |> json_response(422) ==
               %{"error" => "unknown_devices"}

      for bad <- [
            %{epoch: 0},
            %{epoch: "1"},
            %{generation: -1},
            %{groupInfo: "not base64!"},
            %{groupInfo: b64("")},
            %{welcome: nil},
            %{devices: []},
            %{devices: "all"},
            %{devices: [1, 2]}
          ] do
        assert ctx.ana_pc |> post(path, enable_body([ctx.bruno_pc_id], bad)) |> json_response(422) ==
                 %{"error" => "invalid"},
               inspect(bad)
      end

      # A generation that is not the next one.
      assert ctx.ana_pc
             |> post(path, enable_body([ctx.bruno_pc_id], %{generation: 1}))
             |> json_response(409) ==
               %{"error" => "conflict", "data" => nil}

      assert state(ctx.ana_pc, ctx.conv) == nil
    end

    test "can be reset: a new group for the same conversation", ctx do
      encrypted(ctx)
      message(ctx.ana_pc, ctx.conv, 1)

      reset =
        ctx.bruno_pc
        |> post(
          ~p"/api/dm/#{ctx.conv.id}/e2ee",
          enable_body([ctx.ana_pc_id, ctx.bruno_phone_id], %{
            generation: 1,
            groupInfo: b64("new group"),
            welcome: b64("welcome 2")
          })
        )
        |> json_response(201)
        |> Map.fetch!("data")

      assert reset["generation"] == 1
      assert reset["group"] == "#{ctx.conv.id}:1"
      assert reset["groupInfo"] == b64("new group")
      # The sequence goes on: numbers are never reused in a conversation.
      assert reset["seq"] == 1

      # The old group's welcomes are gone; the new one's are there, for who was added.
      assert [%{"generation" => 1, "seq" => 1, "welcome" => welcome}] =
               ctx.ana_pc
               |> get(~p"/api/e2ee/welcomes")
               |> json_response(200)
               |> Map.fetch!("data")

      assert welcome == b64("welcome 2")
      assert ctx.bruno_pc |> get(~p"/api/e2ee/welcomes") |> json_response(200) == %{"data" => []}

      # What was sent to the old group is refused, and its items are no longer listed.
      refused =
        ctx.ana_pc
        |> send_event(ctx.conv, %{kind: "message", generation: 0, epoch: 1, data: b64("late")})
        |> json_response(409)

      assert refused["error"] == "wrong_epoch"
      assert refused["data"]["generation"] == 1

      assert ctx.ana_pc
             |> get(~p"/api/dm/#{ctx.conv.id}/e2ee/events")
             |> json_response(200)
             |> Map.fetch!("events") == []

      sent =
        ctx.ana_pc
        |> send_event(ctx.conv, %{
          kind: "message",
          generation: 1,
          epoch: 1,
          data: b64("new group")
        })
        |> json_response(201)

      assert sent["data"]["seq"] == 2
    end

    test "the server says it can carry encrypted conversations", %{conn: conn} do
      assert conn |> get(~p"/health") |> json_response(200) |> Map.fetch!("e2ee") == ["mls1"]
    end
  end

  describe "a message" do
    setup :encrypted

    test "is stored as ciphertext and relayed; the server keeps who, when and what it replies to",
         ctx do
      Endpoint.subscribe("dm:#{ctx.conv.id}")
      Endpoint.subscribe("user:#{ctx.bruno.id}")

      {:ok, _} =
        Dissonance.Push.register_token(
          ctx.bruno,
          "fcm-token-bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
        )

      sent = message(ctx.ana_pc, ctx.conv, 1, "ciphertext of hello")
      ana_id = ctx.ana.id
      ana_pc_id = ctx.ana_pc_id

      assert %{
               "seq" => 1,
               "generation" => 0,
               "kind" => "message",
               "epoch" => 1,
               "senderId" => ^ana_id,
               "senderDevice" => ^ana_pc_id,
               "messageId" => message_id,
               "message" => shown
             } = sent

      assert sent["data"] == b64("ciphertext of hello")

      assert %{
               "id" => ^message_id,
               "encrypted" => true,
               "content" => @placeholder,
               "authorId" => ^ana_id,
               "attachments" => []
             } = shown

      # The row has no text at all.
      assert %{content: nil, attachments: [], encrypted: true} =
               DirectMessaging.get_message(message_id)

      # Apps with the conversation open get the item of the sequence, and the old event
      # too, which says it is encrypted.
      assert_receive %{
        event: "e2ee_event",
        payload: %{seq: 1, kind: "message", data: data, message: %{id: ^message_id}}
      }

      assert data == b64("ciphertext of hello")

      assert_receive %{
        event: "new_message",
        payload: %{id: ^message_id, encrypted: true, content: @placeholder}
      }

      # Unread marks and toasts work as before.
      assert_receive %{event: "new_dm", payload: %{message: %{id: ^message_id, encrypted: true}}}

      # The notification says who wrote, not what, and not the line for old apps either.
      assert_received {:push, [%{title: "Ana", body: "Nova mensagem"}]}

      # History and the conversation list, for an app that cannot decrypt.
      history =
        ctx.bruno_pc
        |> get(~p"/api/dm/#{ctx.conv.id}/messages")
        |> json_response(200)
        |> Map.fetch!("messages")

      assert [%{"id" => ^message_id, "encrypted" => true, "content" => @placeholder}] = history

      [listed] = ctx.bruno_pc |> get(~p"/api/dm") |> json_response(200) |> Map.fetch!("data")

      assert %{"id" => ^message_id, "encrypted" => true, "content" => @placeholder} =
               listed["lastMessage"]

      # A reply points at a message of this conversation.
      reply =
        ctx.bruno_pc
        |> send_event(ctx.conv, %{
          kind: "message",
          generation: 0,
          epoch: 1,
          data: b64("re"),
          replyToId: message_id
        })
        |> json_response(201)

      assert reply["data"]["message"]["replyToId"] == message_id

      {:ok, elsewhere} =
        DirectMessaging.create_group(ctx.ana, [
          ctx.bruno.id,
          insert_user("Carla")
          |> tap(&Dissonance.DataCase.befriend(ctx.ana, &1))
          |> Map.fetch!(:id)
        ])

      {:ok, other} =
        DirectMessaging.create_message(elsewhere.id, ctx.ana, %{content: "em outro lugar"})

      assert ctx.bruno_pc
             |> send_event(ctx.conv, %{
               kind: "message",
               generation: 0,
               epoch: 1,
               data: b64("re"),
               replyToId: other.id
             })
             |> json_response(422)
             |> Map.has_key?("errors")
    end

    test "in plain text is refused: nothing goes in the clear in an encrypted conversation",
         ctx do
      assert ctx.ana_pc
             |> post(~p"/api/dm/#{ctx.conv.id}/messages", %{content: "em claro"})
             |> json_response(422) ==
               %{"error" => "encrypted"}

      assert DirectMessaging.create_message(ctx.conv.id, ctx.ana, %{content: "em claro"}) ==
               {:error, :encrypted}

      assert DirectMessaging.list_messages(ctx.conv.id).messages == []
    end

    test "written before encryption stays as it was, and cannot be edited as an encrypted one", %{
      conn: conn
    } do
      {ana, bruno} = {insert_user("Ana"), insert_user("Bruno")}
      :ok = Dissonance.DataCase.befriend(ana, bruno)
      {:ok, conv} = DirectMessaging.open_conversation(ana.id, bruno.id)
      {:ok, old} = DirectMessaging.create_message(conv.id, ana, %{content: "de antes"})
      {ana_pc, _} = device(conn, ana)
      {_bruno_pc, bruno_pc_id} = device(conn, bruno)

      ana_pc
      |> post(~p"/api/dm/#{conv.id}/e2ee", enable_body([bruno_pc_id]))
      |> json_response(201)

      assert %{content: "de antes", encrypted: false} = DirectMessaging.get_message(old.id)

      assert ana_pc
             |> send_event(conv, %{
               kind: "edit",
               generation: 0,
               epoch: 1,
               data: b64("x"),
               messageId: old.id
             })
             |> json_response(404)
    end

    test "is edited by its author only, through the sequence", ctx do
      Endpoint.subscribe("dm:#{ctx.conv.id}")
      %{"messageId" => message_id} = message(ctx.ana_pc, ctx.conv, 1)

      edit = fn conn, id ->
        send_event(conn, ctx.conv, %{
          kind: "edit",
          generation: 0,
          epoch: 1,
          data: b64("edited"),
          messageId: id
        })
      end

      assert edit.(ctx.bruno_pc, message_id) |> json_response(403) == %{"error" => "not_author"}
      assert edit.(ctx.ana_pc, Ecto.UUID.generate()) |> json_response(404)
      assert edit.(ctx.ana_pc, "nonsense") |> json_response(404)
      assert DirectMessaging.get_message(message_id).edited_at == nil

      edited = edit.(ctx.ana_pc, message_id) |> json_response(201) |> Map.fetch!("data")

      assert %{"seq" => 2, "kind" => "edit", "messageId" => ^message_id, "message" => nil} =
               edited

      assert edited["data"] == b64("edited")
      assert DirectMessaging.get_message(message_id).edited_at

      assert_receive %{
        event: "e2ee_event",
        payload: %{seq: 2, kind: "edit", messageId: ^message_id}
      }

      # The plain edit of before does not apply to it.
      assert DirectMessaging.edit_message(DirectMessaging.get_message(message_id), %{
               content: "em claro"
             }) == {:error, :encrypted}
    end

    test "that is deleted loses its ciphertext, and so do its edits", ctx do
      %{"messageId" => message_id} = message(ctx.ana_pc, ctx.conv, 1)

      ctx.ana_pc
      |> send_event(ctx.conv, %{
        kind: "edit",
        generation: 0,
        epoch: 1,
        data: b64("edited"),
        messageId: message_id
      })
      |> json_response(201)

      kept = message(ctx.bruno_pc, ctx.conv, 1, "another")

      {:ok, _} = DirectMessaging.soft_delete_message(DirectMessaging.get_message(message_id))

      events =
        ctx.bruno_pc
        |> get(~p"/api/dm/#{ctx.conv.id}/e2ee/events")
        |> json_response(200)
        |> Map.fetch!("events")

      assert [
               %{"seq" => 1, "data" => nil, "message" => deleted},
               %{"seq" => 2, "kind" => "edit", "data" => nil},
               third
             ] = events

      assert %{"deleted" => true, "content" => "[deleted]"} = deleted
      assert third["data"] == kept["data"]
      assert Repo.aggregate(from(e in Event, where: not is_nil(e.data)), :count) == 1
    end

    test "is not accepted from someone who is no longer a friend, but their devices can still leave",
         ctx do
      {:ok, _} = Friendships.remove_friend(ctx.ana, ctx.bruno.id)

      assert ctx.ana_pc
             |> send_event(ctx.conv, %{kind: "message", generation: 0, epoch: 1, data: b64("x")})
             |> json_response(403) ==
               %{"error" => "not_friends"}

      assert ctx.ana_pc
             |> send_event(ctx.conv, %{
               kind: "proposal",
               generation: 0,
               epoch: 1,
               data: b64("leave")
             })
             |> json_response(201)

      assert commit(ctx.bruno_pc, ctx.conv, 1) |> json_response(201)
    end
  end

  describe "the sequence" do
    setup :encrypted

    test "numbers everything in one order, and is read after any point", ctx do
      message(ctx.ana_pc, ctx.conv, 1, "m1")
      message(ctx.bruno_pc, ctx.conv, 1, "m2")

      assert ctx.bruno_phone
             |> send_event(ctx.conv, %{kind: "proposal", generation: 0, epoch: 1, data: b64("p")})
             |> json_response(201)

      assert commit(ctx.ana_pc, ctx.conv, 1) |> json_response(201)
      message(ctx.ana_pc, ctx.conv, 2, "m3")

      read = fn conn, query ->
        conn |> get(~p"/api/dm/#{ctx.conv.id}/e2ee/events?#{query}") |> json_response(200)
      end

      all = read.(ctx.bruno_phone, %{})

      assert Enum.map(all["events"], &{&1["seq"], &1["kind"], &1["epoch"]}) ==
               [
                 {1, "message", 1},
                 {2, "message", 1},
                 {3, "proposal", 1},
                 {4, "commit", 1},
                 {5, "message", 2}
               ]

      assert all["hasMore"] == false
      assert %{"epoch" => 2, "seq" => 5, "generation" => 0} = all["state"]
      refute Map.has_key?(all["state"], "groupInfo")

      assert Enum.map(all["events"], & &1["senderDevice"]) == [
               ctx.ana_pc_id,
               ctx.bruno_pc_id,
               ctx.bruno_phone_id,
               ctx.ana_pc_id,
               ctx.ana_pc_id
             ]

      # A device that already has the first two.
      assert read.(ctx.bruno_phone, %{after: 2})["events"] |> Enum.map(& &1["seq"]) == [3, 4, 5]
      assert read.(ctx.bruno_phone, %{after: 5})["events"] == []

      # In pages.
      page = read.(ctx.bruno_phone, %{limit: 2})
      assert Enum.map(page["events"], & &1["seq"]) == [1, 2]
      assert page["hasMore"] == true
      assert read.(ctx.bruno_phone, %{after: 4, limit: 2})["hasMore"] == false

      assert ctx.bruno_phone
             |> get(~p"/api/dm/#{ctx.conv.id}/e2ee/events?after=x")
             |> json_response(422)
    end

    test "accepts only what was made in the current epoch", ctx do
      message(ctx.ana_pc, ctx.conv, 1)

      for {epoch, generation} <- [{0, 0}, {2, 0}, {1, 1}], kind <- ["message", "proposal"] do
        refused =
          ctx.ana_pc
          |> send_event(ctx.conv, %{
            kind: kind,
            generation: generation,
            epoch: epoch,
            data: b64("x")
          })
          |> json_response(409)

        assert refused["error"] == "wrong_epoch"
        # The answer says where the conversation is, so the app can catch up.
        assert %{"epoch" => 1, "seq" => 1, "generation" => 0, "protocol" => "mls1"} =
                 refused["data"]

        refute Map.has_key?(refused["data"], "groupInfo")
      end

      # Nothing was numbered by the refusals.
      assert state(ctx.ana_pc, ctx.conv)["seq"] == 1
      assert Repo.aggregate(Event, :count) == 1
      assert length(DirectMessaging.list_messages(ctx.conv.id).messages) == 1
    end

    test "takes one commit per epoch: the first starts the next, the second catches up", ctx do
      Endpoint.subscribe("dm:#{ctx.conv.id}")

      won = commit(ctx.ana_pc, ctx.conv, 1) |> json_response(201) |> Map.fetch!("data")
      assert %{"seq" => 1, "kind" => "commit", "epoch" => 1} = won
      assert_receive %{event: "e2ee_event", payload: %{seq: 1, kind: "commit"}}

      lost = commit(ctx.bruno_pc, ctx.conv, 1) |> json_response(409)
      assert lost["error"] == "wrong_epoch"
      assert %{"epoch" => 2, "seq" => 1} = lost["data"]

      # The group information is the winner's, for the next new device.
      assert %{"epoch" => 2, "groupInfo" => info} = state(ctx.bruno_pc, ctx.conv)
      assert info == b64("info after 1")

      # A message encrypted before the commit is refused: nobody could read it any more.
      assert ctx.bruno_pc
             |> send_event(ctx.conv, %{
               kind: "message",
               generation: 0,
               epoch: 1,
               data: b64("late")
             })
             |> json_response(409)

      # Bruno applied the winner's commit and makes his again, in epoch 2.
      assert commit(ctx.bruno_pc, ctx.conv, 2) |> json_response(201) |> get_in(["data", "seq"]) ==
               2

      assert state(ctx.ana_pc, ctx.conv)["epoch"] == 3
      assert message(ctx.ana_pc, ctx.conv, 3)["seq"] == 3
    end

    test "a commit that adds devices leaves them a welcome that says where to read from",
         %{conn: conn} = ctx do
      message(ctx.ana_pc, ctx.conv, 1)
      {ana_laptop, ana_laptop_id} = device(conn, ctx.ana)
      Endpoint.subscribe("user:#{ctx.ana.id}")

      added =
        commit(ctx.bruno_pc, ctx.conv, 1, %{
          welcome: b64("welcome for the laptop"),
          devices: [ana_laptop_id]
        })
        |> json_response(201)

      assert added["data"]["seq"] == 2
      conv_id = ctx.conv.id

      assert_receive %{
        event: "e2ee_welcome",
        payload: %{conversationId: ^conv_id, device: ^ana_laptop_id}
      }

      # Earlier welcomes are still there for who has not taken them.
      assert [%{"seq" => 2, "generation" => 0, "welcome" => welcome}] =
               ana_laptop
               |> get(~p"/api/e2ee/welcomes")
               |> json_response(200)
               |> Map.fetch!("data")

      assert welcome == b64("welcome for the laptop")

      assert [%{"seq" => 0}] =
               ctx.bruno_phone
               |> get(~p"/api/e2ee/welcomes")
               |> json_response(200)
               |> Map.fetch!("data")
    end

    test "refuses a malformed item and changes nothing", %{conn: conn} = ctx do
      {_outsider, outsider_id} = device(conn, insert_user("Outro"))
      base = %{generation: 0, epoch: 1, data: b64("x")}

      bad = [
        %{kind: "reaction"},
        %{kind: nil},
        %{kind: "message", data: "not base64!"},
        %{kind: "message", data: b64("")},
        %{kind: "message", data: b64(:crypto.strong_rand_bytes(72 * 1024 + 1))},
        %{kind: "message", epoch: "1"},
        %{kind: "message", generation: nil},
        # A commit says the group information of the epoch it starts.
        %{kind: "commit"},
        %{kind: "commit", groupInfo: "not base64!"},
        # A welcome and who it is for go together.
        %{kind: "commit", groupInfo: b64("i"), welcome: b64("w")},
        %{kind: "commit", groupInfo: b64("i"), devices: [ctx.bruno_phone_id]},
        %{kind: "commit", groupInfo: b64("i"), welcome: b64("w"), devices: "all"}
      ]

      for body <- bad do
        assert ctx.ana_pc |> send_event(ctx.conv, Map.merge(base, body)) |> json_response(422) ==
                 %{"error" => "invalid"},
               inspect(body)
      end

      assert ctx.ana_pc
             |> send_event(
               ctx.conv,
               Map.merge(base, %{
                 kind: "commit",
                 groupInfo: b64("i"),
                 welcome: b64("w"),
                 devices: [outsider_id]
               })
             )
             |> json_response(422) == %{"error" => "unknown_devices"}

      assert %{"epoch" => 1, "seq" => 0, "groupInfo" => info} = state(ctx.ana_pc, ctx.conv)
      assert info == b64("group info 1")
      assert Repo.aggregate(Event, :count) == 0
      assert Repo.aggregate(Welcome, :count) == 2
    end

    test "is closed to who is not in the conversation, and needs a device to write",
         %{conn: conn} = ctx do
      message(ctx.ana_pc, ctx.conv, 1)
      {stranger, _} = device(conn, insert_user("Fora"))

      assert stranger |> get(~p"/api/dm/#{ctx.conv.id}/e2ee/events") |> json_response(403)

      assert stranger
             |> send_event(ctx.conv, %{kind: "message", generation: 0, epoch: 1, data: b64("x")})
             |> json_response(403)

      {:ok, {token, _}} = Accounts.create_session(ctx.bruno)
      no_device = init_test_session(conn, %{token: token})

      assert no_device
             |> send_event(ctx.conv, %{kind: "message", generation: 0, epoch: 1, data: b64("x")})
             |> json_response(404) == %{"error" => "no_device"}

      assert no_device |> get(~p"/api/e2ee/welcomes") |> json_response(404) == %{
               "error" => "no_device"
             }

      # Reading needs no device: an app decides what to do with what it cannot decrypt.
      assert no_device |> get(~p"/api/dm/#{ctx.conv.id}/e2ee/events") |> json_response(200)
    end

    test "someone removed from a group stops seeing its sequence and its welcomes",
         %{conn: conn} = ctx do
      carla = insert_user("Carla")
      :ok = Dissonance.DataCase.befriend(ctx.ana, carla)
      {carla_pc, carla_pc_id} = device(conn, carla)
      {:ok, group} = DirectMessaging.create_group(ctx.ana, [ctx.bruno.id, carla.id])

      ctx.ana_pc
      |> post(
        ~p"/api/dm/#{group.id}/e2ee",
        enable_body([ctx.bruno_pc_id, ctx.bruno_phone_id, carla_pc_id])
      )
      |> json_response(201)

      assert [_] =
               carla_pc |> get(~p"/api/e2ee/welcomes") |> json_response(200) |> Map.fetch!("data")

      {:ok, _} = DirectMessaging.remove_member(group.id, ctx.ana, carla.id)

      assert carla_pc |> get(~p"/api/e2ee/welcomes") |> json_response(200) == %{"data" => []}
      assert carla_pc |> get(~p"/api/dm/#{group.id}/e2ee/events") |> json_response(403)
      assert carla_pc |> get(~p"/api/dm/#{group.id}/e2ee") |> json_response(403)
    end
  end

  describe "a conversation that is not encrypted" do
    test "has no sequence", ctx do
      assert ctx.ana_pc |> get(~p"/api/dm/#{ctx.conv.id}/e2ee/events") |> json_response(409) == %{
               "error" => "not_encrypted"
             }

      assert ctx.ana_pc
             |> send_event(ctx.conv, %{kind: "message", generation: 0, epoch: 0, data: b64("x")})
             |> json_response(409) ==
               %{"error" => "not_encrypted"}

      # And works as it always did.
      assert ctx.ana_pc
             |> post(~p"/api/dm/#{ctx.conv.id}/messages", %{content: "em claro"})
             |> json_response(201)
    end
  end

  test "a reminder on an encrypted message keeps which message it is, not its text", ctx do
    encrypted(ctx)
    %{"messageId" => message_id} = message(ctx.ana_pc, ctx.conv, 1)
    soon = DateTime.utc_now() |> DateTime.add(3600, :second) |> DateTime.to_iso8601()

    assert {:ok, reminder} =
             Dissonance.Reminders.create_reminder(ctx.bruno, %{
               "scope" => "dm",
               "message_id" => message_id,
               "remind_at" => soon
             })

    assert reminder.message_id == message_id
    # Empty, not the line for old apps and not "(attachment)".
    assert reminder.preview in [nil, ""]
    assert reminder.author_name == "Ana"
  end

  test "a poll is not created in an encrypted conversation: it would be stored in the clear",
       ctx do
    poll = %{
      "scope" => "dm",
      "channel_id" => ctx.conv.id,
      "title" => "Onde?",
      "options" => ["aqui", "lá"]
    }

    assert {:ok, _} = Dissonance.Polls.create_poll(ctx.ana, poll)

    encrypted(ctx)
    assert Dissonance.Polls.create_poll(ctx.ana, poll) == {:error, :encrypted}

    assert ctx.ana_pc |> post(~p"/api/polls", poll) |> json_response(409) == %{
             "error" => "encrypted"
           }

    assert Conversations.encrypted?(ctx.conv.id)
    refute Conversations.encrypted?("nonsense")
  end
end
