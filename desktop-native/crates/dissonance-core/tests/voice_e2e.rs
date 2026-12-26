//! Live engine E2E for voice: needs the local stack running (Phoenix +
//! LiveKit) and the two E2E tokens from `mix run` minting.
//!
//! Run with:
//!   DISSONANCE_URL=http://localhost:4000 \
//!   E2E_TOKEN_A=... E2E_TOKEN_B=... \
//!   cargo test -p dissonance-core --test voice_e2e -- --ignored --nocapture

use dissonance_core::api::ApiClient;
use livekit::prelude::{ConnectionState, Room, RoomEvent, RoomOptions}; // keep
use std::time::Duration;

#[tokio::test]
#[ignore]
async fn live_room_two_participants() {
    let url = std::env::var("DISSONANCE_URL").unwrap_or_else(|_| "http://localhost:4000".into());
    let token_a = std::env::var("E2E_TOKEN_A").expect("E2E_TOKEN_A");
    let token_b = std::env::var("E2E_TOKEN_B").expect("E2E_TOKEN_B");
    let channel_id = std::env::var("E2E_VOICE_CHANNEL").expect("E2E_VOICE_CHANNEL");

    let api_a = ApiClient::new(&url, &token_a).expect("api client");
    let api_b = ApiClient::new(&url, &token_b).expect("api client");
    let vox_a = api_a
        .voice_token(&channel_id)
        .await
        .expect("alpha voice token");
    let vox_b = api_b
        .voice_token(&channel_id)
        .await
        .expect("bravo voice token");
    println!("tokens ok (rooms {:?} / {:?})", vox_a.room, vox_b.room);

    let (room_a, mut events_a) =
        Room::connect(&vox_a.url, &vox_a.token, RoomOptions::default())
            .await
            .expect("alpha connect");
    println!("alpha connected");

    let (room_b, _events_b) =
        Room::connect(&vox_b.url, &vox_b.token, RoomOptions::default())
            .await
            .expect("bravo connect");
    println!("bravo connected");

    // Alpha should see bravo arrive.
    let mut saw_participant = false;
    let deadline = tokio::time::sleep(Duration::from_secs(10));
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            ev = events_a.recv() => {
                match ev.expect("event stream alive") {
                    RoomEvent::ParticipantConnected(p) => {
                        println!("alpha saw participant: {} ({})", p.name(), p.identity());
                        if p.name().contains("Bravo") {
                            saw_participant = true;
                            break;
                        }
                    }
                    other => println!("alpha event: {other:?}"),
                }
            }
            _ = &mut deadline => break,
        }
    }
    assert!(saw_participant, "bravo never appeared in alpha's room");

    // Both rooms report connected + the same room name.
    assert_eq!(room_a.connection_state(), ConnectionState::Connected, "alpha");
    assert_eq!(room_b.connection_state(), ConnectionState::Connected, "bravo");
    assert_eq!(
        room_b.remote_participants()
            .keys().count(),
        1,
        "bravo should see exactly alpha"
    );

    // Leave.
    room_a.close().await.expect("alpha close");
    room_b.close().await.expect("bravo close");
    println!("voice E2E ok");
}
