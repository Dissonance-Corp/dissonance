defmodule Dissonance.Federation.GroupAdds do
  @moduledoc """
  Who added whom to a group, signed by the adder's home instance (docs/federation.md 9.2).

  A follower keeps its own people in a group only as friends of whoever added them. The hub
  says who that was, and for one of its own people its word is all there is. For someone of a
  **third** instance it is not: a hub that knew of a friend of theirs elsewhere could name
  that friend as the adder and put them in any group. So the adder's own instance, the only
  one that saw them do it, signs it with its instance key:

      {"v": 1, "domain": "c.example", "by": "<the adder's id there>", "conversation": "<group>",
       "users": [{"domain", "id"}, …], "at": <unix seconds>}

  The signature covers `"dissonance-federation group add v1" || 0x00 || <those exact bytes>`,
  and it travels as `{"add": <base64url of the bytes>, "key": <key id>, "signature":
  <base64url>}`: from the adder's instance to the hub with the request, and from the hub,
  unchanged, to every follower with the group. A follower takes one of its people added by
  someone of a third instance only when their home signed that it was them, in that group.
  """

  alias Dissonance.Federation
  alias Dissonance.Federation.{Keys, Peers}

  @label "dissonance-federation group add v1"
  # As long as the hub keeps trying to deliver the group (`Outbox`: 7 days), and an hour: a
  # follower that was away must still take it. A follower that drops its copy remembers the
  # hub and who left for that long (`DirectGroups`): no other instance hosts that group there,
  # and a statement from before someone left doesn't bring them back.
  @max_age 7 * 86_400 + 3600
  @max_future 60

  def max_age, do: @max_age

  @doc """
  The signed statement that `by_id`, one of this instance's people, adds `refs` (people as
  `DirectGroups.ref/1` names them) to the group `conversation_id`. `opts` (for tests and the
  cases): `domain`, `signer` (`{key_id, fun}`), `now`.
  """
  def sign(conversation_id, by_id, refs, opts \\ []) do
    {key_id, sign} = Keyword.get_lazy(opts, :signer, &Keys.signer/0)
    now = Keyword.get_lazy(opts, :now, fn -> System.os_time(:second) end)

    add =
      Jason.encode!(%{
        "v" => 1,
        "domain" => Keyword.get_lazy(opts, :domain, &Federation.domain/0),
        "by" => by_id,
        "conversation" => conversation_id,
        "users" =>
          refs
          |> Enum.map(&Map.take(&1, ["domain", "id"]))
          |> Enum.sort_by(&{&1["domain"], &1["id"]}),
        "at" => now
      })

    %{"add" => b64(add), "key" => key_id, "signature" => b64(sign.(message(add)))}
  end

  @doc """
  Checks a statement that `by` of `domain` added people to the group `conversation_id`: made
  by `domain`'s key, about that person and that group, recent. `{:ok, [{domain, id}], at}`
  (who they added, as their homes name them, and when) or `{:error, reason}`. `opts` (for the
  cases): `now`, and `key`, a function from a key id to `{:ok, public_key}`.
  """
  def verify(signed, domain, by, conversation_id, opts \\ [])

  def verify(
        %{"add" => add, "key" => key_id, "signature" => signature},
        domain,
        by,
        conversation_id,
        opts
      )
      when is_binary(add) and is_binary(key_id) and is_binary(signature) and is_binary(domain) and
             is_binary(by) do
    now = Keyword.get_lazy(opts, :now, fn -> System.os_time(:second) end)
    key = Keyword.get(opts, :key, &Peers.public_key(domain, &1))

    with {:ok, add} <- Base.url_decode64(add, padding: false),
         {:ok, signature} <- Base.url_decode64(signature, padding: false),
         {:ok, public} <- key.(key_id),
         true <- Keys.valid?(message(add), signature, public) || {:error, :bad_signature},
         {:ok,
          %{
            "v" => 1,
            "domain" => ^domain,
            "by" => ^by,
            "conversation" => ^conversation_id,
            "at" => at,
            "users" => users
          }}
         when is_integer(at) and is_list(users) <- Jason.decode(add),
         true <- (at > now - @max_age and at <= now + @max_future) || {:error, :stale} do
      {:ok,
       for(
         %{"domain" => d, "id" => id} when is_binary(d) and is_binary(id) <- users,
         do: {d, id}
       ), at}
    else
      {:error, reason} when is_atom(reason) -> {:error, reason}
      _ -> {:error, :invalid}
    end
  end

  def verify(_signed, _domain, _by, _conversation_id, _opts), do: {:error, :unsigned}

  defp message(add), do: @label <> <<0>> <> add

  defp b64(bytes), do: Base.url_encode64(bytes, padding: false)
end
