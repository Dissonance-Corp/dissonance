defmodule Dissonance.Federation.Direct do
  @moduledoc """
  Direct messages across instances (docs/federation.md section 9): one conversation between
  someone of this instance and a friend of another, always end-to-end encrypted.

  **One instance hosts it (the hub)**: the instance of whoever opened it. There it is an
  ordinary encrypted conversation: the friend is their card account, and their devices are
  mirrored rows of it, as their home lists them. Its sequence is numbered there, exactly as
  `Dissonance.E2ee.Conversations` does for every conversation.

  **The other instance mirrors it (the follower)**, with the same ids: the conversation, its
  messages, its devices, its numbers. Its people's apps talk only to it:

    * what they read (the conversation's encryption, its sequence, welcomes) is the mirror;
    * what they send, the follower passes to the hub (`forward_append/5`) and keeps what
      the hub accepted;
    * everything the hub accepts reaches the follower through the outbox, in order
      (`dm.event`, `dm.state`, `dm.welcome`); a follower that finds a gap asks the hub for
      what it lacks.

  **Names.** Inside the conversation people are named as the hub names them
  (`Identity::person` of the shared crate): its own people by account id, everyone else as
  `user@domain`. `naming/1` gives that name for each member; the apps get it as `person`
  next to the local account id they show.

  **Deleting and pinning** are decided by the hub (`change_message/3`): a follower asks it,
  keeps the change once it agreed, and the hub passes it to the other followers
  (`dm.message`). Deleting drops the message's ciphertext on every instance that keeps it.

  **Files** go to the hub with the message that holds them, and from it to the followers
  (`Dissonance.Federation.DirectFiles`).

  **Groups** across instances work the same way, with who is in them decided by the hub
  (`Dissonance.Federation.DirectGroups`).

  This version carries conversations and groups with text, files, edits, deleting and
  pinning. Calls across instances come later.
  """

  import Ecto.Query
  require Logger

  alias Dissonance.{DirectMessaging, E2ee, Friendships, Repo}
  alias Dissonance.Accounts.User
  alias Dissonance.DirectMessaging.{Conversation, ConversationMember, DirectMessage}
  alias Dissonance.E2ee.{Conversations, Device, Event, Welcome}
  alias Dissonance.Federation
  alias Dissonance.Federation.{Cards, Client, DeviceLists, DirectFiles, Outbox, Peers}
  alias DissonanceWeb.{DmEvents, E2eeEvents}

  # A person's device list is read from their home at most this often.
  @devices_seconds 30
  # Items of the sequence a hub hands a follower in one answer.
  @page 200
  # What can be done to a message outside the sequence (docs/federation.md 9.4).
  @actions ~w(delete pin unpin)

  # ---------------------------------------------------------------------------
  # Names
  # ---------------------------------------------------------------------------

  @doc "Whether the conversation spans instances: hosted elsewhere, or with someone of another."
  def federated?(%Conversation{hub_domain: hub}) when is_binary(hub), do: true
  def federated?(%Conversation{id: id}), do: federated?(id)

  def federated?(id) when is_binary(id) do
    match?({:ok, _}, Ecto.UUID.cast(id)) and
      Repo.exists?(
        from c in Conversation,
          left_join: m in ConversationMember,
          on: m.conversation_id == c.id,
          left_join: u in User,
          on: u.id == m.user_id,
          where: c.id == ^id and (not is_nil(c.hub_domain) or not is_nil(u.home_domain))
      )
  end

  def federated?(_), do: false

  @doc """
  How the conversation names `user`, as `{user, domain}` (domain nil for the hub's own
  people): `Identity::person` of the shared crate.
  """
  def name_of(%Conversation{hub_domain: hub}, %User{} = u) do
    cond do
      is_nil(u.home_domain) and is_nil(hub) -> {u.id, nil}
      is_nil(u.home_domain) -> {u.id, Federation.domain()}
      u.home_domain == hub -> {u.home_user_id, nil}
      true -> {u.home_user_id, u.home_domain}
    end
  end

  def person({user, nil}), do: user
  def person({user, domain}), do: user <> "@" <> domain

  @doc """
  `%{user_id => {user, domain}}` for the members of a conversation that spans instances;
  nil for any other (whose apps need nothing new).
  """
  def naming(conversation_id) do
    with true <- federated?(conversation_id),
         %Conversation{} = c <- Repo.get(Conversation, conversation_id) do
      from(u in User,
        join: m in ConversationMember,
        on: m.user_id == u.id,
        where: m.conversation_id == ^c.id
      )
      |> Repo.all()
      |> Map.new(&{&1.id, name_of(c, &1)})
    else
      _ -> nil
    end
  end

  @doc "A device as the apps read it, with its person named as the conversation does."
  def device_view(%Device{} = d, account_keys, nil), do: E2ee.device_view(d, account_keys)

  def device_view(%Device{} = d, account_keys, naming) do
    view = E2ee.device_view(d, account_keys)

    case naming[d.user_id] do
      {user, domain} = name ->
        Map.merge(view, %{user: user, domain: domain, person: person(name)})

      nil ->
        view
    end
  end

  # ---------------------------------------------------------------------------
  # Opening a conversation
  # ---------------------------------------------------------------------------

  @doc """
  `requester` opens a conversation with `card`, a friend of another instance: it is hosted
  here, and their instance mirrors it at once (it must answer, or nothing is created).
  `{:ok, conversation}` or `{:error, :remote | :unreachable | :conflict}`.
  """
  def open(%User{} = requester, %User{home_domain: domain} = card) when is_binary(domain) do
    if Federation.enabled?() and Peers.allowed?(domain) and not User.guest?(requester) do
      id = Ecto.UUID.generate()
      body = %{"conversation" => id, "from" => Cards.person(requester), "to" => card.home_user_id}

      case Client.request(domain, "POST", "/api/federation/v1/dm", body) do
        {:ok, status, _} when status in [200, 201] -> create(id, nil, [requester.id, card.id])
        # They opened one with us at the same moment; theirs arrives as a mirror.
        {:ok, 409, _} -> {:error, :conflict}
        {:ok, _, _} -> {:error, :remote}
        {:error, _} -> {:error, :unreachable}
      end
    else
      {:error, :remote}
    end
  end

  @doc false
  # POST /api/federation/v1/dm: someone of `domain` opened a conversation with one of this
  # instance's people, who must be their friend. Mirrored here with the same id. A group with
  # people of this instance: `Dissonance.Federation.DirectGroups`.
  def handle_open(domain, %{"kind" => "group"} = body),
    do: Dissonance.Federation.DirectGroups.apply_group(domain, body)

  def handle_open(domain, %{"conversation" => id, "from" => %{} = from, "to" => to})
      when is_binary(to) do
    with {:ok, id} <- Ecto.UUID.cast(id),
         {:ok, to} <- Ecto.UUID.cast(to),
         %User{home_domain: nil} = target <- Repo.get(User, to),
         {:ok, card} <- Cards.upsert(domain, from),
         true <- Friendships.friends?(target.id, card.id) || {:error, :not_friends} do
      case DirectMessaging.direct_between(target.id, card.id) do
        nil ->
          {:ok, _} = create(id, domain, [card.id, target.id])
          DmEvents.created([target.id], id)
          {:ok, id}

        %Conversation{id: ^id} ->
          {:ok, id}

        %Conversation{id: other} ->
          {:error, {:exists, other}}
      end
    else
      {:error, _} = error -> error
      _ -> {:error, :not_found}
    end
  end

  def handle_open(_domain, _body), do: {:error, :invalid}

  defp create(id, hub_domain, member_ids) do
    Repo.transaction(fn ->
      Repo.insert!(%Conversation{id: id, kind: "direct", hub_domain: hub_domain})

      for user_id <- member_ids,
          do: Repo.insert!(%ConversationMember{conversation_id: id, user_id: user_id})

      DirectMessaging.get_conversation_by_id(id)
    end)
  end

  # Whether `domain` takes part in the conversation: its hub, or the home of one of its
  # people when it is hosted here.
  defp related?(domain, %Conversation{hub_domain: hub}) when is_binary(hub), do: hub == domain

  defp related?(domain, %Conversation{id: id}) do
    Repo.exists?(
      from m in ConversationMember,
        join: u in User,
        on: u.id == m.user_id,
        where: m.conversation_id == ^id and u.home_domain == ^domain
    )
  end

  @doc false
  # The conversation `id` when `domain` takes part in it, else `{:error, :not_found}`.
  def related_conversation(domain, id) do
    with {:ok, id} <- Ecto.UUID.cast(id),
         %Conversation{} = c <- Repo.get(Conversation, id),
         true <- related?(domain, c) do
      {:ok, c}
    else
      _ -> {:error, :not_found}
    end
  end

  # ---------------------------------------------------------------------------
  # Devices and key packages
  # ---------------------------------------------------------------------------

  @doc """
  Reads again the devices of the conversation's people of other instances (at most every
  #{@devices_seconds} seconds each), and mirrors them: from their homes on the hub, from the
  hub on a follower (docs/federation.md 9.3), which may not talk to a third instance at all.
  """
  def refresh_devices(conversation_id, force \\ false) do
    hub = Repo.one(from c in Conversation, where: c.id == ^conversation_id, select: c.hub_domain)

    from(u in User,
      join: m in ConversationMember,
      on: m.user_id == u.id,
      where: m.conversation_id == ^conversation_id and not is_nil(u.home_domain)
    )
    |> Repo.all()
    |> Enum.each(&refresh_card(&1, conversation_id, force, hub))
  end

  defp refresh_card(%User{} = card, conversation_id, force, hub \\ nil) do
    fresh? =
      not is_nil(card.home_devices_at) and
        DateTime.diff(DateTime.utc_now(), card.home_devices_at) < @devices_seconds

    if force or not fresh? do
      query =
        URI.encode_query(%{
          "user" => card.home_user_id,
          "domain" => card.home_domain,
          "conversation" => conversation_id
        })

      source = hub || card.home_domain

      with {:ok, 200, %{"devices" => devices} = answer} when is_list(devices) <-
             Client.request(source, "GET", "/api/federation/v1/e2ee/devices?" <> query),
           {:ok, list, signed} <- checked_list(card, source, answer) do
        mirror_devices(card, list["devices"], decode(list["accountKey"]), signed)
      else
        other -> Logger.info("[Federation] devices of #{card.username}: #{inspect(other)}")
      end
    end

    :ok
  end

  # From their home itself (over HTTPS), the list is theirs; its signed copy is kept to pass
  # on. Through a hub, only the signed copy counts: the hub's own word about someone of
  # another instance is not taken (docs/federation.md 9.3).
  defp checked_list(%User{home_domain: home} = card, source, answer) do
    case DeviceLists.verify(answer["signed"], home, card.home_user_id) do
      {:ok, list} -> {:ok, list, answer["signed"]}
      {:error, _} when source == home -> {:ok, answer, nil}
      {:error, reason} -> {:error, {:unsigned_list, reason}}
    end
  end

  defp mirror_devices(card, devices, account_key, signed) do
    listed =
      for %{"device" => id, "signatureKey" => key} = d <- devices,
          {:ok, id} <- [Ecto.UUID.cast(id)],
          key = decode(key),
          is_binary(key),
          do: {id, key, decode(d["accountSignature"])}

    Repo.transaction(fn ->
      for {id, key, signature} <- listed do
        case Repo.get(Device, id) do
          nil ->
            %Device{id: id}
            |> Device.mirror_changeset(%{
              user_id: card.id,
              signature_key: key,
              account_signature: signature
            })
            |> Repo.insert()

          # A device keeps its key for its whole life; its signature can come later.
          %Device{user_id: user_id, signature_key: ^key} = device when user_id == card.id ->
            device |> Ecto.Changeset.change(account_signature: signature) |> Repo.update()

          # Another person's device, or another key: not this list's to change.
          _ ->
            :skip
        end
      end

      ids = Enum.map(listed, &elem(&1, 0))

      Repo.delete_all(
        from d in Device,
          where: d.user_id == ^card.id and is_nil(d.session_id) and d.id not in ^ids
      )

      card
      |> Ecto.Changeset.change(
        home_account_key: account_key,
        home_devices_signed: signed,
        home_devices_at: DateTime.utc_now() |> DateTime.truncate(:second)
      )
      |> Repo.update!()
    end)
  end

  @doc """
  A commit changed who is in the group (a new device joined, one left): the device lists of
  the conversation's people of other instances are read again at the next look, so an app
  that reviews the group does not find a device its home lists but the mirror lacks yet.
  """
  def devices_changed(conversation_id) do
    ids =
      from(m in ConversationMember,
        join: u in User,
        on: u.id == m.user_id,
        where: m.conversation_id == ^conversation_id and not is_nil(u.home_domain),
        select: u.id
      )

    Repo.update_all(from(u in User, where: u.id in subquery(ids)), set: [home_devices_at: nil])
    :ok
  end

  @doc false
  # GET /api/federation/v1/e2ee/devices?user=&domain=&conversation=: the devices of one of the
  # conversation's people, for an instance that shares it with them. This instance's own
  # people; and on a group's hub, someone of a third instance, as mirrored here (a follower
  # reads them through the hub, docs/federation.md 9.3).
  def devices_for(domain, %{"user" => user_id, "conversation" => conversation_id} = params) do
    with {:ok, c} <- related_conversation(domain, conversation_id) do
      case params["domain"] do
        home when home in [nil, ""] ->
          own_devices(c, user_id)

        home ->
          if home == Federation.domain(),
            do: own_devices(c, user_id),
            else: card_devices(domain, c, home, user_id)
      end
    end
  end

  def devices_for(_domain, _params), do: {:error, :not_found}

  defp own_devices(c, user_id) do
    with {:ok, user_id} <- Ecto.UUID.cast(user_id),
         %User{home_domain: nil} <- Repo.get(User, user_id),
         true <- DirectMessaging.member?(c.id, user_id) do
      devices = E2ee.list_devices([user_id]) |> Enum.filter(& &1.session_id)
      account_key = Dissonance.E2ee.Backup.account_keys([user_id])[user_id]

      wire =
        Enum.map(devices, &(&1 |> wire_device() |> Map.new(fn {k, v} -> {to_string(k), v} end)))

      account_key = account_key && Base.encode64(account_key)

      # Signed by this instance, so a hub passing it on can't change it.
      {:ok,
       %{
         devices: wire,
         accountKey: account_key,
         signed: DeviceLists.sign(user_id, wire, account_key)
       }}
    else
      _ -> {:error, :not_found}
    end
  end

  # Not the asking instance's own people: it has them.
  defp card_devices(domain, %Conversation{hub_domain: nil} = c, home, user_id)
       when home != domain do
    with %User{} = card <- Cards.get(home, user_id),
         true <- DirectMessaging.member?(c.id, card.id) do
      refresh_card(card, c.id, false)
      card = Repo.get!(User, card.id)
      devices = Repo.all(from d in Device, where: d.user_id == ^card.id and is_nil(d.session_id))
      account_key = card.home_account_key

      # With their home's signed list, unchanged: what the asking instance checks.
      {:ok,
       %{
         devices: Enum.map(devices, &wire_device/1),
         accountKey: account_key && Base.encode64(account_key),
         signed: card.home_devices_signed
       }}
    else
      _ -> {:error, :not_found}
    end
  end

  defp card_devices(_domain, _c, _home, _user_id), do: {:error, :not_found}

  defp wire_device(%Device{} = d) do
    %{
      device: d.id,
      signatureKey: Base.encode64(d.signature_key),
      accountSignature: d.account_signature && Base.encode64(d.account_signature)
    }
  end

  @doc """
  One key package for each of these devices of a conversation that spans instances. This
  instance's own devices give one from the set their credential fits: the plain one when the
  conversation is hosted here, the one naming this instance when it is hosted elsewhere.
  Mirrored devices are asked of their home on the hub, and of the hub on a follower.
  `[{device, data, last_resort?}]`.
  """
  def claim(%Conversation{} = c, devices) do
    {local, mirrored} = Enum.split_with(devices, & &1.session_id)
    here = E2ee.claim_key_packages(local, not is_nil(c.hub_domain))

    homes =
      Repo.all(from u in User, where: u.id in ^Enum.map(mirrored, & &1.user_id))
      |> Map.new(&{&1.id, &1.home_domain})

    remote =
      mirrored
      |> Enum.group_by(&(c.hub_domain || homes[&1.user_id]))
      |> Enum.flat_map(fn {domain, wanted} -> claim_from(domain, c.id, wanted) end)

    here ++ remote
  end

  defp claim_from(nil, _conversation_id, _devices), do: []

  defp claim_from(domain, conversation_id, devices) do
    by_id = Map.new(devices, &{&1.id, &1})
    body = %{"conversation" => conversation_id, "devices" => Map.keys(by_id)}

    case Client.request(domain, "POST", "/api/federation/v1/e2ee/key-packages", body) do
      {:ok, 200, %{"keyPackages" => list}} when is_list(list) ->
        for %{"device" => id, "keyPackage" => data} = p <- list,
            device = by_id[id],
            data = decode(data),
            device && data,
            do: {device, data, p["lastResort"] == true}

      _ ->
        []
    end
  end

  @doc false
  # POST /api/federation/v1/e2ee/key-packages {conversation, devices}: key packages for
  # devices of a conversation `domain` takes part in. This instance's own devices; and on a
  # group's hub, those of a third instance's people, asked of their home.
  def key_packages_for(domain, %{"conversation" => conversation_id, "devices" => ids})
      when is_list(ids) do
    with {:ok, c} <- related_conversation(domain, conversation_id),
         :ok <- limited(Dissonance.RateLimit.check(:federation_key_packages, domain)) do
      members = DirectMessaging.list_member_ids(c.id)

      homes =
        Repo.all(from u in User, where: u.id in ^members) |> Map.new(&{&1.id, &1.home_domain})

      devices =
        E2ee.list_devices(members)
        |> Enum.filter(&(&1.id in ids))
        |> Enum.filter(&(&1.session_id || (is_nil(c.hub_domain) and homes[&1.user_id] != domain)))
        # A device asked too often gives none for a while (its packages are not emptied).
        |> Enum.filter(
          &(Dissonance.RateLimit.check(:federation_key_packages_device, &1.id) == :ok)
        )

      {:ok,
       Enum.map(claim(c, devices), fn {d, data, last_resort?} ->
         %{device: d.id, keyPackage: Base.encode64(data), lastResort: last_resort?}
       end)}
    end
  end

  def key_packages_for(_domain, _params), do: {:error, :not_found}

  defp limited(:ok), do: :ok
  defp limited({:error, _}), do: {:error, :rate_limited}

  # ---------------------------------------------------------------------------
  # The hub: what it accepted goes to the followers
  # ---------------------------------------------------------------------------

  @doc "The instances that mirror a conversation hosted here (none for any other)."
  def followers(%Conversation{hub_domain: hub}) when is_binary(hub), do: []

  def followers(%Conversation{id: id}) do
    Repo.all(
      from m in ConversationMember,
        join: u in User,
        on: u.id == m.user_id,
        where: m.conversation_id == ^id and not is_nil(u.home_domain),
        distinct: true,
        select: u.home_domain
    )
  end

  @doc "Encryption was turned on (or reset) here: the followers get the state, then welcomes."
  def after_enable(%Conversation{} = c, welcomes) do
    for domain <- followers(c) do
      Outbox.enqueue(domain, "dm.state", %{"conversation" => c.id, "state" => wire_state(c)})
    end

    deliver_welcomes(welcomes)
  end

  @doc "An item was accepted here: each follower gets it, then the welcomes it left."
  def after_append(%Event{} = e, welcomes) do
    c = Repo.get!(Conversation, e.conversation_id)
    if e.kind == "commit", do: devices_changed(c.id)

    for domain <- followers(c) do
      Outbox.enqueue(domain, "dm.event", %{
        "conversation" => c.id,
        "event" => wire_event(e),
        "state" => wire_state(c)
      })
    end

    deliver_welcomes(welcomes)
  end

  # Welcomes for mirrored devices go to their home, which keeps them for the device.
  defp deliver_welcomes(welcomes) do
    for {%Welcome{} = w, %Device{session_id: nil} = device} <- welcomes,
        %User{home_domain: domain} when is_binary(domain) <- [Repo.get(User, device.user_id)] do
      Outbox.enqueue(domain, "dm.welcome", %{
        "conversation" => w.conversation_id,
        "generation" => w.generation,
        "seq" => w.seq,
        "device" => device.id,
        "welcome" => Base.encode64(w.data)
      })
    end

    :ok
  end

  defp wire_state(%Conversation{} = c), do: Conversations.state_view(c)

  defp wire_event(%Event{} = e) do
    e = Repo.preload(e, [:sender, :message])

    %{
      "seq" => e.seq,
      "generation" => e.generation,
      "kind" => e.kind,
      "epoch" => e.epoch,
      "data" => e.data && Base.encode64(e.data),
      "sender" => sender_of(e.sender),
      "senderDevice" => e.sender_device_id,
      "messageId" => e.message_id,
      # Deleted and pinned as they are now: a follower that reads the sequence later (a gap)
      # learns what was done to a message meanwhile.
      "message" =>
        e.message &&
          %{
            "id" => e.message.id,
            "replyToId" => e.message.reply_to_id,
            "insertedAt" => e.message.inserted_at,
            "editedAt" => e.message.edited_at,
            "deleted" => e.message.deleted,
            "pinned" => e.message.pinned,
            # Their sizes: a follower fetches them from here (DirectFiles).
            "files" => DirectFiles.wire(e.message)
          }
    }
  end

  defp sender_of(%User{home_domain: nil, id: id}),
    do: %{"domain" => Federation.domain(), "id" => id}

  defp sender_of(%User{home_domain: d, home_user_id: id}), do: %{"domain" => d, "id" => id}

  @doc false
  # POST /api/federation/v1/dm/:id/events: one of `domain`'s people sends to a conversation
  # hosted here, through their instance. As `E2eeConversationController.append` does for
  # this instance's own people.
  def append_for(domain, conversation_id, %{"as" => as, "device" => device_id} = body) do
    with {:ok, c} <- related_conversation(domain, conversation_id),
         nil <- c.hub_domain,
         %User{} = card <- Cards.get(domain, as),
         true <- DirectMessaging.member?(c.id, card.id),
         %Device{} = device <- mirrored_device(card, device_id, c.id),
         kind = body["kind"],
         :ok <- may_send(c.id, card, kind),
         :ok <- Dissonance.RateLimit.check(limit_of(kind), card.id),
         {:ok, attrs} <- append_attrs(body),
         {:ok, %{event: event, welcomes: welcomes}} <-
           Conversations.append(c.id, card, device, kind, attrs) do
      E2eeEvents.appended(event, card.id)
      E2eeEvents.welcomes(welcomes)
      after_append(event, welcomes)
      {:ok, %{event: wire_event(event), state: wire_state(Repo.get!(Conversation, c.id))}}
    else
      {:error, _} = error -> error
      _ -> {:error, :not_found}
    end
  end

  def append_for(_domain, _conversation_id, _body), do: {:error, :invalid}

  # The device the follower says sent it: a mirrored device of that person. A new device is
  # not mirrored yet: its home is asked again once.
  defp mirrored_device(card, device_id, conversation_id) do
    with {:ok, device_id} <- Ecto.UUID.cast(device_id) do
      find = fn ->
        Repo.one(
          from d in Device,
            where: d.id == ^device_id and d.user_id == ^card.id and is_nil(d.session_id)
        )
      end

      find.() ||
        (
          refresh_card(card, conversation_id, true)
          find.()
        )
    else
      _ -> nil
    end
  end

  defp may_send(conversation_id, user, kind) when kind in ["message", "edit"] do
    if DirectMessaging.can_send?(conversation_id, user.id), do: :ok, else: {:error, :not_friends}
  end

  defp may_send(_conversation_id, _user, _kind), do: :ok

  defp limit_of("message"), do: :message
  defp limit_of("edit"), do: :edit
  defp limit_of(_), do: :e2ee_commit

  @doc """
  What an app (or a follower) sends, as `Conversations.append/5` takes it. A follower names
  the files of a message by the paths this instance stored them under (`DirectFiles`).
  """
  def append_attrs(params) do
    with {:ok, data} <- bytes(params["data"]),
         {:ok, group_info} <- optional_bytes(params["groupInfo"]),
         {:ok, welcome} <- optional_bytes(params["welcome"]) do
      {:ok,
       %{
         generation: params["generation"],
         epoch: params["epoch"],
         data: data,
         reply_to_id: params["replyToId"],
         attachments: params["attachments"],
         message_id: params["messageId"],
         group_info: group_info,
         welcome: welcome,
         devices: ids(params["devices"] || [])
       }}
    else
      _ -> {:error, :invalid}
    end
  end

  @doc false
  # GET /api/federation/v1/dm/:id/events?after=: the sequence of a conversation hosted here,
  # for a follower that found a gap.
  def events_for(domain, conversation_id, after_seq) do
    with {:ok, c} <- related_conversation(domain, conversation_id),
         nil <- c.hub_domain,
         %{} = page <- Conversations.list_events(c.id, after_seq, @page) do
      {:ok,
       %{
         events: Enum.map(page.events, &wire_event/1),
         hasMore: page.has_more,
         state: wire_state(Repo.get!(Conversation, c.id))
       }}
    else
      _ -> {:error, :not_found}
    end
  end

  # ---------------------------------------------------------------------------
  # The follower
  # ---------------------------------------------------------------------------

  @doc """
  `user`'s app sends to a conversation hosted elsewhere: passed to the hub, and what it
  accepted is kept here as it arrives from there. The answers of `Conversations.append/5`.
  """
  def forward_append(
        %Conversation{hub_domain: hub} = c,
        %User{} = user,
        %Device{} = device,
        kind,
        params
      )
      when is_binary(hub) do
    # Its files go to the hub first, which then knows them by its own paths (DirectFiles).
    with {:ok, files} <- local_files(kind, params["attachments"]),
         {:ok, hub_paths} <- files_to_hub(c, user, files) do
      body =
        params
        |> Map.take(~w(kind generation epoch data replyToId messageId groupInfo welcome devices))
        |> Map.merge(%{"kind" => kind, "as" => user.id, "device" => device.id})
        |> then(&if(hub_paths == [], do: &1, else: Map.put(&1, "attachments", hub_paths)))

      case Client.request(hub, "POST", "/api/federation/v1/dm/#{c.id}/events", body) do
        {:ok, 201, %{"event" => event, "state" => state}} ->
          # The message keeps the files as they were uploaded here: nothing to fetch back.
          :ok = apply_event(Repo.get!(Conversation, c.id), event, state, files)
          {:ok, %{event: local_event(c.id, event["seq"]), welcomes: []}}

        {:ok, 409, %{"error" => "wrong_epoch"}} ->
          catch_up(Repo.get!(Conversation, c.id))
          {:error, {:wrong_epoch, Conversations.state(c.id)}}

        {:ok, _status, %{"error" => error}} ->
          {:error, refusal(error)}

        _ ->
          {:error, :unreachable}
      end
    end
  end

  defp local_files(_kind, none) when none in [nil, []], do: {:ok, []}

  defp local_files("message", paths) do
    case Dissonance.E2ee.Attachments.from_paths(paths) do
      {:ok, files} -> {:ok, files}
      :error -> {:error, :invalid}
    end
  end

  defp local_files(_kind, _paths), do: {:error, :invalid}

  defp files_to_hub(_c, _user, []), do: {:ok, []}
  defp files_to_hub(c, user, files), do: DirectFiles.send_to_hub(c, user, files)

  defp refusal("not_encrypted"), do: :not_encrypted
  defp refusal("not_friends"), do: :not_friends
  defp refusal("not_author"), do: :not_author
  defp refusal("message not found"), do: :not_found
  defp refusal("unknown_devices"), do: :unknown_devices
  defp refusal("rate_limited"), do: :unreachable
  defp refusal(_), do: :invalid

  defp local_event(conversation_id, seq) do
    Repo.one(
      from e in Event,
        where: e.conversation_id == ^conversation_id and e.seq == ^seq,
        preload: [message: :author]
    )
  end

  @doc false
  # dm.state: the hub turned encryption on, or reset it.
  def handle_state(domain, %{"conversation" => id, "state" => %{} = state}) do
    with {:ok, c} <- mirror(domain, id) do
      set_state(c, state)
      DmEvents.updated(c.id)
    end

    :ok
  end

  def handle_state(_domain, _body), do: {:error, :invalid}

  @doc false
  # dm.event: an item the hub accepted.
  def handle_event(domain, %{"conversation" => id, "event" => %{} = event, "state" => %{} = state}) do
    with {:ok, c} <- mirror(domain, id), do: apply_event(c, event, state)
    :ok
  end

  def handle_event(_domain, _body), do: {:error, :invalid}

  @doc false
  # dm.welcome: one of this instance's devices was added to the hub's group.
  def handle_welcome(domain, %{"conversation" => id, "device" => device_id} = body) do
    with {:ok, c} <- mirror(domain, id),
         {:ok, device_id} <- Ecto.UUID.cast(device_id),
         %Device{} = device <- Repo.get(Device, device_id),
         false <- is_nil(device.session_id),
         true <- DirectMessaging.member?(c.id, device.user_id),
         data when is_binary(data) <- decode(body["welcome"]),
         generation when is_integer(generation) <- body["generation"],
         seq when is_integer(seq) <- body["seq"] do
      welcome =
        Repo.insert!(%Welcome{
          conversation_id: c.id,
          device_id: device.id,
          generation: generation,
          seq: seq,
          data: data
        })

      E2eeEvents.welcomes([{welcome, device}])
    end

    :ok
  end

  def handle_welcome(_domain, _body), do: {:error, :invalid}

  defp mirror(domain, id) do
    with {:ok, id} <- Ecto.UUID.cast(id),
         %Conversation{hub_domain: ^domain} = c <- Repo.get(Conversation, id) do
      {:ok, c}
    else
      _ -> {:error, :not_found}
    end
  end

  defp set_state(%Conversation{} = c, state) do
    c
    |> Ecto.Changeset.change(
      e2ee: state["protocol"],
      e2ee_generation: state["generation"],
      e2ee_epoch: state["epoch"],
      e2ee_seq: max(state["seq"] || 0, c.e2ee_seq),
      e2ee_group_info: decode(state["groupInfo"]) || c.e2ee_group_info,
      e2ee_since: since(state["since"]) || c.e2ee_since
    )
    |> Repo.update!()
  end

  @doc false
  # Keeps an item of the hub's sequence: the next one in order. One already here is
  # skipped. One with files to fetch first, or one after a gap, has the mirror read the
  # hub's sequence, off this request (DirectFiles.schedule/2). `files`: the message's files
  # when they are already here (the follower that passed the message on keeps its uploads).
  def apply_event(c, event, state, files \\ nil)

  def apply_event(%Conversation{} = c, %{"seq" => seq} = event, state, files)
      when is_integer(seq) do
    cond do
      seq <= c.e2ee_seq ->
        :ok

      seq == c.e2ee_seq + 1 and (files != nil or not DirectFiles.files?(event)) ->
        insert_event(c, event, state, files || [])

      true ->
        DirectFiles.schedule(c.id, fn -> catch_up(Repo.get!(Conversation, c.id)) end)
    end
  end

  def apply_event(_c, _event, _state, _files), do: :ok

  @doc """
  Asks the hub for what this mirror lacks, and keeps it in order, with the files of its
  messages fetched first. `:ok`, or `:error` when the hub or a file could not be reached
  (what came before it is kept).
  """
  def catch_up(%Conversation{hub_domain: hub} = c) when is_binary(hub) do
    path = "/api/federation/v1/dm/#{c.id}/events?after=#{c.e2ee_seq}"

    case Client.request(hub, "GET", path) do
      {:ok, 200, %{"events" => events, "state" => state} = page} when is_list(events) ->
        c = if c.e2ee, do: c, else: set_state(c, state)

        {result, last} =
          Enum.reduce_while(events, {:ok, c}, fn event, {:ok, c} ->
            with true <- event["seq"] == c.e2ee_seq + 1,
                 {:ok, files} <- DirectFiles.fetch(c, event["message"] || %{}) do
              insert_event(c, event, nil, files)
              {:cont, {:ok, Repo.get!(Conversation, c.id)}}
            else
              false -> {:cont, {:ok, c}}
              :error -> {:halt, {:error, c}}
            end
          end)

        cond do
          result == :error ->
            :error

          page["hasMore"] == true and last.e2ee_seq > c.e2ee_seq ->
            set_state(last, Map.put(state, "seq", last.e2ee_seq))
            catch_up(last)

          true ->
            set_state(last, Map.put(state, "seq", last.e2ee_seq))
            :ok
        end

      _ ->
        :error
    end
  end

  def catch_up(_c), do: :ok

  defp insert_event(%Conversation{} = c, event, state, files) do
    sender = sender(c, event["sender"])
    kind = event["kind"]
    message = event["message"] || %{}

    result =
      Repo.transaction(fn ->
        # Kept once: another run may have kept it meanwhile.
        c = Repo.one!(from x in Conversation, where: x.id == ^c.id, lock: "FOR UPDATE")
        if event["seq"] != c.e2ee_seq + 1, do: Repo.rollback(:kept)

        dm =
          case kind do
            # A message by nobody in the conversation is not kept (the item is, in order).
            "message" when is_map_key(message, "id") and not is_nil(sender) ->
              %DirectMessage{
                id: message["id"],
                conversation_id: c.id,
                author_id: sender.id,
                reply_to_id: message["replyToId"],
                encrypted: true,
                pinned: message["pinned"] == true,
                attachments: Dissonance.E2ee.Attachments.claim(files, sender),
                inserted_at: naive(message["insertedAt"])
              }
              |> Repo.insert!(on_conflict: :nothing)
              # An id another conversation already has is not this message: the item is kept
              # without it, and that other message is never touched.
              |> then(&Repo.get(DirectMessage, &1.id))
              |> case do
                %DirectMessage{conversation_id: id} = dm when id == c.id -> dm
                _ -> nil
              end

            "edit" ->
              with {:ok, id} <- Ecto.UUID.cast(event["messageId"]),
                   %DirectMessage{conversation_id: conversation_id} = m
                   when conversation_id == c.id <- Repo.get(DirectMessage, id) do
                m
                |> Ecto.Changeset.change(
                  edited_at: DateTime.utc_now() |> DateTime.truncate(:second)
                )
                |> Repo.update!()
              else
                _ -> nil
              end

            _ ->
              nil
          end

        stored =
          Repo.insert!(%Event{
            conversation_id: c.id,
            generation: event["generation"],
            seq: event["seq"],
            kind: kind,
            epoch: event["epoch"],
            data: decode(event["data"]),
            sender_id: sender && sender.id,
            sender_device_id: event["senderDevice"],
            message_id: dm && dm.id
          })

        epoch = if kind == "commit", do: event["epoch"] + 1, else: event["epoch"]
        if kind == "commit", do: devices_changed(c.id)

        c
        |> Ecto.Changeset.change(
          e2ee_seq: event["seq"],
          e2ee_epoch: max(epoch, c.e2ee_epoch),
          e2ee_generation: event["generation"]
        )
        |> Repo.update!()

        if state, do: set_state(Repo.get!(Conversation, c.id), state)
        stored
      end)

    case result do
      {:ok, stored} ->
        stored = Repo.preload(stored, message: :author)
        E2eeEvents.appended(stored, stored.sender_id)
        if stored.message, do: Dissonance.PrivateAttachments.drop_originals(files)

        # Deleted on the hub before this mirror read it: its ciphertext goes here too.
        if kind == "message" and message["deleted"] == true and stored.message,
          do: apply_change(stored.message, "delete")

        :ok

      # Files fetched for it meanwhile are left to the upload sweeper.
      {:error, :kept} ->
        :ok
    end
  end

  # Who sent it, as an account here: one of this instance's own people, or a card.
  defp local_user(%{"domain" => domain, "id" => id}) when is_binary(domain) and is_binary(id) do
    if domain == Federation.domain() do
      with {:ok, id} <- Ecto.UUID.cast(id), do: Repo.get(User, id), else: (_ -> nil)
    else
      Cards.get(domain, id)
    end
  end

  defp local_user(_), do: nil

  # The sender of an item of `c`: someone in it, or who sent one of its earlier items (they
  # may have left since). The hub can't name anyone else.
  defp sender(%Conversation{id: id}, ref) do
    with %User{id: user_id} = user <- local_user(ref),
         true <-
           DirectMessaging.member?(id, user_id) or
             Repo.exists?(
               from e in Event, where: e.conversation_id == ^id and e.sender_id == ^user_id
             ) do
      user
    else
      _ -> nil
    end
  end

  # ---------------------------------------------------------------------------
  # Deleting and pinning
  # ---------------------------------------------------------------------------

  @doc """
  `user` deletes, pins or unpins `msg` (`action`: `"delete"`, `"pin"`, `"unpin"`); the
  channel already checked they may. In any conversation hosted here it is done, and the
  followers of one that spans instances get it. In one hosted elsewhere the hub decides: it
  is asked, and the change is kept here once it agreed. `:ok` or
  `{:error, :not_author | :not_found | :unreachable}`.
  """
  def change_message(%DirectMessage{} = msg, %User{} = user, action) when action in @actions do
    case Repo.get!(Conversation, msg.conversation_id) do
      %Conversation{hub_domain: hub} = c when is_binary(hub) ->
        body = %{"as" => user.id, "action" => action}

        case Client.request(hub, "POST", "/api/federation/v1/dm/#{c.id}/messages/#{msg.id}", body) do
          {:ok, 200, _} -> apply_change(msg, action)
          {:ok, 403, _} -> {:error, :not_author}
          {:ok, 404, _} -> {:error, :not_found}
          _ -> {:error, :unreachable}
        end

      %Conversation{} = c ->
        apply_change(msg, action)
        relay_change(c, msg.id, action, nil)
    end
  end

  @doc false
  # POST /api/federation/v1/dm/:id/messages/:message_id {as, action}: one of `domain`'s people
  # deletes, pins or unpins a message of a conversation hosted here.
  def message_for(domain, conversation_id, message_id, %{"as" => as, "action" => action})
      when action in @actions do
    with {:ok, c} <- related_conversation(domain, conversation_id),
         nil <- c.hub_domain,
         %User{} = card <- Cards.get(domain, as),
         true <- DirectMessaging.member?(c.id, card.id),
         {:ok, message_id} <- Ecto.UUID.cast(message_id),
         %DirectMessage{kind: "default"} = msg <- Repo.get(DirectMessage, message_id),
         true <- msg.conversation_id == c.id,
         :ok <- may_change(msg, card, action) do
      apply_change(msg, action)
      # The instance that asked keeps it from the answer.
      relay_change(c, msg.id, action, domain)
    else
      {:error, :not_author} = error -> error
      _ -> {:error, :not_found}
    end
  end

  def message_for(_domain, _conversation_id, _message_id, _body), do: {:error, :not_found}

  # Only its author deletes a message; anyone in the conversation pins (as within one instance).
  defp may_change(%DirectMessage{author_id: author}, %User{id: id}, "delete") when author != id,
    do: {:error, :not_author}

  defp may_change(_msg, _user, _action), do: :ok

  @doc false
  # dm.message: the hub deleted, pinned or unpinned a message.
  def handle_message(domain, %{"conversation" => id, "message" => message_id, "action" => action})
      when action in @actions do
    with {:ok, c} <- mirror(domain, id),
         {:ok, message_id} <- Ecto.UUID.cast(message_id),
         %DirectMessage{} = msg <- Repo.get(DirectMessage, message_id),
         true <- msg.conversation_id == c.id do
      apply_change(msg, action)
    end

    :ok
  end

  def handle_message(_domain, _body), do: {:error, :invalid}

  # Done here, and the apps with the conversation open are told. Doing it again changes nothing.
  defp apply_change(%DirectMessage{deleted: true}, "delete"), do: :ok

  defp apply_change(%DirectMessage{} = msg, "delete") do
    {:ok, _} = DirectMessaging.soft_delete_message(msg)
    broadcast(msg, "message_deleted", %{id: msg.id})
  end

  defp apply_change(%DirectMessage{} = msg, "pin") do
    {:ok, _} = DirectMessaging.pin_message(msg)
    broadcast(msg, "message_pinned", %{id: msg.id, pinned: true})
  end

  defp apply_change(%DirectMessage{} = msg, "unpin") do
    {:ok, _} = DirectMessaging.unpin_message(msg)
    broadcast(msg, "message_unpinned", %{id: msg.id, pinned: false})
  end

  defp broadcast(%DirectMessage{conversation_id: id}, event, payload) do
    DissonanceWeb.Endpoint.broadcast("dm:#{id}", event, payload)
    :ok
  end

  # The followers of a conversation hosted here get it, but `except` (the one that asked).
  defp relay_change(%Conversation{} = c, message_id, action, except) do
    for domain <- followers(c), domain != except do
      Outbox.enqueue(domain, "dm.message", %{
        "conversation" => c.id,
        "message" => message_id,
        "action" => action
      })
    end

    :ok
  end

  # ---------------------------------------------------------------------------

  defp bytes(value) when is_binary(value), do: Base.decode64(value)
  defp bytes(_), do: :error

  defp optional_bytes(nil), do: {:ok, nil}
  defp optional_bytes(value), do: bytes(value)

  defp ids(list) when is_list(list),
    do: if(Enum.all?(list, &is_binary/1), do: list, else: :invalid)

  defp ids(_), do: :invalid

  defp decode(value) when is_binary(value) do
    case Base.decode64(value) do
      {:ok, bytes} -> bytes
      :error -> nil
    end
  end

  defp decode(_), do: nil

  defp naive(value) when is_binary(value) do
    case NaiveDateTime.from_iso8601(value) do
      {:ok, at} -> NaiveDateTime.truncate(at, :second)
      _ -> NaiveDateTime.utc_now() |> NaiveDateTime.truncate(:second)
    end
  end

  defp naive(_), do: NaiveDateTime.utc_now() |> NaiveDateTime.truncate(:second)

  defp since(value) when is_binary(value) do
    case DateTime.from_iso8601(value) do
      {:ok, at, _} -> DateTime.truncate(at, :second)
      _ -> nil
    end
  end

  defp since(_), do: nil
end
