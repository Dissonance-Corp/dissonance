defmodule Dissonance.DirectMessaging.Conversation do
  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  @max_name 64

  schema "direct_conversations" do
    # "direct": two people, one conversation per pair. "group": up to
    # `DirectMessaging.max_group_members/0` people, with a name, an icon and an owner.
    field :kind, :string, default: "direct"
    field :name, :string
    field :icon_url, :string

    # End-to-end encryption (`Dissonance.E2ee.Conversations`), never cast from a request:
    # the protocol once it is on, which group it is (a reset starts another), the group's
    # epoch, the last number of the conversation's sequence, and the group's public
    # information.
    field :e2ee, :string
    field :e2ee_generation, :integer, default: 0
    field :e2ee_epoch, :integer, default: 0
    field :e2ee_seq, :integer, default: 0
    field :e2ee_group_info, :binary
    field :e2ee_since, :utc_datetime
    # A conversation hosted by another instance, mirrored here (docs/federation.md 9.2): that
    # instance's domain. nil: hosted here.
    field :hub_domain, :string

    belongs_to :owner, Dissonance.Accounts.User
    has_many :members, Dissonance.DirectMessaging.ConversationMember
    has_many :users, through: [:members, :user]
    has_many :messages, Dissonance.DirectMessaging.DirectMessage

    timestamps(updated_at: false)
  end

  def changeset(conversation, attrs \\ %{}) do
    conversation
    |> cast(attrs, [])
  end

  @doc "The longest name a group can have."
  def max_name, do: @max_name

  @doc """
  A group's name, icon and owner. The name is optional (blank clears it); the icon must be
  a picture uploaded to this server, so a group can't point everyone's app at another site.
  """
  def group_changeset(conversation, attrs) do
    conversation
    |> cast(attrs, [:name, :icon_url, :owner_id])
    |> put_change(:kind, "group")
    |> update_change(:name, &blank_to_nil/1)
    |> update_change(:icon_url, &blank_to_nil/1)
    |> validate_length(:name, max: @max_name)
    |> validate_format(:icon_url, ~r{\A/uploads/[A-Za-z0-9._-]+\z},
      message: "must be a picture uploaded to this server"
    )
  end

  defp blank_to_nil(nil), do: nil

  defp blank_to_nil(text) when is_binary(text) do
    case String.trim(text) do
      "" -> nil
      trimmed -> trimmed
    end
  end
end
