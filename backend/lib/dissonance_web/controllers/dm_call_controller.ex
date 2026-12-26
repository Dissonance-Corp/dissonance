defmodule DissonanceWeb.DmCallController do
  @moduledoc """
  Calls between two friends from their direct conversation (`Dissonance.DmCalls`).

    * `GET /api/dm-calls`: the calls I am part of (an app starting up rings or offers to rejoin).
    * `POST /api/dm/:id/call` `{video}`: call the other person (or answer them, if they are
      calling me). Answers `{data: {call, voice}}`: `voice` is the same as a voice channel's token
      (`/api/channels/:id/voice/token`), for the call's own room.
    * `POST /api/dm/:id/call/accept`: answer; `{data: {call, voice}}`.
    * `POST /api/dm/:id/call/join`: back into a call going on (reload, dropped network); `{data: {call, voice}}`.
    * `POST /api/dm/:id/call/decline`: say no to it ringing.
    * `POST /api/dm/:id/call/leave`: leave it (or give up calling).

  In an end-to-end encrypted conversation the call is encrypted with a key from the
  conversation's group (docs/e2ee.md §16): an app gets a token for it only when it says it
  encrypts calls (`{"e2ee": "mls1"}` in the body of the three requests that give one).
  Another app would join unencrypted, hear nothing and be heard by nobody: it gets
  `409 update_required`, before anything rings.

  In a conversation hosted on another instance the call is there: the same requests are
  passed to it (`Dissonance.Federation.DirectCalls`), and the room it answers is on its LiveKit.
  """

  use DissonanceWeb, :controller

  alias Dissonance.DmCalls
  alias Dissonance.Federation.DirectCalls

  def index(conn, _params) do
    user = conn.assigns.current_user
    json(conn, %{data: DmCalls.list_for(user) ++ DirectCalls.list_for(user)})
  end

  def start(conn, %{"id" => id} = params) do
    user = conn.assigns.current_user

    if encrypts?(id, params), do: started(conn, id, user, params), else: update_required(conn)
  end

  defp started(conn, id, user, params) do
    case elsewhere(id, user, "start", params) ||
           DmCalls.start(id, user, params["video"] in [true, "true"]) do
      {:remote, answer} -> remote(conn, answer)
      {:ok, call} -> joined(conn, id, user, call)
      {:error, :not_found} -> refuse(conn, :not_found, "not_found")
      {:error, :not_direct} -> refuse(conn, :unprocessable_entity, "not_direct")
      {:error, :not_friends} -> refuse(conn, :forbidden, "not_friends")
    end
  end

  def accept(conn, %{"id" => id} = params) do
    user = conn.assigns.current_user

    cond do
      not encrypts?(id, params) -> update_required(conn)
      true -> accepted(conn, id, user)
    end
  end

  defp accepted(conn, id, user) do
    case elsewhere(id, user, "accept", %{}) || DmCalls.accept(id, user) do
      {:remote, answer} -> remote(conn, answer)
      {:ok, call} -> joined(conn, id, user, call)
      {:error, :no_call} -> refuse(conn, :not_found, "no_call")
    end
  end

  def join(conn, %{"id" => id} = params) do
    user = conn.assigns.current_user

    cond do
      not encrypts?(id, params) -> update_required(conn)
      true -> rejoined(conn, id, user)
    end
  end

  defp rejoined(conn, id, user) do
    case elsewhere(id, user, "join", %{}) || DmCalls.rejoin(id, user) do
      {:remote, answer} -> remote(conn, answer)
      {:ok, call} -> joined(conn, id, user, call)
      {:error, :no_call} -> refuse(conn, :not_found, "no_call")
    end
  end

  # An encrypted conversation's call is only for an app that encrypts calls.
  defp encrypts?(id, params),
    do: params["e2ee"] == "mls1" or not Dissonance.E2ee.Conversations.encrypted?(id)

  defp update_required(conn), do: refuse(conn, :conflict, "update_required")

  def decline(conn, %{"id" => id}) do
    user = conn.assigns.current_user

    case elsewhere(id, user, "decline", %{}) || DmCalls.decline(id, user) do
      {:remote, :ok} -> send_resp(conn, :no_content, "")
      {:remote, answer} -> remote(conn, answer)
      :ok -> send_resp(conn, :no_content, "")
      {:error, :no_call} -> refuse(conn, :not_found, "no_call")
    end
  end

  def leave(conn, %{"id" => id}) do
    user = conn.assigns.current_user

    if Dissonance.ChatAccess.can_access?(user, "dm", id) do
      case elsewhere(id, user, "leave", %{}) do
        nil -> :ok = DmCalls.leave(id, user)
        _ -> :ok
      end

      send_resp(conn, :no_content, "")
    else
      conn |> put_status(:not_found) |> json(%{error: "not_found"})
    end
  end

  # A conversation hosted on another instance: the call is there (nil: it is here).
  defp elsewhere(id, user, action, params) do
    case DirectCalls.elsewhere(id, user) do
      nil -> nil
      c -> {:remote, DirectCalls.forward(c, user, action, params)}
    end
  end

  # What the hub answered: its call (in this instance's ids) and the token for its room.
  defp remote(conn, {:ok, %{call: call, voice: voice}}),
    do: json(conn, %{data: %{call: call, voice: voice}})

  defp remote(conn, :ok), do: send_resp(conn, :no_content, "")
  defp remote(conn, {:error, :no_call}), do: refuse(conn, :not_found, "no_call")
  defp remote(conn, {:error, :not_found}), do: refuse(conn, :not_found, "not_found")
  defp remote(conn, {:error, :not_direct}), do: refuse(conn, :unprocessable_entity, "not_direct")
  defp remote(conn, {:error, :not_friends}), do: refuse(conn, :forbidden, "not_friends")
  defp remote(conn, {:error, _}), do: refuse(conn, :bad_gateway, "unreachable")

  # The call, and what the app needs to enter its room: the same shape as a voice channel's token.
  defp joined(conn, id, user, call) do
    room = DmCalls.room(id)

    voice = %{
      token:
        Dissonance.Voice.generate_livekit_token(room, user, can_speak: true, can_video: true),
      url: System.get_env("LIVEKIT_URL", "http://localhost:7880"),
      room: room,
      canSpeak: true,
      canVideo: true,
      serverMuted: false
    }

    json(conn, %{data: %{call: call, voice: voice}})
  end

  defp refuse(conn, status, error), do: conn |> put_status(status) |> json(%{error: error})
end
