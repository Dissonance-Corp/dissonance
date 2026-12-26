defmodule Dissonance.E2ee.OrderingTest do
  @moduledoc """
  The two ordering rules of an encrypted conversation (docs/e2ee.md §4.3), with senders
  that really run at the same time.

  The other tests run inside one database transaction, where nothing is concurrent. Here
  every sender has its own connection and commits for real, so the rows are created
  outside the test sandbox and deleted at the end.
  """
  use ExUnit.Case, async: false

  import Ecto.Query

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.{DirectMessaging, E2ee, Repo}
  alias Dissonance.DirectMessaging.Conversation
  alias Dissonance.E2ee.{Conversations, Event}

  # Runs `fun` in a process of its own, on a real connection (no sandbox).
  defp unboxed(fun) do
    task = Task.async(fn -> Ecto.Adapters.SQL.Sandbox.unboxed_run(Repo, fun) end)
    Task.await(task, 30_000)
  end

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "#{name}_#{n}@ordering.test",
      google_sub: "ordering_#{name}_#{n}",
      display_name: name
    })
    |> Repo.insert!()
  end

  defp device_of(user) do
    {:ok, {_token, session}} = Accounts.create_session(user)
    {:ok, device} = E2ee.register_device(user, session.id, :crypto.strong_rand_bytes(32))
    device
  end

  setup do
    ctx =
      unboxed(fn ->
        {ana, bruno} = {insert_user("ana"), insert_user("bruno")}
        {:ok, request} = Dissonance.Friendships.send_request(ana, bruno.id)
        {:ok, _} = Dissonance.Friendships.accept_request(bruno, request.id)
        {:ok, conv} = DirectMessaging.open_conversation(ana.id, bruno.id)
        {ana_pc, bruno_pc} = {device_of(ana), device_of(bruno)}

        {:ok, _} =
          Conversations.enable(conv.id, ana_pc, %{
            generation: 0,
            epoch: 1,
            group_info: "info",
            welcome: "welcome",
            devices: [bruno_pc.id]
          })

        %{ana: ana, bruno: bruno, conv: conv, ana_pc: ana_pc, bruno_pc: bruno_pc}
      end)

    on_exit(fn ->
      unboxed(fn ->
        Repo.delete_all(from c in Conversation, where: c.id == ^ctx.conv.id)
        Repo.delete_all(from u in User, where: u.id in ^[ctx.ana.id, ctx.bruno.id])
      end)
    end)

    ctx
  end

  # `count` senders at once, alternating between the two people.
  defp at_once(ctx, count, kind, attrs) do
    1..count
    |> Enum.map(fn i ->
      {user, device} =
        if rem(i, 2) == 0, do: {ctx.ana, ctx.ana_pc}, else: {ctx.bruno, ctx.bruno_pc}

      Task.async(fn ->
        Ecto.Adapters.SQL.Sandbox.unboxed_run(Repo, fn ->
          Conversations.append(
            ctx.conv.id,
            user,
            device,
            kind,
            Map.put(attrs, :data, "#{kind} #{i}")
          )
        end)
      end)
    end)
    |> Task.await_many(30_000)
  end

  test "messages sent at the same moment each get their own number, with none missing", ctx do
    results = at_once(ctx, 24, "message", %{generation: 0, epoch: 1})

    seqs = Enum.map(results, fn {:ok, %{event: event}} -> event.seq end)
    assert Enum.sort(seqs) == Enum.to_list(1..24)

    unboxed(fn ->
      assert Repo.get!(Conversation, ctx.conv.id).e2ee_seq == 24

      stored =
        Repo.all(
          from e in Event,
            where: e.conversation_id == ^ctx.conv.id,
            order_by: e.seq,
            select: {e.seq, e.data}
        )

      assert Enum.map(stored, &elem(&1, 0)) == Enum.to_list(1..24)
      # Each number holds what its sender was told it holds.
      for {:ok, %{event: event}} <- results, do: assert({event.seq, event.data} in stored)
      assert length(DirectMessaging.list_messages(ctx.conv.id, limit: 100).messages) == 24
    end)
  end

  test "of commits made at the same moment for one epoch, exactly one is accepted", ctx do
    results = at_once(ctx, 12, "commit", %{generation: 0, epoch: 1, group_info: "next"})

    assert [{:ok, %{event: won}}] = Enum.filter(results, &match?({:ok, _}, &1))
    assert won.seq == 1

    # The others are told where the conversation is now: one epoch ahead.
    lost = results -- [{:ok, %{event: won, welcomes: []}}]
    assert length(lost) == 11
    for result <- lost, do: assert({:error, {:wrong_epoch, %{epoch: 2, seq: 1}}} = result)

    unboxed(fn ->
      assert %{e2ee_epoch: 2, e2ee_seq: 1, e2ee_group_info: "next"} =
               Repo.get!(Conversation, ctx.conv.id)

      assert Repo.aggregate(from(e in Event, where: e.conversation_id == ^ctx.conv.id), :count) ==
               1
    end)
  end

  test "a commit and messages racing: every message is before the commit or refused", ctx do
    tasks =
      for i <- 1..20 do
        Task.async(fn ->
          Ecto.Adapters.SQL.Sandbox.unboxed_run(Repo, fn ->
            if i == 10 do
              {:commit,
               Conversations.append(ctx.conv.id, ctx.ana, ctx.ana_pc, "commit", %{
                 generation: 0,
                 epoch: 1,
                 data: "c",
                 group_info: "next"
               })}
            else
              {:message,
               Conversations.append(ctx.conv.id, ctx.bruno, ctx.bruno_pc, "message", %{
                 generation: 0,
                 epoch: 1,
                 data: "m #{i}"
               })}
            end
          end)
        end)
      end

    results = Task.await_many(tasks, 30_000)
    assert [{:commit, {:ok, %{event: commit}}}] = Enum.filter(results, &match?({:commit, _}, &1))

    for {:message, result} <- results do
      case result do
        # Accepted: it was numbered before the commit, so every device reads it first.
        {:ok, %{event: event}} -> assert event.seq < commit.seq
        # Refused: it reached the server after the commit, in an epoch that had passed.
        other -> assert {:error, {:wrong_epoch, %{epoch: 2}}} = other
      end
    end

    unboxed(fn ->
      events =
        Repo.all(
          from e in Event,
            where: e.conversation_id == ^ctx.conv.id,
            order_by: e.seq,
            select: {e.seq, e.kind}
        )

      assert Enum.map(events, &elem(&1, 0)) == Enum.to_list(1..length(events))
      # Nothing made in epoch 1 comes after the commit that ended it.
      assert List.last(events) == {commit.seq, "commit"}
    end)
  end
end
