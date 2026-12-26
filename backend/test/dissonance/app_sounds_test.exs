defmodule Dissonance.AppSoundsTest do
  use Dissonance.DataCase, async: true

  alias Dissonance.AppSounds
  alias Dissonance.Accounts.User

  defp user(name \\ "Ana") do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "snd_#{n}@example.com",
      google_sub: "snd_sub_#{n}",
      display_name: name
    })
    |> Repo.insert!()
  end

  # A file starting with `head`, padded to `bytes`, as an upload.
  defp upload(head, bytes \\ 2048, content_type \\ "audio/mpeg") do
    path = Path.join(System.tmp_dir!(), "app_sound_#{System.unique_integer([:positive])}")
    File.write!(path, head <> :binary.copy(<<0>>, max(bytes - byte_size(head), 0)))
    on_exit(fn -> File.rm(path) end)
    %Plug.Upload{path: path, filename: "som.mp3", content_type: content_type}
  end

  defp add!(user, name \\ "Meu som") do
    {:ok, sound, _view} = AppSounds.add_sound(user, upload("ID3"), name)
    on_exit(fn -> Dissonance.Storage.delete_upload(sound.url) end)
    sound
  end

  describe "settings" do
    test "nothing saved reads as empty, with the limits" do
      assert %{settings: %{}, sounds: [], limits: %{maxSounds: 32, maxBytes: 1_048_576}} =
               AppSounds.get(user())
    end

    test "are saved tidy and read back" do
      me = user()

      sent = %{
        "pack" => "ocean",
        "volume" => 1,
        "events" => %{
          "mention" => %{"sound" => "builtin:an-titan", "volume" => 0.5},
          "sent" => %{"enabled" => false},
          "message" => %{"sound" => nil, "volume" => nil},
          "dm" => %{}
        }
      }

      assert {:ok, %{settings: saved}} = AppSounds.put_settings(me, sent)

      assert saved == %{
               "pack" => "ocean",
               "volume" => 1.0,
               "events" => %{
                 "mention" => %{"sound" => "builtin:an-titan", "volume" => 0.5},
                 "sent" => %{"enabled" => false}
               }
             }

      assert AppSounds.get(me).settings == saved
    end

    test "a malformed shape is refused" do
      me = user()

      for bad <- [
            "ocean",
            %{"unknown" => 1},
            %{"pack" => "Has Spaces"},
            %{"volume" => 1.5},
            %{"volume" => "1"},
            %{"events" => %{"mention" => %{"sound" => "https://evil.example/x.mp3"}}},
            %{"events" => %{"mention" => %{"sound" => "custom:not-a-uuid"}}},
            %{"events" => %{"mention" => %{"enabled" => "yes"}}},
            %{"events" => %{"mention" => %{"color" => "red"}}},
            %{"events" => %{"bad key!" => %{"enabled" => true}}},
            %{"events" => Map.new(1..65, &{"e#{&1}", %{"enabled" => true}})}
          ] do
        assert {:error, :invalid} = AppSounds.put_settings(me, bad), "accepted #{inspect(bad)}"
      end
    end

    test "a sound that isn't the person's is dropped from the event" do
      me = user()
      theirs = add!(user("Bruno"))
      mine = add!(me)

      events = %{
        "message" => %{"sound" => "custom:#{theirs.id}", "volume" => 0.4},
        "dm" => %{"sound" => "custom:#{theirs.id}"},
        "mention" => %{"sound" => "custom:#{mine.id}"}
      }

      assert {:ok, %{settings: %{"events" => saved}}} =
               AppSounds.put_settings(me, %{"events" => events})

      assert saved == %{
               "message" => %{"volume" => 0.4},
               "mention" => %{"sound" => "custom:#{mine.id}"}
             }
    end

    test "every change reaches the person's other devices" do
      me = user()
      DissonanceWeb.Endpoint.subscribe("user:#{me.id}")
      {:ok, _} = AppSounds.put_settings(me, %{"pack" => "minimal"})

      assert_receive %Phoenix.Socket.Broadcast{
        event: "sounds_updated",
        payload: %{settings: %{"pack" => "minimal"}}
      }
    end
  end

  describe "their own sounds" do
    test "the type comes from the file's first bytes" do
      assert {:ok, "audio/mpeg"} = AppSounds.audio_type(upload("ID3").path)
      assert {:ok, "audio/mpeg"} = AppSounds.audio_type(upload(<<0xFF, 0xFB, 0x90>>).path)
      assert {:ok, "audio/ogg"} = AppSounds.audio_type(upload("OggS").path)

      assert {:ok, "audio/wav"} =
               AppSounds.audio_type(upload("RIFF" <> <<36, 0, 0, 0>> <> "WAVE").path)

      assert {:error, :not_audio} = AppSounds.audio_type(upload(<<0x89, "PNG">>).path)
      assert {:error, :not_audio} = AppSounds.audio_type(upload("<html>").path)
    end

    test "are stored with the type they really have, whatever the client said" do
      me = user()
      {:ok, sound, view} = AppSounds.add_sound(me, upload("OggS", 4096, "audio/mpeg"), "  Sino  ")
      on_exit(fn -> Dissonance.Storage.delete_upload(sound.url) end)

      assert sound.name == "Sino"
      assert sound.content_type == "audio/ogg"
      assert sound.size == 4096
      assert sound.url =~ ~r|\A/uploads/[0-9a-f-]{36}\.ogg\z|
      assert [%{id: id, name: "Sino"}] = view.sounds
      assert id == sound.id
    end

    test "refuse what isn't audio, too big, unnamed, or over the limit" do
      me = user()
      assert {:error, :not_audio} = AppSounds.add_sound(me, upload("<svg>"), "x")
      assert {:error, :too_large} = AppSounds.add_sound(me, upload("ID3", 1_048_577), "x")
      assert {:error, :invalid_name} = AppSounds.add_sound(me, upload("ID3"), "   ")

      assert {:error, :invalid_name} =
               AppSounds.add_sound(me, upload("ID3"), String.duplicate("a", 33))

      for i <- 1..32, do: add!(me, "som #{i}")
      assert {:error, :limit} = AppSounds.add_sound(me, upload("ID3"), "um a mais")
    end

    test "rename, and only the owner's" do
      me = user()
      sound = add!(me)
      assert {:ok, %{sounds: [%{name: "Novo"}]}} = AppSounds.rename_sound(me, sound.id, "Novo")
      assert {:error, :invalid_name} = AppSounds.rename_sound(me, sound.id, "")
      assert {:error, :not_found} = AppSounds.rename_sound(user("Bruno"), sound.id, "Meu")
      assert {:error, :not_found} = AppSounds.rename_sound(me, "nope", "x")
    end

    test "deleting one removes its file and clears it from every event" do
      me = user()
      sound = add!(me)
      path = Path.join(Path.expand("priv/static/uploads"), Path.basename(sound.url))
      assert File.exists?(path)

      {:ok, _} =
        AppSounds.put_settings(me, %{
          "events" => %{
            "message" => %{"sound" => "custom:#{sound.id}", "volume" => 0.3},
            "dm" => %{"sound" => "custom:#{sound.id}"}
          }
        })

      assert {:error, :not_found} = AppSounds.delete_sound(user("Bruno"), sound.id)
      assert {:ok, %{sounds: [], settings: settings}} = AppSounds.delete_sound(me, sound.id)
      assert settings == %{"events" => %{"message" => %{"volume" => 0.3}}}
      refute File.exists?(path)
      assert AppSounds.get(me).settings == settings
    end
  end
end
