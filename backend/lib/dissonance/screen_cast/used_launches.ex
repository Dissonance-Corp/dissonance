defmodule Dissonance.ScreenCast.UsedLaunches do
  @moduledoc """
  The launch tokens already traded by a Receiver (`Dissonance.ScreenCast.authorize/1`), so each one
  works once.

  A launch token travels from the Sender to the TV over the home network. A Sender that cannot prove
  the TV is a real Chromecast (the desktop apps speak the Cast protocol themselves) could hand it to
  a fake one; making it single-use means that whoever trades it first is the only one let in, and the
  real TV then fails loudly instead of both watching.

  Each token carries a random id (`jti`). The ids live in a private ETS table owned by this process
  until the token would have expired anyway; `claim/2` is atomic (`:ets.insert_new/2`).
  """

  use GenServer

  @table __MODULE__
  @sweep_ms 60_000

  def start_link(_opts), do: GenServer.start_link(__MODULE__, :ok, name: __MODULE__)

  @doc "Marks `jti` as used for `ttl_ms`. `:ok` the first time, `:used` after that."
  def claim(jti, ttl_ms) when is_binary(jti) and is_integer(ttl_ms) do
    GenServer.call(__MODULE__, {:claim, jti, System.monotonic_time(:millisecond) + ttl_ms})
  end

  @impl true
  def init(:ok) do
    :ets.new(@table, [:set, :protected, :named_table])
    Process.send_after(self(), :sweep, @sweep_ms)
    {:ok, nil}
  end

  @impl true
  def handle_call({:claim, jti, expires_at}, _from, state) do
    reply = if :ets.insert_new(@table, {jti, expires_at}), do: :ok, else: :used
    {:reply, reply, state}
  end

  @impl true
  def handle_info(:sweep, state) do
    now = System.monotonic_time(:millisecond)
    :ets.select_delete(@table, [{{:_, :"$1"}, [{:<, :"$1", now}], [true]}])
    Process.send_after(self(), :sweep, @sweep_ms)
    {:noreply, state}
  end
end
