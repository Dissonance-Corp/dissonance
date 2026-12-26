defmodule Dissonance.Channels do
  @moduledoc "The Channels context — categories and channels within servers."

  import Ecto.Query, warn: false

  alias Dissonance.Plans
  alias Dissonance.Repo
  alias Dissonance.Servers.Server
  alias Dissonance.Channels.{Category, Channel}
  alias Dissonance.ServerEvents

  # ---------------------------------------------------------------------------
  # Categories
  # ---------------------------------------------------------------------------

  def list_categories(%Server{id: server_id}) do
    categories =
      Repo.all(
        from c in Category,
          where: c.server_id == ^server_id,
          order_by: c.position,
          preload: [channels: ^from(ch in Channel, where: ch.server_id == ^server_id and ch.type != "thread", order_by: ch.position)]
      )

    uncategorized =
      Repo.all(
        from ch in Channel,
          where: ch.server_id == ^server_id and is_nil(ch.category_id) and ch.type != "thread",
          order_by: ch.position
      )

    case {categories, uncategorized} do
      {[], []} ->
        []

      {cats, []} ->
        cats

      {[], uncat} ->
        [%Category{id: "default", name: "General", position: 0, channels: uncat}]

      {[first | rest], uncat} ->
        [%{first | channels: uncat ++ first.channels} | rest]
    end
  end

  def get_category(id), do: Repo.get(Category, id)

  def create_category(%Server{} = server, attrs) do
    %Category{}
    |> Category.changeset(Map.put(attrs, :server_id, server.id))
    |> Repo.insert()
    |> ServerEvents.after_change(server.id)
  end

  def update_category(%Category{} = cat, attrs) do
    cat |> Category.changeset(attrs) |> Repo.update() |> ServerEvents.after_change(cat.server_id)
  end

  def delete_category(%Category{} = cat), do: cat |> Repo.delete() |> ServerEvents.after_change(cat.server_id)

  # ---------------------------------------------------------------------------
  # Channels
  # ---------------------------------------------------------------------------

  def list_channels(%Server{id: server_id}) do
    Repo.all(from c in Channel, where: c.server_id == ^server_id and c.type != "thread", order_by: c.position)
  end

  def get_channel(id), do: Repo.get(Channel, id)

  def get_channel_with_server(id) do
    Repo.one(from c in Channel, where: c.id == ^id, preload: [:server])
  end

  @doc """
  Creates a channel. A server whose plan has no room for one more channel of that type
  answers `{:error, {:plan_limit, :text_channels | :voice_channels, max}}`.
  """
  def create_channel(%Server{} = server, attrs) do
    with :ok <- room_for_channel(server, attrs[:type] || attrs["type"] || "text"),
         do: do_create_channel(server, attrs)
  end

  defp room_for_channel(server, type) do
    case Plans.channel_limit_key(type) do
      nil -> :ok
      key -> Plans.check(server, key, fn -> Plans.channel_count(server.id, type) end)
    end
  end

  defp do_create_channel(%Server{} = server, attrs) do
    category_id =
      attrs[:category_id] || attrs["category_id"] || attrs["categoryId"] ||
        get_or_create_default_category_id(server)

    attrs =
      attrs
      |> Map.put(:server_id, server.id)
      |> Map.put(:category_id, category_id)

    %Channel{}
    |> Channel.changeset(attrs)
    |> same_server_category()
    |> Repo.insert()
    |> ServerEvents.after_change(server.id)
  end

  # A channel goes only into a category of its own server: otherwise its name would show up
  # in another server's channel list (which lists categories with their channels).
  defp same_server_category(changeset) do
    server_id = Ecto.Changeset.get_field(changeset, :server_id)

    Ecto.Changeset.validate_change(changeset, :category_id, fn :category_id, category_id ->
      if Repo.exists?(from c in Category, where: c.id == ^category_id and c.server_id == ^server_id),
        do: [],
        else: [category_id: "does not exist"]
    end)
  end

  defp get_or_create_default_category_id(%Server{id: server_id} = server) do
    case Repo.one(from c in Category, where: c.server_id == ^server_id, order_by: c.position, limit: 1) do
      %Category{id: id} ->
        id

      nil ->
        case create_category(server, %{name: "General", position: 0}) do
          {:ok, %Category{id: id}} -> id
          _ -> nil
        end
    end
  end

  def update_channel(%Channel{} = channel, attrs) do
    channel
    |> Channel.changeset(attrs)
    |> same_server_category()
    |> Repo.update()
    |> ServerEvents.after_change(channel.server_id)
  end

  def delete_channel(%Channel{is_default: true}), do: {:error, :default_channel}

  def delete_channel(%Channel{} = channel),
    do: channel |> Repo.delete() |> ServerEvents.after_change(channel.server_id)
end
