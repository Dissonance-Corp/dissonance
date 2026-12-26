defmodule Dissonance.Federation.Notify do
  @moduledoc """
  Notifications with the app closed for someone visiting a server on another instance
  (docs/federation.md section 10). Their phone's push token belongs to their home, so the
  instance they visit asks their home to notify them.

    * **Here, as the visited instance** (`channel/4`, from `Dissonance.Push.notify_channel/4`): a
      guest mentioned in a message (by name, or @everyone/@here) who is not using the app here
      has their home told which server and where, never the text
      (`POST /api/federation/v1/notify {person, kind, server, serverId, channelId}`).
    * **Here, as the home** (`handle/2`): the person is notified only when they turned it on for
      that instance (`federation_guest_grants.notify`, in their account settings), within a
      limit per instance and per person. Tapping it opens that server on that instance through
      `/app/federation/go`.
  """

  import Ecto.Query
  require Logger

  alias Dissonance.{FocusMode, Repo}
  alias Dissonance.Accounts.User
  alias Dissonance.Federation
  alias Dissonance.Federation.{Client, Peers}

  # ---------------------------------------------------------------------------
  # The visited instance
  # ---------------------------------------------------------------------------

  @doc """
  A message in `channel` of `server` would be pushed to `user_ids` (already filtered by focus
  mode): the guests among them it mentions, and who are not using the app here, have their
  home told.
  """
  def channel(user_ids, server, channel, message) do
    if Federation.enabled?() and user_ids != [] do
      suppressed = FocusMode.everyone_suppressed(user_ids, channel.id)

      guests =
        Repo.all(from u in User, where: u.id in ^user_ids and not is_nil(u.home_domain))
        |> Enum.reject(&DissonanceWeb.Presence.active?(&1.id))
        |> Enum.filter(&FocusMode.mentioned?(message[:content], &1, suppressed))

      for guest <- guests do
        body = %{
          "person" => guest.home_user_id,
          "kind" => "mention",
          "server" => String.slice(to_string(server.name), 0, 100),
          "serverId" => server.id,
          "channelId" => channel.id
        }

        send_off(fn -> tell(guest.home_domain, body) end)
      end
    end

    :ok
  end

  defp tell(domain, body) do
    if Peers.allowed?(domain),
      do: Client.request(domain, "POST", "/api/federation/v1/notify", body),
      else: :ok
  end

  defp send_off(fun) do
    if Application.get_env(:dissonance, :federation_notify_async, true),
      do: Task.Supervisor.start_child(Dissonance.TaskSupervisor, fun),
      else: fun.()
  end

  # ---------------------------------------------------------------------------
  # The home
  # ---------------------------------------------------------------------------

  @doc false
  # POST /api/federation/v1/notify: `domain`, an instance one of this instance's people
  # visits, asks to notify them. `:ok` (also when they don't want it: the other instance need
  # not know) or `{:error, :rate_limited | :invalid}`.
  def handle(domain, %{"person" => person, "kind" => "mention", "server" => server} = body)
      when is_binary(person) and is_binary(server) do
    with :ok <- limited(Dissonance.RateLimit.check(:federation_notify, domain)),
         {:ok, user_id} <- Ecto.UUID.cast(person),
         true <- wants?(user_id, domain),
         :ok <- limited(Dissonance.RateLimit.check(:federation_notify_person, user_id)) do
      Logger.info("[Federation] #{domain} mentioned #{user_id}: notifying")

      Dissonance.Push.notify_elsewhere(user_id, %{
        title: String.slice(server, 0, 100),
        instance: instance_name(domain),
        url: go_url(domain, body["serverId"], body["channelId"]),
        tag: "fed:#{domain}:#{body["channelId"]}"
      })
    else
      {:error, :rate_limited} = error -> error
      _ -> :ok
    end
  end

  def handle(_domain, _body), do: {:error, :invalid}

  defp limited(:ok), do: :ok
  defp limited({:error, _}), do: {:error, :rate_limited}

  defp wants?(user_id, domain) do
    Repo.exists?(
      from g in "federation_guest_grants",
        where: g.user_id == type(^user_id, :binary_id) and g.domain == ^domain and g.notify
    )
  end

  defp instance_name(domain) do
    case Peers.get(domain) do
      %{card: %{"name" => name}} when is_binary(name) and name != "" -> name
      _ -> domain
    end
  end

  # The web's page that opens a place on another instance (docs/federation.md 7.4).
  defp go_url(domain, server_id, channel_id) do
    path =
      with {:ok, s} <- Ecto.UUID.cast(server_id),
           {:ok, c} <- Ecto.UUID.cast(channel_id),
           do: "/app/servers/#{s}/channels/#{c}",
           else: (_ -> nil)

    "/app/federation/go?" <>
      URI.encode_query(Enum.reject([to: domain, path: path], &is_nil(elem(&1, 1))))
  end

  # ---------------------------------------------------------------------------
  # The setting
  # ---------------------------------------------------------------------------

  @doc """
  `user` wants (or not) to be notified when mentioned on `domain`, an instance they visit.
  `:ok`, or `{:error, :not_found}` for an instance they never visited.
  """
  def set(%User{id: user_id}, domain, notify?) when is_boolean(notify?) do
    {count, _} =
      from(g in "federation_guest_grants",
        where: g.user_id == type(^user_id, :binary_id) and g.domain == ^domain
      )
      |> Repo.update_all(set: [notify: notify?])

    if count == 1, do: :ok, else: {:error, :not_found}
  end
end
