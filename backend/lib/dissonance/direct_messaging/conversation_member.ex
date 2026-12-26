defmodule Dissonance.DirectMessaging.ConversationMember do
  use Ecto.Schema
  import Ecto.Changeset

  @primary_key false
  schema "direct_conversation_members" do
    belongs_to :conversation, Dissonance.DirectMessaging.Conversation,
      primary_key: true,
      type: :binary_id

    belongs_to :user, Dissonance.Accounts.User, primary_key: true, type: :binary_id

    # Since when this person is in the conversation (who has been in a group longest).
    field :inserted_at, :utc_datetime_usec, autogenerate: {DateTime, :utc_now, []}
  end

  def changeset(member, attrs) do
    member
    |> cast(attrs, [:conversation_id, :user_id])
    |> validate_required([:conversation_id, :user_id])
    |> unique_constraint([:conversation_id, :user_id],
      name: :direct_conversation_members_conversation_id_user_id_index
    )
  end
end
