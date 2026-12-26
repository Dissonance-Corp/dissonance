defmodule Dissonance.Blocks do
  @moduledoc """
  Blocking. Someone blocked:

    * can't send you a friend request, nor you to them (`between?/2` checks both ways; the
      refusal is the generic one, so it doesn't tell them they were blocked);
    * stops being your friend: the friendship, or a pending request, ends at once -- and with
      it the DMs and nudges, which need a friendship;
    * still shares servers with you: the clients collapse their messages there
      ("Mensagem bloqueada — mostrar").

  Unblocking doesn't bring the friendship back.
  """
  import Ecto.Query

  alias Dissonance.Repo
  alias Dissonance.Accounts.User
  alias Dissonance.Blocks.Block
  alias Dissonance.Friendships.Friendship

  @doc """
  `blocker` blocks the user `blocked_id`. Returns `{:ok, ended}` where `ended` is the
  friendship or request that ended (or nil), so the caller can tell both clients.
  `{:error, :self | :not_found}`.
  """
  def block(%User{id: blocker_id}, blocked_id) do
    cond do
      blocker_id == blocked_id ->
        {:error, :self}

      is_nil(Repo.get(User, blocked_id)) ->
        {:error, :not_found}

      true ->
        Repo.transaction(fn ->
          Repo.insert!(%Block{blocker_id: blocker_id, blocked_id: blocked_id},
            on_conflict: :nothing
          )

          ended =
            Repo.one(
              from(f in Friendship,
                where:
                  (f.requester_id == ^blocker_id and f.addressee_id == ^blocked_id) or
                    (f.requester_id == ^blocked_id and f.addressee_id == ^blocker_id)
              )
            )

          if ended, do: Repo.delete!(ended)
          ended
        end)
        |> tap(fn
          {:ok, %Friendship{}} -> Dissonance.PresenceVisibility.changed([blocker_id, blocked_id])
          _ -> :ok
        end)
    end
  end

  @doc "`blocker` unblocks `blocked_id` (nothing to undo: `:ok` too)."
  def unblock(%User{id: blocker_id}, blocked_id) do
    Repo.delete_all(
      from(b in Block, where: b.blocker_id == ^blocker_id and b.blocked_id == ^blocked_id)
    )

    :ok
  end

  @doc "Whether either of the two blocked the other."
  def between?(a, b) when is_binary(a) and is_binary(b) do
    Repo.exists?(
      from(x in Block,
        where:
          (x.blocker_id == ^a and x.blocked_id == ^b) or
            (x.blocker_id == ^b and x.blocked_id == ^a)
      )
    )
  end

  def between?(_, _), do: false

  @doc """
  `user_ids` without the ones who blocked `author_id`: who hears about something the author
  did in a shared server (a message's unread mark, mention and push, a call starting).
  """
  def without_blockers(user_ids, author_id) when is_list(user_ids) and is_binary(author_id) do
    blockers =
      from(b in Block,
        where: b.blocked_id == ^author_id and b.blocker_id in ^user_ids,
        select: b.blocker_id
      )
      |> Repo.all()
      |> MapSet.new()

    Enum.reject(user_ids, &MapSet.member?(blockers, &1))
  end

  @doc "Who `user` blocked, newest first, with their names and avatars (Settings › Blocked)."
  def list(%User{id: blocker_id}) do
    from(b in Block,
      join: u in assoc(b, :blocked),
      where: b.blocker_id == ^blocker_id,
      order_by: [desc: b.inserted_at],
      select: %{user: u, blocked_at: b.inserted_at}
    )
    |> Repo.all()
  end
end
