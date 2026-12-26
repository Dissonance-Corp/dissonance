defmodule DissonanceWeb.ChannelCase do
  @moduledoc """
  Helper for Phoenix channel tests.
  Provides `connect_authenticated_socket/1` and fixtures.
  """

  use ExUnit.CaseTemplate

  using do
    quote do
      use DissonanceWeb.ChannelCase
      import DissonanceWeb.ChannelCase
      alias Dissonance.Repo
    end
  end

  setup tags do
    pid = Ecto.Adapters.SQL.Sandbox.start_owner!(Dissonance.Repo, shared: not tags[:async])
    on_exit(fn -> Ecto.Adapters.SQL.Sandbox.stop_owner(pid) end)

    :ok
  end
end
