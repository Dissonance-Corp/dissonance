defmodule Dissonance.FocusModeTest do
  use Dissonance.DataCase, async: true

  alias Dissonance.Accounts.User
  alias Dissonance.{Channels, FocusMode, Messaging, Servers}

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "focus_#{n}@example.com",
      google_sub: "focus_sub_#{n}",
      display_name: name
    })
    |> Repo.insert!()
  end

  defp setup_server(owner) do
    {:ok, server} = Servers.create_server(owner, %{name: "Focus Server"})
    {server, hd(Channels.list_channels(server))}
  end

  defp join(server, user) do
    {:ok, _} = Servers.add_member(server, user)
    :ok
  end

  defp post(channel, author, content) do
    {:ok, message} =
      Messaging.create_message(%{content: content, channel_id: channel.id, author_id: author.id})

    message
  end

  # Make "muted_at" old enough that messages created now are "after" it.
  defp mute_in_the_past(user, channel) do
    {:ok, _} = FocusMode.mute(user, channel.id)
    past = DateTime.utc_now() |> DateTime.add(-3600, :second) |> DateTime.truncate(:second)

    Repo.update_all(
      from(m in Dissonance.FocusMode.ChannelMute,
        where: m.user_id == ^user.id and m.channel_id == ^channel.id
      ),
      set: [muted_at: past]
    )
  end

  setup do
    ana = insert_user("Ana")
    bruno = insert_user("Bruno")
    carla = insert_user("Carla")
    {server, channel} = setup_server(ana)
    join(server, bruno)
    join(server, carla)

    %{ana: ana, bruno: bruno, carla: carla, server: server, channel: channel}
  end

  describe "whole servers" do
    defp told(ctx, content) do
      FocusMode.notify_recipients([ctx.bruno.id, ctx.carla.id], ctx.channel.id, content)
    end

    test "a silenced server tells nobody who silenced it, until it ends", ctx do
      assert {:ok, setting} = FocusMode.mute_server(ctx.bruno, ctx.server.id, 60)
      assert %{muted: true, level: "all"} = FocusMode.serialize_server(setting)
      assert told(ctx, "oi @Bruno") == [ctx.carla.id]

      # Again: how long changes, since when doesn't.
      assert {:ok, again} = FocusMode.mute_server(ctx.bruno, ctx.server.id)
      assert again.muted_at == setting.muted_at
      assert again.muted_until == nil

      past = DateTime.utc_now() |> DateTime.add(-5, :second) |> DateTime.truncate(:second)
      again |> Ecto.Changeset.change(muted_until: past) |> Repo.update!()
      assert told(ctx, "oi") == [ctx.bruno.id, ctx.carla.id]
      assert [%{muted_until: ^past} = ended] = FocusMode.list_servers(ctx.bruno)
      assert %{muted: false, mutedUntil: nil} = FocusMode.serialize_server(ended)

      assert {:ok, _} = FocusMode.mute_server(ctx.bruno, ctx.server.id)
      assert {:ok, %{muted_at: nil}} = FocusMode.unmute_server(ctx.bruno, ctx.server.id)
      assert told(ctx, "oi") == [ctx.bruno.id, ctx.carla.id]
    end

    test "the server's level is its channels', unless they have their own", ctx do
      assert {:ok, _} = FocusMode.update_server(ctx.bruno, ctx.server.id, %{"level" => "mentions"})
      assert told(ctx, "oi") == [ctx.carla.id]
      assert told(ctx, "oi @Bruno") == [ctx.bruno.id, ctx.carla.id]
      assert told(ctx, "oi @everyone") == [ctx.bruno.id, ctx.carla.id]

      # "all" for one channel, over the server's.
      assert {:ok, "all"} = FocusMode.set_level(ctx.bruno, ctx.channel.id, "all")
      assert told(ctx, "oi") == [ctx.bruno.id, ctx.carla.id]
      assert [%{level: "all"}] = FocusMode.list_levels(ctx.bruno)

      assert {:ok, _} = FocusMode.update_server(ctx.bruno, ctx.server.id, %{"level" => "none"})
      assert told(ctx, "oi") == [ctx.bruno.id, ctx.carla.id]
      assert {:ok, "none"} = FocusMode.set_level(ctx.bruno, ctx.channel.id, "none")
      assert told(ctx, "oi @Bruno") == [ctx.carla.id]
    end

    test "@everyone can be a plain message", ctx do
      assert {:ok, _} =
               FocusMode.update_server(ctx.bruno, ctx.server.id, %{
                 "level" => "mentions",
                 "suppress_everyone" => true
               })

      assert told(ctx, "oi @everyone") == [ctx.carla.id]
      assert told(ctx, "oi @here e @Bruno") == [ctx.bruno.id, ctx.carla.id]

      suppressed = FocusMode.everyone_suppressed([ctx.bruno.id, ctx.carla.id], ctx.channel.id)
      assert suppressed == MapSet.new([ctx.bruno.id])
      refute FocusMode.mentioned?("@everyone", ctx.bruno, suppressed)
      assert FocusMode.mentioned?("@everyone", ctx.carla, suppressed)
    end

    test "counts nothing unread where it says nothing", ctx do
      post(ctx.channel, ctx.ana, "oi")
      unread = fn -> Dissonance.ServerActivity.for_user(ctx.bruno).unread end
      past = DateTime.utc_now() |> DateTime.add(-3600, :second) |> DateTime.truncate(:second)

      Repo.update_all(from(m in Dissonance.Servers.ServerMember, where: m.user_id == ^ctx.bruno.id),
        set: [joined_at: past]
      )

      assert [%{count: 1}] = unread.()
      {:ok, _} = FocusMode.mute_server(ctx.bruno, ctx.server.id, 60)
      assert unread.() == []
      {:ok, _} = FocusMode.unmute_server(ctx.bruno, ctx.server.id)
      assert [%{count: 1}] = unread.()
      {:ok, _} = FocusMode.update_server(ctx.bruno, ctx.server.id, %{"level" => "mentions"})
      assert unread.() == []
      {:ok, _} = FocusMode.set_level(ctx.bruno, ctx.channel.id, "all")
      assert [%{count: 1}] = unread.()
    end

    test "only for members, and only known levels", ctx do
      outsider = insert_user("Fora")
      assert {:error, :not_found} = FocusMode.mute_server(outsider, ctx.server.id)
      assert {:error, :not_found} = FocusMode.update_server(outsider, "x", %{})
      assert {:error, :invalid} = FocusMode.update_server(ctx.bruno, ctx.server.id, %{"level" => "x"})
      assert FocusMode.list_servers(ctx.bruno) == []
    end
  end

  describe "mute/unmute" do
    test "mutes idempotently and lists only the caller's mutes", ctx do
      assert {:ok, %{muted_at: %DateTime{}, muted_until: nil}} = FocusMode.mute(ctx.bruno, ctx.channel.id)
      assert {:ok, %{muted_at: %DateTime{}}} = FocusMode.mute(ctx.bruno, ctx.channel.id)

      assert [%{channel_id: id}] = FocusMode.list_muted(ctx.bruno)
      assert id == ctx.channel.id
      assert FocusMode.list_muted(ctx.carla) == []
    end

    test "unmute removes the mute and is idempotent", ctx do
      {:ok, _} = FocusMode.mute(ctx.bruno, ctx.channel.id)
      assert :ok = FocusMode.unmute(ctx.bruno, ctx.channel.id)
      assert :ok = FocusMode.unmute(ctx.bruno, ctx.channel.id)
      assert FocusMode.list_muted(ctx.bruno) == []
    end

    test "unmute with garbage id does not crash", ctx do
      assert :ok = FocusMode.unmute(ctx.bruno, "not-a-uuid")
    end

    test "a non-member cannot mute (and learns nothing)", ctx do
      outsider = insert_user("Outsider")
      assert {:error, :not_found} = FocusMode.mute(outsider, ctx.channel.id)
      assert {:error, :not_found} = FocusMode.mute(outsider, Ecto.UUID.generate())
      assert {:error, :not_found} = FocusMode.mute(outsider, "nope")
    end

    test "reject_muted removes only users who muted that channel", ctx do
      {:ok, _} = FocusMode.mute(ctx.bruno, ctx.channel.id)
      other = Channels.list_channels(ctx.server) |> hd()

      assert FocusMode.reject_muted([ctx.bruno.id, ctx.carla.id], ctx.channel.id) == [ctx.carla.id]
      assert FocusMode.reject_muted([], ctx.channel.id) == []
      assert other.id == ctx.channel.id
    end

    test "a timed silence has an end, and muting again changes it", ctx do
      assert {:ok, %{muted_until: %DateTime{} = until}} = FocusMode.mute(ctx.bruno, ctx.channel.id, 60)
      assert DateTime.diff(until, DateTime.utc_now()) in 3500..3600

      assert {:ok, %{muted_until: nil}} = FocusMode.mute(ctx.bruno, ctx.channel.id)
      assert [%{muted_until: nil}] = FocusMode.list_muted(ctx.bruno)
    end

    test "a silence that already ended no longer counts", ctx do
      {:ok, _} = FocusMode.mute(ctx.bruno, ctx.channel.id, 60)
      past = DateTime.utc_now() |> DateTime.add(-60, :second) |> DateTime.truncate(:second)

      Repo.update_all(
        from(m in Dissonance.FocusMode.ChannelMute, where: m.user_id == ^ctx.bruno.id),
        set: [muted_until: past]
      )

      assert FocusMode.list_muted(ctx.bruno) == []
      assert FocusMode.reject_muted([ctx.bruno.id], ctx.channel.id) == [ctx.bruno.id]
    end
  end

  describe "notification levels" do
    test "\"none\" and \"mentions\" are stored; \"all\" clears the choice", ctx do
      assert {:ok, "mentions"} = FocusMode.set_level(ctx.bruno, ctx.channel.id, "mentions")
      assert {:ok, "none"} = FocusMode.set_level(ctx.bruno, ctx.channel.id, "none")
      assert [%{level: "none"}] = FocusMode.list_levels(ctx.bruno)

      assert {:ok, "all"} = FocusMode.set_level(ctx.bruno, ctx.channel.id, "all")
      assert FocusMode.list_levels(ctx.bruno) == []
    end

    test "rejects unknown levels and channels the user cannot see", ctx do
      assert {:error, :invalid} = FocusMode.set_level(ctx.bruno, ctx.channel.id, "loud")
      outsider = insert_user("Outsider")
      assert {:error, :not_found} = FocusMode.set_level(outsider, ctx.channel.id, "none")
    end

    test "notify_recipients drops \"none\", and \"mentions\" unless mentioned", ctx do
      {:ok, _} = FocusMode.set_level(ctx.bruno, ctx.channel.id, "mentions")
      {:ok, _} = FocusMode.set_level(ctx.carla, ctx.channel.id, "none")
      ids = [ctx.bruno.id, ctx.carla.id]

      assert FocusMode.notify_recipients(ids, ctx.channel.id, "oi pessoal") == []
      assert FocusMode.notify_recipients(ids, ctx.channel.id, "@Bruno olha isso") == [ctx.bruno.id]
      assert FocusMode.notify_recipients(ids, ctx.channel.id, "@everyone reunião") == [ctx.bruno.id]
      assert FocusMode.notify_recipients([], ctx.channel.id, "oi") == []
    end

    test "\"mentions\" also accepts the first name and the username", ctx do
      full = insert_user("Raul Sousa")
      join(ctx.server, full)
      {:ok, _} = FocusMode.set_level(full, ctx.channel.id, "mentions")
      Repo.update_all(from(u in User, where: u.id == ^full.id), set: [username: "raulsousa"])

      ids = [full.id]
      channel = ctx.channel.id

      # What people type on a phone, without picking from the suggestions.
      assert FocusMode.notify_recipients(ids, channel, "@Raul iau") == ids
      assert FocusMode.notify_recipients(ids, channel, "oi @raul!") == ids
      assert FocusMode.notify_recipients(ids, channel, "@Raul Sousa olha") == ids
      assert FocusMode.notify_recipients(ids, channel, "@raulsousa olha") == ids

      # Not a mention: another word, a longer name, or no "@" at the start of the word.
      assert FocusMode.notify_recipients(ids, channel, "Raul iau") == []
      assert FocusMode.notify_recipients(ids, channel, "@Raulzito iau") == []
      assert FocusMode.notify_recipients(ids, channel, "mail@raul.com") == []
      assert FocusMode.notify_recipients(ids, channel, "@Sousa iau") == []
    end
  end

  describe "summary/2" do
    test "is not available unless the channel is muted", ctx do
      assert {:error, :not_found} = FocusMode.summary(ctx.bruno, ctx.channel.id)
    end

    test "is not available to non-members", ctx do
      outsider = insert_user("Outsider")
      assert {:error, :not_found} = FocusMode.summary(outsider, ctx.channel.id)
    end

    test "counts messages from others, ranks authors, extracts links and mentions", ctx do
      mute_in_the_past(ctx.bruno, ctx.channel)

      post(ctx.channel, ctx.ana, "bom dia")
      post(ctx.channel, ctx.ana, "veja https://example.com/a, e https://example.com/b.")
      post(ctx.channel, ctx.carla, "oi @Bruno você viu?")
      post(ctx.channel, ctx.carla, "aviso geral @everyone")
      # Own messages are not part of the summary.
      post(ctx.channel, ctx.bruno, "mensagem minha https://own.example.com")

      assert {:ok, summary} = FocusMode.summary(ctx.bruno, ctx.channel.id)

      assert summary.total == 4
      assert summary.truncated == false

      assert [%{authorName: "Ana", count: 2}, %{authorName: "Carla", count: 2}] = summary.authors

      urls = Enum.map(summary.links, & &1.url)
      assert urls == ["https://example.com/a", "https://example.com/b"]

      kinds = Enum.map(summary.mentions, & &1.kind) |> Enum.sort()
      assert kinds == ["everyone", "user"]
    end

    test "the summary counts a first-name mention too", ctx do
      full = insert_user("Raul Sousa")
      join(ctx.server, full)
      mute_in_the_past(full, ctx.channel)
      post(ctx.channel, ctx.ana, "@Raul iau")

      assert {:ok, %{mentions: [%{kind: "user"}]}} = FocusMode.summary(full, ctx.channel.id)
    end

    test "does not treat a longer name as a mention of the user", ctx do
      mute_in_the_past(ctx.bruno, ctx.channel)
      post(ctx.channel, ctx.ana, "falei com @Brunorama ontem")

      assert {:ok, %{mentions: []}} = FocusMode.summary(ctx.bruno, ctx.channel.id)
    end

    test "a display name with regex characters is matched literally", ctx do
      odd = insert_user("a.b+(c")
      join(ctx.server, odd)
      mute_in_the_past(odd, ctx.channel)

      post(ctx.channel, ctx.ana, "oi @aXb+(c")
      post(ctx.channel, ctx.ana, "oi @a.b+(c !")

      assert {:ok, %{mentions: [%{kind: "user"}]}} = FocusMode.summary(odd, ctx.channel.id)
    end

    test "ignores deleted messages", ctx do
      mute_in_the_past(ctx.bruno, ctx.channel)
      msg = post(ctx.channel, ctx.ana, "apagada")
      {:ok, _} = Messaging.soft_delete_message(msg)

      assert {:ok, %{total: 0}} = FocusMode.summary(ctx.bruno, ctx.channel.id)
    end

    test "starts from the last read position when it is newer than the mute", ctx do
      mute_in_the_past(ctx.bruno, ctx.channel)
      first = post(ctx.channel, ctx.ana, "antes de ler")

      Messaging.mark_read(ctx.channel.id, ctx.bruno.id, first.id)

      # Pretend the read happened in the future so the next message is "older".
      future = DateTime.utc_now() |> DateTime.add(3600, :second) |> DateTime.truncate(:second)

      Repo.update_all(
        from(r in Dissonance.Messaging.ReadState,
          where: r.user_id == ^ctx.bruno.id and r.channel_id == ^ctx.channel.id
        ),
        set: [last_read_at: future]
      )

      post(ctx.channel, ctx.ana, "depois")
      assert {:ok, %{total: 0}} = FocusMode.summary(ctx.bruno, ctx.channel.id)
    end

    test "is isolated per user", ctx do
      mute_in_the_past(ctx.bruno, ctx.channel)
      post(ctx.channel, ctx.ana, "olá")

      assert {:ok, %{total: 1}} = FocusMode.summary(ctx.bruno, ctx.channel.id)
      assert {:error, :not_found} = FocusMode.summary(ctx.carla, ctx.channel.id)
    end
  end
end
