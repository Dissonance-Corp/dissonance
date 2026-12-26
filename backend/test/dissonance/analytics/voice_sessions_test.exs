defmodule Dissonance.Analytics.VoiceSessionsTest do
  use Dissonance.DataCase, async: false

  alias Dissonance.Accounts.User
  alias Dissonance.Analytics.{Report, Rollup, VoiceSessions}
  alias Dissonance.{Channels, Servers}

  import Dissonance.LiveKitWebhookFixtures, only: [sign: 1, sign: 2]

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "vs_#{n}@example.com", google_sub: "vs_sub_#{n}", display_name: name})
    |> Repo.insert!()
  end

  defp sessions, do: Repo.query!("SELECT participant_sid, joined_at, left_at FROM voice_sessions ORDER BY joined_at").rows

  defp event(name, room, participant, at) do
    %{"event" => name, "room" => %{"name" => room}, "participant" => participant, "createdAt" => to_string(at)}
  end

  defp unix(naive), do: naive |> DateTime.from_naive!("Etc/UTC") |> DateTime.to_unix()

  setup do
    ana = insert_user("Ana")
    {:ok, server} = Servers.create_server(ana, %{name: "Voz"})
    {:ok, room} = Channels.create_channel(server, %{name: "Sala", type: "voice"})
    %{ana: ana, server: server, room: room}
  end

  describe "verify/2" do
    test "accepts what LiveKit signs, over the exact body" do
      body = ~s({"event":"room_started"})
      assert :ok = VoiceSessions.verify(body, sign(body))
    end

    test "refuses a missing, forged, stale or tampered token" do
      body = ~s({"event":"room_started"})
      assert {:error, :missing} = VoiceSessions.verify(body, nil)
      assert {:error, :bad_signature} = VoiceSessions.verify(body, sign(body, secret: "other"))
      assert {:error, :wrong_key} = VoiceSessions.verify(body, sign(body, iss: "someone-else"))
      assert {:error, :expired} = VoiceSessions.verify(body, sign(body, exp: System.system_time(:second) - 3600))
      assert {:error, :body_mismatch} = VoiceSessions.verify(body, sign(body, signed_body: ~s({"event":"x"})))
      assert {:error, :malformed} = VoiceSessions.verify(body, "not.a-token")
    end
  end

  describe "events" do
    test "a stay opens on join and closes on leave", ctx do
      p = %{"sid" => "PA_1", "identity" => ctx.ana.id, "joinedAt" => unix(~N[2026-03-10 12:00:00])}
      assert :ok = VoiceSessions.apply_event(event("participant_joined", ctx.room.id, p, unix(~N[2026-03-10 12:00:00])))
      # LiveKit may send the same event twice.
      assert :ok = VoiceSessions.apply_event(event("participant_joined", ctx.room.id, p, unix(~N[2026-03-10 12:00:00])))
      assert [["PA_1", ~N[2026-03-10 12:00:00], nil]] = sessions()

      assert :ok = VoiceSessions.apply_event(event("participant_left", ctx.room.id, p, unix(~N[2026-03-10 12:30:00])))
      assert [["PA_1", _, ~N[2026-03-10 12:30:00]]] = sessions()
    end

    test "the room finishing closes whoever is still in it", ctx do
      for {sid, n} <- [{"PA_a", 0}, {"PA_b", 1}] do
        p = %{"sid" => sid, "identity" => ctx.ana.id, "joinedAt" => unix(~N[2026-03-10 12:00:00]) + n}
        VoiceSessions.apply_event(event("participant_joined", ctx.room.id, p, 0))
      end

      assert :ok = VoiceSessions.apply_event(%{"event" => "room_finished", "room" => %{"name" => ctx.room.id}, "createdAt" => to_string(unix(~N[2026-03-10 13:00:00]))})
      assert Enum.all?(sessions(), fn [_, _, left] -> left == ~N[2026-03-10 13:00:00] end)
    end

    test "the Cast TV, unknown rooms and text channels are not people in a call", ctx do
      tv = %{"sid" => "PA_tv", "identity" => "cast:" <> ctx.ana.id}
      assert :ignored = VoiceSessions.apply_event(event("participant_joined", ctx.room.id, tv, 0))
      person = %{"sid" => "PA_x", "identity" => ctx.ana.id}
      assert :ignored = VoiceSessions.apply_event(event("participant_joined", Ecto.UUID.generate(), person, 0))
      assert :ignored = VoiceSessions.apply_event(event("participant_joined", "lobby", person, 0))
      text = hd(Channels.list_channels(ctx.server))
      assert :ignored = VoiceSessions.apply_event(event("participant_joined", text.id, person, 0))
      assert :ignored = VoiceSessions.apply_event(%{"event" => "track_published"})
      assert sessions() == []
    end

    test "a stay with no leave is closed after the limit" , ctx do
      long_ago = NaiveDateTime.add(NaiveDateTime.utc_now(), -20 * 3600, :second)
      p = %{"sid" => "PA_lost", "identity" => ctx.ana.id, "joinedAt" => unix(long_ago)}
      VoiceSessions.apply_event(event("participant_joined", ctx.room.id, p, 0))
      assert VoiceSessions.close_stale() == 1
      [[_, joined, left]] = sessions()
      assert NaiveDateTime.diff(left, joined) == VoiceSessions.max_open_hours() * 3600
    end
  end

  describe "time in voice, per day" do
    test "a call past midnight counts on both days, in the local time zone", ctx do
      # 23:00 to 01:30 in São Paulo (UTC−3): 02:00 to 04:30 UTC.
      p = %{"sid" => "PA_n", "identity" => ctx.ana.id, "joinedAt" => unix(~N[2026-03-11 02:00:00])}
      VoiceSessions.apply_event(event("participant_joined", ctx.room.id, p, 0))
      VoiceSessions.apply_event(event("participant_left", ctx.room.id, p, unix(~N[2026-03-11 04:30:00])))

      for day <- [~D[2026-03-10], ~D[2026-03-11]], do: {:ok, :ok} = Rollup.refresh_day(day)

      seconds = Repo.query!("SELECT day, seconds FROM analytics_voice_days ORDER BY day").rows
      assert seconds == [[~D[2026-03-10], 3600], [~D[2026-03-11], 5400]]

      {:ok, r} = Report.build([], from: ~D[2026-03-10], to: ~D[2026-03-11], server_id: ctx.server.id)
      assert r.kpis.voiceMinutes.value == 150
      assert r.kpis.voiceUsers.value == 1
      assert Enum.map(r.daily, & &1.voiceMinutes) == [60, 90]
      assert Enum.map(r.daily, & &1.voiceUsers) == [1, 1]
      assert [%{name: "Sala", minutes: 150, people: 1}] = r.topVoiceChannels
      # The person, with both days.
      ana_id = ctx.ana.id
      assert [%{id: ^ana_id, minutes: 150, activeDays: 2, deleted: false}] = r.topVoiceUsers
    end

    test "the voice heatmap cuts a stay into local hours", ctx do
      # Tuesday 23:00 to Wednesday 01:30 in São Paulo (UTC−3).
      p = %{"sid" => "PA_h", "identity" => ctx.ana.id, "joinedAt" => unix(~N[2026-03-11 02:00:00])}
      VoiceSessions.apply_event(event("participant_joined", ctx.room.id, p, 0))
      VoiceSessions.apply_event(event("participant_left", ctx.room.id, p, unix(~N[2026-03-11 04:30:00])))

      for day <- [~D[2026-03-10], ~D[2026-03-11]], do: {:ok, :ok} = Rollup.refresh_day(day)

      {:ok, r} = Report.build([], from: ~D[2026-03-10], to: ~D[2026-03-11], server_id: ctx.server.id)
      assert r.voiceHeatmap == [
               %{weekday: 2, hour: 23, minutes: 60},
               %{weekday: 3, hour: 0, minutes: 60},
               %{weekday: 3, hour: 1, minutes: 30}
             ]

      # Refreshing a day again does not count it twice.
      {:ok, :ok} = Rollup.refresh_day(~D[2026-03-11])
      {:ok, again} = Report.build([], from: ~D[2026-03-10], to: ~D[2026-03-11])
      assert Enum.map(again.voiceHeatmap, & &1.minutes) == [60, 60, 30]
    end
  end
end
