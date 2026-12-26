defmodule Dissonance.ScreenCast do
  @moduledoc """
  Sends a call's shared screen (picture and audio) to a TV through Chromecast.

  The **Sender** (the viewer's browser, already signed in) asks for a short-lived *launch token*
  with `launch/2` and hands it to the Receiver in the Cast `LoadRequest`'s `customData`. The
  **Receiver** (a page on the Chromecast, no user session) trades it with `authorize/1` for a
  read-only, hidden LiveKit token and joins the call's room as a spectator, playing the screen
  share it finds there.

  The launch token names a voice channel and a user. Nothing else is trusted from it: the access
  to the channel is checked again when it is traded (`Dissonance.Voice.issue_cast_token/2`), so a
  user who lost access to the call in the meantime gets nothing. It also works only once.

  The user has to be in that call themselves, when asking for the launch token and when it is
  traded (`Dissonance.Voice.in_call?/2`, asked of LiveKit): the spectator is hidden from the
  others, so it only ever stands next to someone they can see. It leaves the room with them.
  """

  alias Dissonance.Accounts.User
  alias Dissonance.Repo
  alias Dissonance.ScreenCast.UsedLaunches
  alias Dissonance.Voice

  @launch_ttl 120
  @launch_salt "dissonance screen cast launch"
  @max_sharer_bytes 128

  @doc "The Cast application id registered in the Google Cast console (`CAST_APPLICATION_ID`), or nil."
  def application_id, do: env("CAST_APPLICATION_ID")

  @doc "Where the Receiver is hosted (`CAST_RECEIVER_URL`), or nil."
  def receiver_url, do: env("CAST_RECEIVER_URL")

  @doc "Cast works only when both the application id and the Receiver's address are configured."
  def enabled?, do: application_id() != nil and receiver_origin() != nil

  @doc "The Receiver's origin (`scheme://host[:port]`), the only one allowed to call its endpoints."
  def receiver_origin do
    with url when is_binary(url) <- receiver_url(),
         %URI{scheme: scheme, host: host, port: port} when is_binary(scheme) and is_binary(host) <- URI.parse(url) do
      base = String.downcase(scheme) <> "://" <> String.downcase(host)
      if port in [nil, URI.default_port(scheme)], do: base, else: "#{base}:#{port}"
    else
      _ -> nil
    end
  end

  @doc "What the web client needs to offer Cast. The application id is public (it is in every Sender)."
  def public_config do
    if enabled?(), do: %{enabled: true, applicationId: application_id()}, else: %{enabled: false}
  end

  @doc """
  A launch token for `user` to cast the screen shared in voice channel `channel_id`. Needs the
  same access as joining the call.

  `sharer` is the LiveKit identity of whose screen the user is watching. It only tells the
  Receiver which live to play (and so what not to download); it grants nothing.
  """
  def launch(channel_id, %User{} = user, sharer \\ nil) do
    with true <- enabled?() || {:error, :cast_disabled},
         {:ok, channel} <- joinable(channel_id, user),
         true <- Voice.in_call?(channel.id, user.id) || {:error, :not_in_call} do
      claims = %{"cid" => channel.id, "uid" => user.id, "sharer" => clean_sharer(sharer), "jti" => new_jti()}

      {:ok,
       %{
         launchToken: Phoenix.Token.sign(DissonanceWeb.Endpoint, @launch_salt, claims),
         expiresIn: @launch_ttl
       }}
    end
  end

  @doc """
  The Receiver trades the launch token for the LiveKit viewer credentials
  (`%{token, url, room, identity, sharer}`).

  Each launch token works once (`Dissonance.ScreenCast.UsedLaunches`): it is spent as soon as its
  signature checks out, before anything else, so two Receivers racing with it cannot both get in.
  """
  def authorize(launch_token) when is_binary(launch_token) do
    with {:ok, %{"cid" => cid, "uid" => uid, "jti" => jti} = claims} when is_binary(jti) <-
           Phoenix.Token.verify(DissonanceWeb.Endpoint, @launch_salt, launch_token, max_age: @launch_ttl),
         :ok <- UsedLaunches.claim(jti, @launch_ttl * 1000),
         %User{} = user <- Repo.get(User, uid),
         {:ok, grant} <- Voice.issue_cast_token(cid, user) do
      {:ok, Map.put(grant, :sharer, clean_sharer(claims["sharer"]))}
    else
      _ -> {:error, :invalid_launch}
    end
  end

  def authorize(_), do: {:error, :invalid_launch}

  defp new_jti, do: Base.url_encode64(:crypto.strong_rand_bytes(16), padding: false)

  defp clean_sharer(sharer) when is_binary(sharer) and byte_size(sharer) in 1..@max_sharer_bytes, do: sharer
  defp clean_sharer(_), do: nil

  defp joinable(channel_id, user) do
    case Voice.joinable_channel(channel_id, user) do
      {:ok, channel} -> {:ok, channel}
      :error -> {:error, :not_allowed}
    end
  end

  defp env(name) do
    case System.get_env(name) do
      value when value in [nil, ""] -> nil
      value -> String.trim(value)
    end
  end
end
