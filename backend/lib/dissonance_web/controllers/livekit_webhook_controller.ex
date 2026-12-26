defmodule DissonanceWeb.LiveKitWebhookController do
  @moduledoc """
  POST /api/webhooks/livekit -- room events from LiveKit (who joined and left a voice call), for
  the time-in-voice numbers of the admin BI (`Dissonance.Analytics.VoiceSessions`), and to
  check again whoever joins a server's call (`Dissonance.Voice.participant_joined/2`: a token
  from before a kick, a ban, a timeout or a silencing still opens the room). Someone leaving
  takes their Cast viewer along (`Dissonance.Voice.participant_left/2`).

  Public (LiveKit has no session): the signed token in `Authorization` is checked first, over the
  exact body, and a request that fails it is not looked at.
  """
  use DissonanceWeb, :controller

  require Logger

  alias Dissonance.Analytics.VoiceSessions

  # A direct call's room (`Dissonance.DmCalls`): who came and went, so a call whose app closed
  # without a word still ends.
  defp call_event(%{
         "event" => "participant_left",
         "room" => %{"name" => room},
         "participant" => %{"identity" => id}
       }),
       do: Dissonance.DmCalls.participant_left(room, id)

  defp call_event(%{
         "event" => "participant_joined",
         "room" => %{"name" => room},
         "participant" => %{"identity" => id}
       }),
       do: Dissonance.DmCalls.participant_joined(room, id)

  defp call_event(_), do: :ok

  defp voice_event(%{
         "event" => "participant_joined",
         "room" => %{"name" => room},
         "participant" => %{"identity" => id}
       }),
       do: Dissonance.Voice.participant_joined(room, id)

  defp voice_event(%{
         "event" => "participant_left",
         "room" => %{"name" => room},
         "participant" => %{"identity" => id}
       }),
       do: Dissonance.Voice.participant_left(room, id)

  defp voice_event(_), do: :ok

  def create(conn, params) do
    authorization = conn |> get_req_header("authorization") |> List.first()

    case VoiceSessions.verify(conn.assigns[:raw_body] || "", authorization) do
      :ok ->
        VoiceSessions.apply_event(params)
        call_event(params)
        voice_event(params)
        send_resp(conn, :ok, "")

      {:error, reason} ->
        Logger.warning("[LiveKit] webhook rejected reason=#{reason}")
        send_resp(conn, :unauthorized, "")
    end
  end
end
