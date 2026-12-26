defmodule DissonanceWeb.GuestSocket do
  @moduledoc """
  The socket of a guest whose web app is another instance's (docs/federation.md 7.4), at
  `/socket/guest`. Pages of the instances this one talks to may open it
  (`OriginCheck.socket_origin?/1`), and it signs in with a guest session's token only: no
  cookie session is read here, so a page of another site can never open a socket as one of this
  instance's own people. `UserSocket`, at `/socket`, keeps accepting this instance's own pages
  only.
  """
  use Phoenix.Socket

  # The channels of `UserSocket`, except direct messages: a guest has none here
  # (`DissonanceWeb.GuestGuard`).
  channel "channel:*", DissonanceWeb.ChannelChannel
  channel "user:*", DissonanceWeb.UserChannel
  channel "presence:*", DissonanceWeb.PresenceChannel

  @impl true
  def connect(%{"token" => token}, socket, _connect_info) when is_binary(token) do
    case Dissonance.Accounts.get_user_by_session_token(token) do
      {:ok, %Dissonance.Accounts.User{} = user} ->
        if Dissonance.Accounts.User.guest?(user) do
          {:ok,
           socket
           |> assign(:current_user, user)
           |> assign(:socket_id, Dissonance.Accounts.session_socket_id(token))}
        else
          :error
        end

      _ ->
        :error
    end
  end

  def connect(_params, _socket, _connect_info), do: :error

  # Ending the session closes the socket, as for `UserSocket`.
  @impl true
  def id(socket), do: socket.assigns[:socket_id]
end
