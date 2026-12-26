defmodule Dissonance.Federation.Friends do
  @moduledoc """
  Friends across instances (docs/federation.md section 8), between the two home instances, on
  behalf of their people.

    * **Look up:** "is there a `bruno` here?" by exact username only
      (`GET /api/federation/v1/users/:username`, signed). The answer is the person's card, or
      "not found", which is also what someone who turned off requests from other instances
      looks like.
    * **Request:** `ana` asks for `bruno@b.example`. Her instance keeps a card of bruno (an
      account row, `Dissonance.Federation.Cards`), records the pending friendship as for anyone,
      and queues `friend.request` to bruno's instance, which does the same on its side.
    * **Accept, remove:** each instance updates its side, and tells the other
      (`friend.accept`, `friend.remove`).
    * **Declining and blocking say nothing.** To the other side, a declined request is one that
      was never answered.

  Direct messages with a friend from another instance come with step 7; until then they are
  refused (`Dissonance.DirectMessaging`).
  """

  alias Dissonance.{Friendships, Repo}
  alias Dissonance.Accounts.User
  alias Dissonance.Federation
  alias Dissonance.Federation.{Cards, Client, Outbox, Peers}
  alias Dissonance.Friendships.Friendship

  @doc """
  `{name, domain}` when `target` is the address of someone on another instance this one talks
  to (`name@domain`), else nil. An address of an instance it doesn't talk to is not one: it is
  looked up as an e-mail, as before.
  """
  def address(target) when is_binary(target) do
    with true <- Federation.enabled?(),
         [name, domain] <-
           target
           |> String.trim()
           |> String.trim_leading("@")
           |> String.downcase()
           |> String.split("@"),
         true <- Regex.match?(~r/\A[a-z0-9_.]{3,32}\z/, name),
         {:ok, domain} <- Federation.normalize_domain(domain),
         true <- domain != Federation.domain() and Peers.allowed?(domain) do
      {name, domain}
    else
      _ -> nil
    end
  end

  def address(_), do: nil

  @doc """
  `requester` asks `name` of `domain` to be friends. `{:ok, friendship}` (pending, or accepted
  when they had already asked) or the errors of `Friendships.send_request/2`
  (`:user_not_found` when there is nobody to ask there).
  """
  def request(%User{} = requester, {name, domain}) do
    cond do
      User.guest?(requester) or is_nil(requester.username) ->
        {:error, :user_not_found}

      true ->
        with {:ok, person} <- lookup(domain, name),
             {:ok, card} <- Cards.upsert(domain, person),
             {:ok, %Friendship{} = friendship} <- Friendships.request_between(requester, card) do
          Cards.copy_avatar(card, person["avatar"])
          kind = if friendship.status == "accepted", do: "friend.accept", else: "friend.request"
          Outbox.enqueue(domain, kind, %{"from" => Cards.person(requester), "to" => person["id"]})
          {:ok, friendship}
        else
          {:error, :not_found} -> {:error, :user_not_found}
          {:error, :invalid} -> {:error, :user_not_found}
          {:error, _} = error -> error
        end
    end
  end

  # Asks the other instance who `name` is.
  defp lookup(domain, name) do
    case Client.request(domain, "GET", "/api/federation/v1/users/" <> name) do
      {:ok, 200, %{"id" => _} = person} -> {:ok, person}
      {:ok, _status, _} -> {:error, :not_found}
      {:error, _} -> {:error, :not_found}
    end
  end

  @doc """
  Answers another instance's look-up: one of this instance's own people with that exact
  username, who takes requests from other instances. nil otherwise.
  """
  def lookup_local(username) when is_binary(username) do
    case Repo.get_by(User, username: String.downcase(username)) do
      %User{home_domain: nil, suspended_at: nil, federated_requests: true} = user ->
        Cards.person(user)

      _ ->
        nil
    end
  end

  @doc """
  After a local accept or removal: when the other person is from another instance, it is told.
  (Declining says nothing, and neither does a block.)
  """
  def accepted(%Friendship{} = friendship), do: tell(friendship, "friend.accept")
  def removed(%Friendship{} = friendship), do: tell(friendship, "friend.remove")

  defp tell(%Friendship{requester_id: a, addressee_id: b}, kind) do
    with [local, remote] <- local_and_remote(a, b) do
      Outbox.enqueue(remote.home_domain, kind, %{
        "from" => Cards.person(local),
        "to" => remote.home_user_id
      })
    end

    :ok
  end

  defp local_and_remote(a, b) do
    case {Repo.get(User, a), Repo.get(User, b)} do
      {%User{home_domain: nil} = local, %User{home_domain: d} = remote} when is_binary(d) ->
        [local, remote]

      {%User{home_domain: d} = remote, %User{home_domain: nil} = local} when is_binary(d) ->
        [local, remote]

      _ ->
        nil
    end
  end

  # ---------------------------------------------------------------------------
  # What other instances deliver (Dissonance.Federation.Inbox)
  # ---------------------------------------------------------------------------

  @doc false
  # friend.request: someone of `domain` asks one of this instance's people.
  def handle_request(domain, %{"from" => from, "to" => to}) when is_binary(to) do
    # Counted per (instance, person asked) before any card is made: a card per request would
    # make a limit per card limit nothing.
    with :ok <-
           Dissonance.RateLimit.check(:federation_friend_request, domain <> ">" <> to)
           |> limited(),
         %User{home_domain: nil, federated_requests: true} = target <- Repo.get(User, to),
         {:ok, card} <- Cards.upsert(domain, from) do
      Cards.copy_avatar(card, from["avatar"])

      case Friendships.request_between(card, target) do
        {:ok, %Friendship{status: "accepted"} = f} ->
          # The local person had already asked: now they are friends, on both sides.
          broadcast_accepted(f)

          Outbox.enqueue(domain, "friend.accept", %{
            "from" => Cards.person(target),
            "to" => from["id"]
          })

        {:ok, %Friendship{} = f} ->
          DissonanceWeb.Endpoint.broadcast("user:#{target.id}", "friend_request_received", %{
            id: f.id,
            requesterId: f.requester_id,
            status: f.status
          })

          Dissonance.Inbox.push(
            [target.id],
            "friend_request",
            Map.put(Dissonance.Inbox.person(f.requester_id), :friendshipId, f.id)
          )

        # Blocked, already friends, already asked: nothing to say back.
        {:error, _} ->
          :ok
      end
    end

    :ok
  end

  def handle_request(_domain, _body), do: {:error, :invalid}

  @doc false
  # friend.accept: the person of `domain` accepted (or had asked too). Only a request the local
  # person made: the other side can't accept its own request for them.
  def handle_accept(domain, %{"from" => %{"id" => account}, "to" => to})
      when is_binary(account) and is_binary(to) do
    with %User{} = card <- Cards.get(domain, account),
         %Friendship{status: "pending", requester_id: ^to} = f <-
           Friendships.get_friendship(to, card.id),
         false <- Dissonance.Blocks.between?(to, card.id),
         {:ok, f} <- f |> Friendship.changeset(%{status: "accepted"}) |> Repo.update() do
      Dissonance.PresenceVisibility.changed([f.requester_id, f.addressee_id])
      broadcast_accepted(f)
    end

    :ok
  end

  def handle_accept(_domain, _body), do: {:error, :invalid}

  @doc false
  # friend.remove: the person of `domain` ended the friendship (or withdrew the request).
  def handle_remove(domain, %{"from" => %{"id" => account}, "to" => to})
      when is_binary(account) and is_binary(to) do
    with %User{} = card <- Cards.get(domain, account),
         %Friendship{} = f <- Friendships.get_friendship(to, card.id),
         {:ok, f} <- Repo.delete(f) do
      Dissonance.PresenceVisibility.changed([f.requester_id, f.addressee_id])
      DissonanceWeb.Endpoint.broadcast("user:#{f.requester_id}", "friend_removed", %{id: f.id})
      DissonanceWeb.Endpoint.broadcast("user:#{f.addressee_id}", "friend_removed", %{id: f.id})
    end

    :ok
  end

  def handle_remove(_domain, _body), do: {:error, :invalid}

  defp broadcast_accepted(%Friendship{} = f) do
    DissonanceWeb.Endpoint.broadcast("user:#{f.requester_id}", "friend_request_accepted", %{
      id: f.id,
      friendId: f.addressee_id
    })

    DissonanceWeb.Endpoint.broadcast("user:#{f.addressee_id}", "friend_request_accepted", %{
      id: f.id,
      friendId: f.requester_id
    })
  end

  defp limited(:ok), do: :ok
  defp limited({:error, _}), do: :limited
end
