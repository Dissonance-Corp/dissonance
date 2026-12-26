defmodule DissonanceWeb.UserSocket do
  use Phoenix.Socket

  channel "channel:*",  DissonanceWeb.ChannelChannel
  channel "dm:*",       DissonanceWeb.DmChannel
  channel "user:*",     DissonanceWeb.UserChannel
  channel "presence:*", DissonanceWeb.PresenceChannel

  @impl true
  def connect(params, socket, connect_info) do
    ip = DissonanceWeb.ClientIP.from_socket(connect_info)

    cond do
      # An address an admin blocked (Dissonance.Security): no socket either.
      Dissonance.Security.blocked?(ip) ->
        Dissonance.Security.record(:blocked, ip)
        :error

      true ->
        with :error <- sign_in(params, socket, connect_info) do
          Dissonance.Security.record(:socket_refused, ip)
          :error
        end
    end
  end

  # The native apps: the session token. A guest of another instance has its own socket
  # (`/socket/guest`, DissonanceWeb.GuestSocket) and never comes in here, by token or cookie.
  defp sign_in(%{"token" => token}, socket, _connect_info) do
    case Dissonance.Accounts.get_user_by_session_token(token) do
      {:ok, user} -> if Dissonance.Accounts.User.guest?(user), do: :error, else: {:ok, signed_in(socket, user, token)}
      {:error, _} -> :error
    end
  end

  # The web app: the session cookie (`connect_info.session`, see Endpoint). Without a valid
  # session the connection is refused. It used to open anyway, with no user, and every
  # channel refused the join: a socket that could do nothing, kept open by anyone.
  defp sign_in(_params, socket, connect_info) do
    token =
      case connect_info do
        %{session: %{"token" => t}} -> t
        %{session: %{token: t}} -> t
        _ -> nil
      end

    case is_binary(token) && Dissonance.Accounts.get_user_by_session_token(token) do
      # A guest of another instance never comes in through a cookie (docs/federation.md 7.4).
      {:ok, user} -> if Dissonance.Accounts.User.guest?(user), do: :error, else: {:ok, signed_in(socket, user, token)}
      _ -> :error
    end
  end

  defp signed_in(socket, user, token) do
    socket
    |> assign(:current_user, user)
    |> assign(:socket_id, Dissonance.Accounts.session_socket_id(token))
  end

  # One id per session: logging out or revoking access closes the sockets of that session
  # (Accounts broadcasts "disconnect" to it), and other devices stay connected.
  @impl true
  def id(%{assigns: %{socket_id: id}}) when is_binary(id), do: id
  def id(_socket), do: nil
end
