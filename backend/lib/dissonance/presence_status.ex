defmodule Dissonance.PresenceStatus do
  @moduledoc """
  The rules that turn what a user *chose* into what everybody *sees*.

  Three different things, never mixed:

    * **Preference**: the status the user picked by hand (`online`, `away`, `dnd`,
      `invisible`). It is the only one stored in the database (`users.status`).
    * **Activity**: whether each connection of the user is idle (reported by the client's
      activity detector). It is per connection, temporary and never stored.
    * **Connection**: whether the user has a connection at all. That is `Presence`
      itself: no tracked connection means offline.

  The status shown to others (the *effective* status) is computed here, on the server:
  only a preference of `online` is moved by activity (to `away`, when every connection
  is idle). Any other preference wins over activity, always.

  Preference changes are announced on a per-user PubSub topic so every connection of the
  same user (tabs, phone + computer) follows. The message carries no status: receivers
  read the preference from the database, so a late or reordered message can never bring
  an old value back.
  """

  @preferences ~w(online away dnd invisible)
  @pubsub Dissonance.PubSub

  def preferences, do: @preferences

  @doc """
  Validates a status sent by a client. `offline` is not something to choose: asking for
  it means "appear offline", which is `invisible`. Returns `nil` for anything else.
  """
  def normalize(status) when status in @preferences, do: status
  def normalize("offline"), do: "invisible"
  def normalize(_), do: nil

  @doc """
  The stored preference of a user. Anything that is not a real choice (the old `offline`
  default, a missing value) means they never chose: available.
  """
  def preference(%{status: status}) when status in @preferences, do: status
  def preference(_user), do: "online"

  @doc """
  The status others see, from the preference and the idle flag of every connection of
  the user (this one included).
  """
  def effective("online", idle_flags) when is_list(idle_flags) do
    if idle_flags != [] and Enum.all?(idle_flags, &(&1 == true)), do: "away", else: "online"
  end

  def effective(preference, _idle_flags) when preference in @preferences, do: preference
  def effective(_preference, _idle_flags), do: "online"

  # ---------------------------------------------------------------------------
  # Synchronization between the connections of one user
  # ---------------------------------------------------------------------------

  def topic(user_id), do: "user_presence:#{user_id}"

  def subscribe(user_id), do: Phoenix.PubSub.subscribe(@pubsub, topic(user_id))

  @doc "Tells every connection of the user that the stored preference changed."
  def broadcast_preference_changed(user_id) do
    Phoenix.PubSub.broadcast(@pubsub, topic(user_id), {:status_preference_changed, user_id})
  end

  @doc "Tells the *other* connections of the user (not `from`) to recompute their status."
  def broadcast_peers(user_id, from, message) when is_pid(from) do
    Phoenix.PubSub.broadcast_from(@pubsub, from, topic(user_id), message)
  end

  # ---------------------------------------------------------------------------
  # What other users may be told
  # ---------------------------------------------------------------------------

  @doc """
  The live status of a user for payloads other people receive (friends, DMs): what
  presence says, with `invisible` shown as `offline`. The stored preference must never
  be sent to others: it is not a connection state and it would reveal invisible users.
  """
  def shared(user_id) do
    case DissonanceWeb.Presence.get_user_presence(user_id).status do
      "invisible" -> "offline"
      status -> status
    end
  end

  @doc """
  `shared/1`, but `offline` when `user_id` is not in `visible` (the viewer's
  `Dissonance.PresenceVisibility.visible_ids/1`): no friendship and no server in common.
  """
  def shared(user_id, %MapSet{} = visible) do
    if MapSet.member?(visible, to_string(user_id)), do: shared(user_id), else: "offline"
  end
end
