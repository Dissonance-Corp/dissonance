defmodule Dissonance.Plans do
  @moduledoc """
  What each server may use on this instance (docs/hosting-plans.md).

  Every server has a plan: `"legacy"` (it existed before billing was turned on: no new
  limits), `"free"`, `"trial"` (a new server's first days as a paid one, when its owner
  wants them) or `"paid"`. What a plan limits lives in the `plans` table, not here:
  a number for a limit, `false` for something the plan does not include, and a missing
  key for "not limited by this plan". A paid server's member limit is its seats, and
  never below the free plan's.

  **Every member takes a seat.** A paid server whose seats are fewer than its members
  (`seats_short/1`: a subscription of several ended, or a purchase was paid after the
  server grew) is limited as a free one until the seats cover the members again. Nothing
  is deleted and nobody is removed, as when a server falls back to the free plan.

  **With billing off (the default, `BILLING` unset) nothing is limited**, whatever the
  plan says, and no query is made. That is every self-hosted instance.

  The rest of the backend asks before letting something through:

      Plans.check(server, :members, fn -> Plans.member_count(server.id) end)
      #=> :ok | {:error, {:plan_limit, :members, 10}}

  and `DissonanceWeb.PlanLimit` turns that refusal into an answer for the apps.
  """

  # Only `from`: this module has a `limit/3` of its own.
  import Ecto.Query, only: [from: 2]

  alias Dissonance.Channels.Channel
  alias Dissonance.Messaging.Message
  alias Dissonance.Plans.Plan
  alias Dissonance.Repo
  alias Dissonance.Servers.{Server, ServerMember}

  @limits ~w(members text_channels voice_channels messages_shown emojis stickers sounds
             gif_searches_per_day owned_servers)a
  @switches ~w(custom_cover clips)a
  @known Map.new(@limits ++ @switches, &{Atom.to_string(&1), &1})

  @plans ~w(legacy free trial paid)
  # The plans that count toward "free servers one person can own".
  @free_plans ~w(free trial)
  @default_trial_days 3

  def plans, do: @plans

  @doc "Whether this instance charges for hosting. Off unless `BILLING=on`."
  def billing?, do: Application.get_env(:dissonance, __MODULE__, [])[:billing] == true

  @doc "The plan a server is created with: free where hosting is charged, legacy elsewhere."
  def initial_plan, do: if(billing?(), do: "free", else: "legacy")

  @doc """
  How many days a trial lasts (the `days` of the trial plan's row), or nil where there is
  no trial to offer: billing off, or no trial plan.
  """
  def trial_days do
    if billing?() do
      case Repo.get(Plan, "trial") do
        %Plan{limits: %{"days" => days}} when is_integer(days) and days > 0 -> days
        %Plan{} -> @default_trial_days
        nil -> nil
      end
    end
  end

  @doc """
  The plan and the end of the trial a new server starts with. With `trial?` (the owner
  asked for it) and a trial on offer, it is on trial for `trial_days/0`; otherwise it
  starts as `initial_plan/0` says. A server has one trial: this one, at its creation.
  """
  def start(trial?) do
    case trial? && trial_days() do
      days when is_integer(days) ->
        ends =
          DateTime.utc_now() |> DateTime.add(days * 86_400, :second) |> DateTime.truncate(:second)

        {"trial", ends}

      _ ->
        {initial_plan(), nil}
    end
  end

  @doc """
  Puts the servers whose trial is over on the free plan. What they made during the trial
  stays; what is over the free limits just can't grow. Returns the servers it changed.
  """
  def expire_trials do
    now = DateTime.utc_now() |> DateTime.truncate(:second)

    due =
      Repo.all(
        from(s in Server,
          where: s.plan == "trial" and (is_nil(s.trial_ends_at) or s.trial_ends_at <= ^now)
        )
      )

    for server <- due do
      {:ok, free} = set_plan(server, "free")
      # The members' apps read the server (and its plan) again.
      Dissonance.ServerEvents.server_changed(free.id)
      free
    end
  end

  @doc """
  The servers whose trial ends within a day and whose owner was not told yet, marked as
  told: each comes back from this once.
  """
  def trials_ending do
    now = DateTime.utc_now() |> DateTime.truncate(:second)
    tomorrow = DateTime.add(now, 86_400, :second)

    due =
      Repo.all(
        from(s in Server,
          where:
            s.plan == "trial" and is_nil(s.trial_warned_at) and s.trial_ends_at > ^now and
              s.trial_ends_at <= ^tomorrow
        )
      )

    ids = Enum.map(due, & &1.id)

    if ids != [],
      do: Repo.update_all(from(s in Server, where: s.id in ^ids), set: [trial_warned_at: now])

    due
  end

  @doc "The server's plan as the apps see it: nil with billing off (there are no plans then)."
  def name(%Server{plan: plan}), do: if(billing?(), do: plan)

  @doc """
  Every plan's limits, read once: pass it to `limits/2` and friends when asking about
  several servers. Empty with billing off.
  """
  def table do
    if billing?(), do: Map.new(Repo.all(Plan), &{&1.key, parse(&1.limits)}), else: %{}
  end

  @doc """
  What limits `server` (a `%Server{}` or its id): `%{members: 10, clips: false, …}`.
  Empty with billing off, and for a plan that limits nothing.
  """
  def limits(server, table \\ nil) do
    with true <- billing?(),
         %Server{} = server <- load(server) do
      table = table || table()

      case effective_plan(server) do
        "paid" ->
          # Seats only add room: never fewer members than a free server takes, nor a
          # limit where the free plan has none.
          free = get_in(table, ["free", :members])
          table |> Map.get("paid", %{}) |> Map.put(:members, free && max(server.seats || 0, free))

        plan ->
          Map.get(table, plan, %{})
      end
    else
      _ -> %{}
    end
  end

  @doc """
  How many seats a paid server lacks for its members: 0 when every member has one, and
  for a server on any other plan (and with billing off).
  """
  def seats_short(%Server{plan: "paid", id: id, seats: seats}) do
    if billing?(), do: max(member_count(id) - (seats || 0), 0), else: 0
  end

  def seats_short(_server), do: 0

  # The plan whose limits hold: the free one for a paid server without a seat for
  # every member.
  defp effective_plan(%Server{plan: "paid"} = server),
    do: if(seats_short(server) > 0, do: "free", else: "paid")

  defp effective_plan(%Server{plan: plan}), do: plan

  @doc "The plan's number for `key`, or nil when the plan does not limit it."
  def limit(server, key, table \\ nil) when key in @limits,
    do: Map.get(limits(server, table), key)

  @doc "The smaller of the plan's limit and `ceiling`, the limit every server has anyway."
  def cap(server, key, ceiling) when key in @limits do
    case limit(server, key) do
      nil -> ceiling
      max -> min(max, ceiling)
    end
  end

  @doc "Whether the plan includes `key` (the cover, clips). Yes unless the plan says no."
  def allows?(server, key, table \\ nil) when key in @switches,
    do: Map.get(limits(server, table), key, true)

  @doc """
  May `server`, which has `count` of `key` now, take one more?
  `:ok` or `{:error, {:plan_limit, key, max}}`. `count` may be a function: it is called
  only when the plan limits `key`, so an instance without plans counts nothing.
  """
  def check(server, key, count) when key in @limits do
    case limit(server, key) do
      nil -> :ok
      max -> if current(count) < max, do: :ok, else: {:error, {:plan_limit, key, max}}
    end
  end

  defp current(count) when is_function(count, 0), do: count.()
  defp current(count) when is_integer(count), do: count

  @doc "`:ok`, or the refusal when the plan does not include `key`."
  def check_allowed(server, key) when key in @switches do
    if allows?(server, key), do: :ok, else: {:error, {:plan_limit, key, nil}}
  end

  # ---------------------------------------------------------------------------
  # What is counted
  # ---------------------------------------------------------------------------

  @doc "The server's members. A platform admin inside hidden is not one."
  def member_count(server_id) do
    Repo.aggregate(
      from(m in ServerMember, where: m.server_id == ^server_id and not m.hidden),
      :count
    )
  end

  @doc "The server's channels of `type` (\"text\", \"voice\")."
  def channel_count(server_id, type) do
    Repo.aggregate(
      from(c in Channel, where: c.server_id == ^server_id and c.type == ^type),
      :count
    )
  end

  @doc "The limit that holds channels of `type`, or nil (polls channels, threads)."
  def channel_limit_key("text"), do: :text_channels
  def channel_limit_key("voice"), do: :voice_channels
  def channel_limit_key(_), do: nil

  @doc "What the server uses of each counted limit."
  def usage(%Server{id: id}) do
    count = fn schema -> Repo.aggregate(from(x in schema, where: x.server_id == ^id), :count) end

    %{
      members: member_count(id),
      text_channels: channel_count(id, "text"),
      voice_channels: channel_count(id, "voice"),
      emojis: count.(Dissonance.Emojis.Emoji),
      stickers: count.(Dissonance.Stickers.Sticker),
      sounds: count.(Dissonance.Soundboard.Sound)
    }
  end

  # ---------------------------------------------------------------------------
  # Free servers per person
  # ---------------------------------------------------------------------------

  @doc """
  May `user_id` own one more free server? The limit is the free plan's `owned_servers`;
  legacy and paid servers are not counted.
  """
  def check_owner(user_id) do
    with true <- billing?(),
         max when is_integer(max) <- get_in(table(), ["free", :owned_servers]),
         owned when owned >= max <- owned_free_count(user_id) do
      {:error, {:plan_limit, :owned_servers, max}}
    else
      _ -> :ok
    end
  end

  @doc "`check_owner/1` for someone about to receive `server`: only a free server counts."
  def check_new_owner(%Server{plan: plan}, user_id) do
    if plan in @free_plans, do: check_owner(user_id), else: :ok
  end

  defp owned_free_count(user_id) do
    Repo.aggregate(
      from(s in Server, where: s.owner_id == ^user_id and s.plan in @free_plans),
      :count
    )
  end

  # ---------------------------------------------------------------------------
  # GIF searches per person
  # ---------------------------------------------------------------------------

  @doc """
  How many GIF searches `user_id` may make in a day, or nil for no limit.

  A search is not made in a server (the picker also opens in direct messages), so this
  limit follows the person: none for whoever is in a server whose plan sets none (a
  legacy or a paid one), the largest of their servers' plans otherwise, and the free
  plan's for someone in no server at all.
  """
  def gif_searches_per_day(user_id) do
    if billing?() do
      table = table()
      of = fn plan -> get_in(table, [plan, :gif_searches_per_day]) end

      # A paid server without a seat for every member counts as a free one here too.
      plans =
        Repo.all(
          from(m in ServerMember,
            join: s in Server,
            on: s.id == m.server_id,
            where: m.user_id == ^user_id and not m.hidden,
            distinct: true,
            select: s
          )
        )
        |> Enum.map(&effective_plan/1)
        |> Enum.uniq()

      limits = if plans == [], do: [of.("free")], else: Enum.map(plans, of)
      if Enum.any?(limits, &is_nil/1), do: nil, else: Enum.max(limits)
    end
  end

  # ---------------------------------------------------------------------------
  # Clips and the cover
  # ---------------------------------------------------------------------------

  @doc """
  `:ok`, or the refusal when `attachments` (as a message carries them) hold a clip of a
  live and the server's plan has no clips. `server` is a `%Server{}` or its id.
  """
  def check_clips(server, attachments) do
    if billing?() and clip?(attachments), do: check_allowed(server, :clips), else: :ok
  end

  # A clip is an attachment that asks to expire (`Dissonance.Messaging.Attachment`).
  defp clip?(attachments) when is_list(attachments) do
    Enum.any?(attachments, fn
      %{} = a -> (a["expires"] || Map.get(a, :expires)) == "1d"
      _ -> false
    end)
  end

  defp clip?(_), do: false

  @doc """
  The cover the apps show, `{from, to}`: the server's own where the plan includes one,
  the default (`{nil, nil}`) elsewhere. The stored colors stay for when it is paid again.
  """
  def cover(%Server{} = server, table \\ nil) do
    if allows?(server, :custom_cover, table),
      do: {server.banner_from, server.banner_to},
      else: {nil, nil}
  end

  # ---------------------------------------------------------------------------
  # The message window
  # ---------------------------------------------------------------------------

  @doc """
  The moment before which `server`'s messages are not shown, or nil when all are.

  A plan with `messages_shown` shows the server's newest N messages, counted over all its
  channels and threads. Older ones stay in the database and come back when the plan
  changes. A deleted message keeps its place in the count (it is still a row), so deleting
  one does not bring an older one back.

  The answer is kept for a few seconds (`:plans_cutoff_cache_seconds`): it only moves
  forward as messages arrive, and a server may show a handful more than N meanwhile.
  """
  def messages_cutoff(%Server{id: id} = server) do
    case limit(server, :messages_shown) do
      nil -> nil
      max -> cached_cutoff(id, max)
    end
  end

  def messages_cutoff(server_id) when is_binary(server_id) do
    if billing?(),
      do: with(%Server{} = server <- Repo.get(Server, server_id), do: messages_cutoff(server))
  end

  def messages_cutoff(_), do: nil

  @doc "`messages_cutoff/1` for the server a channel (or thread) belongs to."
  def messages_cutoff_for_channel(channel_id) do
    if billing?() do
      server =
        Repo.one(
          from(c in Channel,
            join: s in Server,
            on: s.id == c.server_id,
            where: c.id == ^channel_id,
            select: s
          )
        )

      messages_cutoff(server)
    end
  end

  defp cached_cutoff(server_id, max) do
    case Application.get_env(:dissonance, :plans_cutoff_cache_seconds, 30) do
      seconds when is_integer(seconds) and seconds > 0 ->
        key = "plans:cutoff:#{server_id}:#{max}"

        case cache_get(key) do
          {:ok, cutoff} ->
            cutoff

          :miss ->
            cutoff = compute_cutoff(server_id, max)
            value = if cutoff, do: NaiveDateTime.to_iso8601(cutoff), else: "-"
            Redix.command(:redix, ["SET", key, value, "EX", Integer.to_string(seconds)])
            cutoff
        end

      _ ->
        compute_cutoff(server_id, max)
    end
  end

  # Redis down or an unreadable value is a miss: the cutoff is computed.
  defp cache_get(key) do
    case Redix.command(:redix, ["GET", key]) do
      {:ok, "-"} ->
        {:ok, nil}

      {:ok, iso} when is_binary(iso) ->
        case NaiveDateTime.from_iso8601(iso) do
          {:ok, cutoff} -> {:ok, cutoff}
          _ -> :miss
        end

      _ ->
        :miss
    end
  end

  # A plan that shows no messages at all.
  defp compute_cutoff(_server_id, max) when max <= 0, do: ~N[9999-12-31 23:59:59]

  # When the Nth newest message was sent; nil while the server has fewer. Each channel
  # gives at most its newest N through the (channel_id, inserted_at, id) index, so the
  # work is bounded however much history the server keeps.
  defp compute_cutoff(server_id, max) do
    newest =
      from(m in Message,
        where: m.channel_id == parent_as(:channel).id,
        order_by: [desc: m.inserted_at, desc: m.id],
        limit: ^max,
        select: %{inserted_at: m.inserted_at, id: m.id}
      )

    Repo.one(
      from(c in Channel,
        as: :channel,
        inner_lateral_join: t in subquery(newest),
        on: true,
        where: c.server_id == ^server_id,
        order_by: [desc: t.inserted_at, desc: t.id],
        offset: ^(max - 1),
        limit: 1,
        select: t.inserted_at
      )
    )
  end

  # ---------------------------------------------------------------------------
  # Changing a plan
  # ---------------------------------------------------------------------------

  @doc "Puts `server` on `plan` with `seats` (billing does this; nothing a member can ask for)."
  def set_plan(%Server{} = server, plan, seats \\ 0) do
    server |> Server.plan_changeset(%{plan: plan, seats: seats}) |> Repo.update()
  end

  @doc """
  The server, read inside a transaction and held until it ends where plans apply, so two
  people joining at once can't both take the last place.
  """
  def lock_server!(server_id) do
    if billing?(),
      do: Repo.one!(from(s in Server, where: s.id == ^server_id, lock: "FOR UPDATE")),
      else: Repo.get!(Server, server_id)
  end

  # ---------------------------------------------------------------------------
  # For the apps
  # ---------------------------------------------------------------------------

  @json_keys %{
    members: "members",
    text_channels: "textChannels",
    voice_channels: "voiceChannels",
    messages_shown: "messagesShown",
    emojis: "emojis",
    stickers: "stickers",
    sounds: "sounds",
    gif_searches_per_day: "gifSearchesPerDay",
    owned_servers: "ownedServers",
    custom_cover: "customCover",
    clips: "clips"
  }

  @doc "A limit's name as the apps receive it (`:text_channels` is `\"textChannels\"`)."
  def json_key(key), do: Map.fetch!(@json_keys, key)

  @doc "A map of limits or of usage, with the apps' names."
  def to_json(map), do: Map.new(map, fn {key, value} -> {json_key(key), value} end)

  # ---------------------------------------------------------------------------

  defp load(%Server{} = server), do: server
  defp load(id) when is_binary(id), do: Repo.get(Server, id)
  defp load(_), do: nil

  # What the table holds, with only the names and kinds of value this module knows.
  defp parse(limits) when is_map(limits) do
    for {name, value} <- limits,
        key = @known[name],
        valid?(key, value),
        into: %{},
        do: {key, value}
  end

  defp parse(_), do: %{}

  defp valid?(key, value) when key in @limits, do: is_integer(value) and value >= 0
  defp valid?(key, value) when key in @switches, do: is_boolean(value)
end
