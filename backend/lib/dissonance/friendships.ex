defmodule Dissonance.Friendships do
  @moduledoc """
  The Friendships context.

  Handles friend requests, acceptance, removals, and status queries.
  """

  import Ecto.Query, warn: false
  alias Dissonance.Repo
  alias Dissonance.Accounts.User
  alias Dissonance.PresenceStatus
  alias Dissonance.Friendships.Friendship

  # ---------------------------------------------------------------------------
  # Queries
  # ---------------------------------------------------------------------------

  @doc """
  Lists all accepted friends for the given user, returning a list of User structs.
  """
  def list_friends(%User{id: user_id}) do
    # Friends where user was requester
    requester_friends =
      Repo.all(
        from f in Friendship,
          where: f.requester_id == ^user_id and f.status == "accepted",
          join: u in User,
          on: u.id == f.addressee_id,
          select: %{
            id: u.id,
            username: u.username,
            displayName: u.display_name,
            avatarUrl: u.avatar_url,
            status: u.status,
            allowNudges: u.allow_nudges,
            friendshipId: f.id,
            since: f.updated_at
          }
      )

    # Friends where user was addressee
    addressee_friends =
      Repo.all(
        from f in Friendship,
          where: f.addressee_id == ^user_id and f.status == "accepted",
          join: u in User,
          on: u.id == f.requester_id,
          select: %{
            id: u.id,
            username: u.username,
            displayName: u.display_name,
            avatarUrl: u.avatar_url,
            status: u.status,
            allowNudges: u.allow_nudges,
            friendshipId: f.id,
            since: f.updated_at
          }
      )

    (requester_friends ++ addressee_friends)
    |> Enum.map(fn friend -> %{friend | status: PresenceStatus.shared(friend.id)} end)
    |> Enum.sort_by(& &1.displayName)
  end

  @doc """
  Lists pending friend requests for the given user.
  Returns `%{incoming: [...], outgoing: [...]}`.
  """
  def list_pending_requests(%User{id: user_id}) do
    incoming =
      Repo.all(
        from f in Friendship,
          where: f.addressee_id == ^user_id and f.status == "pending",
          join: u in User,
          on: u.id == f.requester_id,
          select: %{
            id: f.id,
            status: f.status,
            insertedAt: f.inserted_at,
            user: %{
              id: u.id,
              username: u.username,
              displayName: u.display_name,
              avatarUrl: u.avatar_url,
              status: u.status
            }
          }
      )

    outgoing =
      Repo.all(
        from f in Friendship,
          where: f.requester_id == ^user_id and f.status == "pending",
          join: u in User,
          on: u.id == f.addressee_id,
          select: %{
            id: f.id,
            status: f.status,
            insertedAt: f.inserted_at,
            user: %{
              id: u.id,
              username: u.username,
              displayName: u.display_name,
              avatarUrl: u.avatar_url,
              status: u.status
            }
          }
      )

    visible = Dissonance.PresenceVisibility.visible_ids(user_id)
    share = &share_status(&1, visible)
    %{incoming: Enum.map(incoming, share), outgoing: Enum.map(outgoing, share)}
  end

  # Other people get the live status, never the stored preference (see PresenceStatus.shared/1),
  # and only when they could see it anyway: a request alone doesn't show someone's status.
  defp share_status(%{user: user} = request, visible),
    do: %{request | user: %{user | status: PresenceStatus.shared(user.id, visible)}}

  @doc "Finds a friendship between two users in either direction."
  def get_friendship(user_a_id, user_b_id) do
    Repo.one(
      from f in Friendship,
        where:
          (f.requester_id == ^user_a_id and f.addressee_id == ^user_b_id) or
            (f.requester_id == ^user_b_id and f.addressee_id == ^user_a_id)
    )
  end

  @doc "Returns true if two users are accepted friends."
  def friends?(user_a_id, user_b_id) do
    Repo.exists?(
      from f in Friendship,
        where:
          ((f.requester_id == ^user_a_id and f.addressee_id == ^user_b_id) or
             (f.requester_id == ^user_b_id and f.addressee_id == ^user_a_id)) and
            f.status == "accepted"
    )
  end

  # ---------------------------------------------------------------------------
  # Mutations
  # ---------------------------------------------------------------------------

  @doc """
  Sends a friend request from `requester` to a target user (found by id,
  username or federated address).
  """
  def send_request(%User{} = requester, target) when is_binary(target) do
    target = String.trim(target)

    # Someone on another instance (`name@domain`, docs/federation.md section 8).
    case Dissonance.Federation.Friends.address(target) do
      nil -> send_local_request(requester, target)
      address -> Dissonance.Federation.Friends.request(requester, address)
    end
  end

  defp send_local_request(requester, target) do
    target_user =
      cond do
        # "@name" / "name" → username; UUID → id. Not by e-mail: "not found" against a sent
        # request told anyone whether an address had an account here (as POST /api/dm did).
        String.contains?(String.trim_leading(target, "@"), "@") ->
          nil

        match?({:ok, _}, Ecto.UUID.cast(target)) ->
          Repo.get(User, target)

        true ->
          Repo.get_by(User, username: target |> String.trim_leading("@") |> String.downcase())
      end

    case target_user do
      nil ->
        {:error, :user_not_found}

      %User{id: target_id} when target_id == requester.id ->
        {:error, :cannot_friend_self}

      %User{} = addressee ->
        request_between(requester, addressee)
    end
  end

  # Friends see each other's presence (PresenceVisibility); tell both sides' connections.
  defp visibility_changed({:ok, %Friendship{requester_id: a, addressee_id: b}} = result) do
    Dissonance.PresenceVisibility.changed([a, b])
    result
  end

  defp visibility_changed(other), do: other

  @doc """
  `requester` asks `addressee` (both account rows here; either may be a person from another
  instance, `Dissonance.Federation.Friends`). Blocks refuse it; a request the other one had
  already sent is accepted.
  """
  def request_between(%User{id: req_id}, %User{id: add_id}) do
    existing = get_friendship(req_id, add_id)

    # Either one blocked the other: refused like any other refusal (it doesn't say why).
    case if(Dissonance.Blocks.between?(req_id, add_id), do: :blocked, else: existing) do
      :blocked ->
        {:error, :blocked}

      nil ->
        %Friendship{}
        |> Friendship.changeset(%{
          requester_id: req_id,
          addressee_id: add_id,
          status: "pending"
        })
        |> Repo.insert()

      %Friendship{status: "accepted"} ->
        {:error, :already_friends}

      %Friendship{status: "blocked"} ->
        {:error, :blocked}

      %Friendship{status: "pending", requester_id: ^req_id} ->
        {:error, :already_sent}

      %Friendship{status: "pending", requester_id: ^add_id} = pending ->
        # The other user already sent a request — automatically accept it!
        pending
        |> Friendship.changeset(%{status: "accepted"})
        |> Repo.update()
        |> visibility_changed()
    end
  end

  @doc """
  Accepts an incoming friend request. Only the addressee can accept.
  """
  def accept_request(%User{id: user_id}, friendship_id) do
    case Repo.get(Friendship, friendship_id) do
      nil ->
        {:error, :not_found}

      %Friendship{addressee_id: ^user_id, status: "pending"} = friendship ->
        friendship
        |> Friendship.changeset(%{status: "accepted"})
        |> Repo.update()
        |> visibility_changed()

      %Friendship{status: "accepted"} ->
        {:error, :already_friends}

      _ ->
        {:error, :forbidden}
    end
  end

  @doc """
  Declines or cancels a friend request. Either party can decline/cancel while pending.
  """
  def decline_request(%User{id: user_id}, friendship_id) do
    case Repo.get(Friendship, friendship_id) do
      nil ->
        {:error, :not_found}

      %Friendship{requester_id: ^user_id, status: "pending"} = friendship ->
        Repo.delete(friendship)

      %Friendship{addressee_id: ^user_id, status: "pending"} = friendship ->
        Repo.delete(friendship)

      _ ->
        {:error, :forbidden}
    end
  end

  @doc """
  Removes an existing friendship (or declines/deletes request) between two users.
  """
  def remove_friend(%User{id: user_id}, target_user_or_friendship_id) do
    friendship =
      case Repo.get(Friendship, target_user_or_friendship_id) do
        %Friendship{} = f -> f
        nil -> get_friendship(user_id, target_user_or_friendship_id)
      end

    case friendship do
      nil ->
        {:error, :not_found}

      %Friendship{requester_id: req, addressee_id: add} = f
      when req == user_id or add == user_id ->
        f |> Repo.delete() |> visibility_changed()

      _ ->
        {:error, :forbidden}
    end
  end
end
