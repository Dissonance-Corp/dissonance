defmodule DissonanceWeb.ServerActivityController do
  @moduledoc """
  GET /api/me/server-activity — voice channels and unread counts for the
  servers of the current user (drives the server list icons).
  """

  use DissonanceWeb, :controller

  alias Dissonance.ServerActivity

  def index(conn, _params) do
    activity = ServerActivity.for_user(conn.assigns.current_user)

    json(conn, %{
      data: %{
        voiceChannels:
          Enum.map(activity.voice_channels, &%{channelId: &1.channel_id, serverId: &1.server_id}),
        unread:
          Enum.map(
            activity.unread,
            &%{channelId: &1.channel_id, serverId: &1.server_id, count: &1.count}
          )
      }
    })
  end
end
