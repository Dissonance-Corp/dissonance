defmodule Dissonance.Federation.Cards do
  @moduledoc """
  People from other instances, as this one keeps them (docs/federation.md 7.2 and 8): one
  ordinary account row per (home domain, account id), with no password, e-mail or two-factor.
  The same row is a guest when they sign in here, and the other end of a friendship across
  instances.
  """

  require Logger

  alias Dissonance.Repo
  alias Dissonance.Accounts.User
  alias Dissonance.Federation

  @doc "How a local `user` is described to another instance."
  def person(%User{} = user) do
    %{
      "id" => user.id,
      "username" => user.username,
      "displayName" => user.display_name,
      "avatar" => avatar_url(user)
    }
  end

  @doc "A picture this instance stored, as a full address on it (only such a picture travels)."
  def avatar_url(%User{avatar_url: "/uploads/" <> _ = path}), do: Federation.base_url() <> path
  def avatar_url(_), do: nil

  @doc """
  The account row of `person` from `domain` (`%{"id", "username", "displayName", "avatar"}`):
  created the first time, its names refreshed each time it comes again. The username is
  `name@domain`, so it never clashes with a local one. `{:ok, user}` or `{:error, :invalid}`.
  """
  def upsert(domain, person) do
    with :ok <- valid(person) do
      do_upsert(domain, person, :home)
    end
  end

  @doc """
  The card of `person` of `domain` as another instance names them (a group's hub naming its
  members, who may be of a third instance): made if there is none, but an existing one is
  never changed, and a new one never takes a name a card of that home already has. Only
  someone's own instance changes what their card says. `{:ok, user}` or `{:error, :invalid}`.
  """
  def ensure(domain, person) do
    with :ok <- valid(person),
         {:ok, ^domain} <- Federation.normalize_domain(domain),
         true <- domain != Federation.domain() do
      case get(domain, person["id"]) do
        %User{} = user -> {:ok, user}
        nil -> do_upsert(domain, person, :other)
      end
    else
      _ -> {:error, :invalid}
    end
  end

  defp valid(%{"id" => id, "username" => username} = person)
       when is_binary(id) and byte_size(id) in 1..64 and is_binary(username) do
    cond do
      not Regex.match?(~r/\A[a-z0-9_.]{3,32}\z/, username) ->
        {:error, :invalid}

      not (is_nil(person["displayName"]) or
               (is_binary(person["displayName"]) and String.length(person["displayName"]) <= 100)) ->
        {:error, :invalid}

      not (is_nil(person["avatar"]) or is_binary(person["avatar"])) ->
        {:error, :invalid}

      true ->
        :ok
    end
  end

  defp valid(_), do: {:error, :invalid}

  defp do_upsert(domain, person, who) do
    username = username_for(domain, person, who)
    display = Dissonance.Names.tame(person["displayName"] || person["username"])
    display = if display in [nil, ""], do: person["username"], else: String.slice(display, 0, 100)

    case Repo.get_by(User, home_domain: domain, home_user_id: person["id"]) do
      nil ->
        %User{}
        |> Ecto.Changeset.change(
          home_domain: domain,
          home_user_id: person["id"],
          username: username,
          display_name: display
        )
        |> Ecto.Changeset.unique_constraint([:home_domain, :home_user_id])
        |> Ecto.Changeset.unique_constraint(:username)
        |> Repo.insert()
        |> case do
          {:ok, user} -> {:ok, user}
          # Two first sign-ins at once: the other one made it.
          {:error, _} -> fetch(domain, person["id"])
        end

      %User{} = user ->
        if user.display_name == display and user.username == username do
          {:ok, user}
        else
          user
          |> Ecto.Changeset.change(display_name: display, username: username)
          |> Repo.update()
        end
    end
  end

  # `name@domain`, unless another card of that home has it: their home naming someone takes
  # the name (the other card steps aside: it was renamed there, or named by someone else);
  # anyone else naming them gets a name of their own.
  defp username_for(domain, person, who) do
    username = person["username"] <> "@" <> domain
    id = person["id"]

    case Repo.get_by(User, username: username) do
      nil ->
        username

      %User{home_domain: ^domain, home_user_id: ^id} ->
        username

      %User{home_domain: ^domain} = holder when who == :home ->
        holder
        |> Ecto.Changeset.change(username: aside(person["username"], holder.home_user_id, domain))
        |> Repo.update!()

        username

      _ ->
        aside(person["username"], id, domain)
    end
  end

  defp aside(name, id, domain) do
    tag = :crypto.hash(:sha256, id) |> Base.encode16(case: :lower) |> binary_part(0, 6)
    name <> "." <> tag <> "@" <> domain
  end

  @doc "The account row of `account` from `domain`, if there is one."
  def get(domain, account), do: Repo.get_by(User, home_domain: domain, home_user_id: account)

  defp fetch(domain, account) do
    case Repo.get_by(User, home_domain: domain, home_user_id: account) do
      nil -> {:error, :invalid}
      user -> {:ok, user}
    end
  end

  @doc """
  The person's picture is copied here (fetched with the guarded client, re-encoded like any
  upload), so this instance's pages never load a picture from another site. Only when it
  changed, only from their home's uploads, and off the request: a slow home instance must not
  slow anything down.
  """
  def copy_avatar(%User{} = user, source) do
    cond do
      source == user.home_avatar_source ->
        :ok

      is_nil(source) ->
        user |> Ecto.Changeset.change(avatar_url: nil, home_avatar_source: nil) |> Repo.update()

      not String.starts_with?(source, Federation.url_of(user.home_domain) <> "/uploads/") ->
        :ok

      Application.get_env(:dissonance, :federation_avatar_async, true) ->
        Task.Supervisor.start_child(Dissonance.TaskSupervisor, fn ->
          fetch_avatar(user, source)
        end)

      true ->
        fetch_avatar(user, source)
    end
  end

  defp fetch_avatar(user, source) do
    with {:ok, 200, headers, body} <- Federation.Http.request("GET", source, []),
         type when type in ["image/png", "image/jpeg", "image/webp", "image/gif"] <-
           content_type(headers),
         {:ok, stored} <- store(body, type) do
      user
      |> Ecto.Changeset.change(avatar_url: stored.url, home_avatar_source: source)
      |> Repo.update()
    else
      other ->
        Logger.info(
          "[Federation] a picture from #{user.home_domain} was not copied: #{inspect(other, limit: 3)}"
        )
    end
  end

  defp store(body, type) do
    path = Path.join(System.tmp_dir!(), "fed-avatar-" <> Ecto.UUID.generate())
    File.write!(path, body)

    try do
      Dissonance.Storage.upload_file(%Plug.Upload{
        path: path,
        filename: "avatar",
        content_type: type
      })
    after
      File.rm(path)
    end
  end

  defp content_type(headers) do
    headers
    |> Enum.find_value("", fn {k, v} -> if String.downcase(k) == "content-type", do: v end)
    |> String.split(";")
    |> hd()
    |> String.trim()
    |> String.downcase()
  end
end
