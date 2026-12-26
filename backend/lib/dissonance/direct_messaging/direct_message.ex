defmodule Dissonance.DirectMessaging.DirectMessage do
  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "direct_messages" do
    field :content, :string
    field :attachments, {:array, :map}, default: []
    field :edited_at, :utc_datetime
    field :deleted, :boolean, default: false
    field :pinned, :boolean, default: false
    # Link previews (Dissonance.LinkPreviews): set by the server only, never cast.
    field :embeds, {:array, :map}, default: []
    field :embeds_suppressed, :boolean, default: false
    # "default" for a message; otherwise a line about the group, written by the server
    # (`system_changeset/2`): who was added or removed, who left, the new name.
    field :kind, :string, default: "default"
    field :meta, :map, default: %{}
    # An end-to-end encrypted message: its text is ciphertext in the conversation's
    # sequence (`Dissonance.E2ee.Event`), and `content` stays empty. Its `attachments` are
    # encrypted files the server holds without knowing what they are
    # (`Dissonance.E2ee.Attachments`).
    field :encrypted, :boolean, default: false

    belongs_to :conversation, Dissonance.DirectMessaging.Conversation
    belongs_to :author, Dissonance.Accounts.User
    belongs_to :reply_to, __MODULE__

    timestamps(updated_at: false)
  end

  @required ~w(conversation_id author_id)a
  @optional ~w(content attachments edited_at deleted pinned reply_to_id)a

  def changeset(message, attrs) do
    message
    |> cast(attrs, @required ++ @optional)
    |> validate_required(@required)
    |> assoc_constraint(:reply_to)
    |> update_change(:attachments, &Enum.map(&1, fn att -> clean_attachment(att) end))
    |> validate_change(:attachments, &validate_attachments/2)
    |> validate_content_or_attachments(attrs)
  end

  @doc """
  An attachment in the one shape every client reads: `id`, `url`, `filename`, `size`,
  `contentType`, `width`, `height`. DM attachments are kept as the map the client sent, and
  the web sent `contentType` and `content_type` together (plus `progress`): the native app
  read the duplicate as an error and could not load the conversation. Applied when saving
  and again when serving, so messages saved before are fixed too.
  """
  def clean_attachment(att) when is_map(att) do
    get = fn key -> Map.get(att, key) || Map.get(att, String.to_atom(key)) end

    %{
      "id" => get.("id"),
      "url" => get.("url"),
      "filename" => get.("filename"),
      "size" => get.("size"),
      "contentType" => get.("contentType") || get.("content_type"),
      "width" => get.("width"),
      "height" => get.("height")
    }
  end

  def clean_attachment(_), do: %{}

  # The same rules as a channel's attachments (`Dissonance.Messaging.Attachment`): a file the
  # server stored (`/uploads/<name>`), of an accepted type and within its size limit.
  defp validate_attachments(:attachments, attachments) do
    if Enum.all?(attachments, &valid_attachment?/1),
      do: [],
      else: [attachments: "must be files uploaded to this server"]
  end

  defp valid_attachment?(%{
         "url" => url,
         "filename" => name,
         "size" => size,
         "contentType" => type
       }) do
    is_binary(url) and Regex.match?(~r{\A/uploads/(a/)?[A-Za-z0-9._-]+\z}, url) and
      is_binary(name) and String.length(name) in 1..255 and
      type in Dissonance.Messaging.Attachment.allowed_content_types() and
      is_integer(size) and size > 0 and size <= Dissonance.UploadLimits.max_bytes_for(type)
  end

  defp valid_attachment?(_), do: false

  defp validate_content_or_attachments(changeset, attrs) do
    content = get_field(changeset, :content)

    attachments =
      Map.get(attrs, :attachments) || Map.get(attrs, "attachments") ||
        get_field(changeset, :attachments) || []

    has_content = content && String.trim(content) != ""
    has_attachments = is_list(attachments) && length(attachments) > 0

    cond do
      has_content ->
        validate_length(changeset, :content, min: 1, max: 4000)

      has_attachments ->
        changeset

      true ->
        validate_required(changeset, [:content])
    end
  end

  @doc """
  An end-to-end encrypted message: the server knows who sent it, when, what it replies
  to and which encrypted files it holds (`attachments`, already checked by
  `Dissonance.E2ee.Attachments`). Never built from a plain `new_message`.
  """
  def encrypted_changeset(message, attrs, attachments \\ []) do
    message
    |> cast(attrs, [:conversation_id, :author_id, :reply_to_id])
    |> validate_required([:conversation_id, :author_id])
    |> put_change(:encrypted, true)
    |> put_change(:attachments, attachments)
    |> assoc_constraint(:reply_to)
  end

  @system_kinds ~w(member_added member_removed member_left renamed call)

  @doc "The kinds of line a conversation gets about itself (a group's changes, a call between two)."
  def system_kinds, do: @system_kinds

  @doc """
  A line about the group ("Ana added Bruno"): `author_id` is who did it, `meta` what the
  line needs. Never built from what a client sends.
  """
  def system_changeset(message, attrs) do
    message
    |> cast(attrs, [:conversation_id, :author_id, :kind, :meta])
    |> validate_required([:conversation_id, :author_id, :kind])
    |> validate_inclusion(:kind, @system_kinds)
  end

  def pin_changeset(message, pinned \\ true) do
    change(message, pinned: pinned)
  end
end
