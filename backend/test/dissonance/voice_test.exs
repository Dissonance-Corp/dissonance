defmodule Dissonance.VoiceTest do
  use Dissonance.DataCase, async: true

  alias Dissonance.Accounts.User
  alias Dissonance.Servers
  alias Dissonance.Channels
  alias Dissonance.Voice

  defp insert_user(overrides \\ %{}) do
    attrs =
      %{
        email: "user_#{System.unique_integer([:positive])}@example.com",
        google_sub: "sub_#{System.unique_integer([:positive])}",
        display_name: "User #{System.unique_integer([:positive])}"
      }
      |> Map.merge(overrides)

    %User{}
    |> User.changeset(attrs)
    |> Repo.insert!()
  end

  defp claims(%{token: token}) do
    [_header, payload, _sig] = String.split(token, ".")
    payload |> Base.url_decode64!(padding: false) |> Jason.decode!()
  end

  describe "issue_token/2" do
    test "issues token for server owner in a voice channel" do
      owner = insert_user()
      {:ok, server} = Servers.create_server(owner, %{name: "Voice Server"})
      {:ok, channel} = Channels.create_channel(server, %{name: "Lounge", type: "voice"})

      assert {:ok, res} = Voice.issue_token(channel.id, owner)
      assert is_binary(res.token)
      assert res.room == channel.id
      assert res.canSpeak == true
    end

    test "token lets the client publish its mute/deafen state via metadata" do
      owner = insert_user()
      {:ok, server} = Servers.create_server(owner, %{name: "Voice Server"})
      {:ok, channel} = Channels.create_channel(server, %{name: "Lounge", type: "voice"})

      {:ok, res} = Voice.issue_token(channel.id, owner)
      [_header, payload, _sig] = String.split(res.token, ".")
      claims = payload |> Base.url_decode64!(padding: false) |> Jason.decode!()

      assert claims["video"]["canUpdateOwnMetadata"] == true
      assert claims["video"]["room"] == channel.id
    end

    test "the owner may publish microphone, camera and screen" do
      owner = insert_user()
      {:ok, server} = Servers.create_server(owner, %{name: "Voice Server"})
      {:ok, channel} = Channels.create_channel(server, %{name: "Lounge", type: "voice"})

      {:ok, res} = Voice.issue_token(channel.id, owner)

      assert res.canVideo == true
      assert claims(res)["video"]["canPublish"] == true

      assert Enum.sort(claims(res)["video"]["canPublishSources"]) ==
               ["camera", "microphone", "screen_share", "screen_share_audio"]
    end

    test "without the video permission only the microphone can be published" do
      owner = insert_user()
      member = insert_user()
      {:ok, server} = Servers.create_server(owner, %{name: "Voice Server"})
      {:ok, channel} = Channels.create_channel(server, %{name: "Lounge", type: "voice"})
      {:ok, _} = Servers.add_member(server, member)

      # The default role (@everyone) does not include "Vídeo".
      {:ok, res} = Voice.issue_token(channel.id, member)

      assert res.canVideo == false
      assert claims(res)["video"]["canPublishSources"] == ["microphone"]
    end

    test "without speak or video nothing can be published" do
      owner = insert_user()
      member = insert_user()
      {:ok, server} = Servers.create_server(owner, %{name: "Voice Server"})
      {:ok, channel} = Channels.create_channel(server, %{name: "Lounge", type: "voice"})
      {:ok, _} = Servers.add_member(server, member)

      default = Servers.get_default_role(server)
      {:ok, _} = default |> Ecto.Changeset.change(permissions: Dissonance.Servers.Permissions.connect_voice()) |> Repo.update()

      {:ok, res} = Voice.issue_token(channel.id, member)

      assert res.canSpeak == false
      assert claims(res)["video"]["canPublish"] == false
      assert claims(res)["video"]["canPublishSources"] == []
    end

    test "returns error for text channel" do
      owner = insert_user()
      {:ok, server} = Servers.create_server(owner, %{name: "Text Server"})
      {:ok, channel} = Channels.create_channel(server, %{name: "general", type: "text"})

      assert {:error, :not_a_voice_channel} = Voice.issue_token(channel.id, owner)
    end

    test "returns error for non-member" do
      owner = insert_user()
      non_member = insert_user()
      {:ok, server} = Servers.create_server(owner, %{name: "Voice Server"})
      {:ok, channel} = Channels.create_channel(server, %{name: "Lounge", type: "voice"})

      assert {:error, :not_a_member} = Voice.issue_token(channel.id, non_member)
    end
  end
end
