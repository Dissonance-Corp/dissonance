//! The overlay's chat through the real session actor, against a running backend: it is live
//! next to the chat open in the app, and neither disturbs the other.
//!
//!   # backend with REGISTRATION=open; on an empty database the first account needs the
//!   # setup code from the backend log
//!   DISSONANCE_URL=http://localhost:4000 DISSONANCE_SETUP_CODE=<code> \
//!     cargo test -p dissonance-core --test overlay_chat_e2e -- --ignored --nocapture
//!
//! Runs under DISSONANCE_PROFILE=e2e so the real session is never touched.

use dissonance_core::cmd::{Cmd, ConnState};
use dissonance_core::Store;
use std::sync::Arc;
use std::time::{Duration, Instant};

const PASSWORD: &str = "correct horse battery";

fn base() -> String {
    std::env::var("DISSONANCE_URL").unwrap_or_else(|_| "http://localhost:4000".into())
}

async fn call(method: reqwest::Method, path: &str, token: Option<&str>, body: serde_json::Value) -> serde_json::Value {
    let mut request = reqwest::Client::new().request(method, format!("{}{path}", base()));
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    if !body.is_null() {
        request = request.json(&body);
    }
    let response = request.send().await.expect("backend reachable");
    let status = response.status();
    let json: serde_json::Value = response.json().await.unwrap_or_default();
    assert!(status.is_success(), "{path}: {status} {json}");
    json
}

async fn post(path: &str, token: &str, body: serde_json::Value) -> serde_json::Value {
    call(reqwest::Method::POST, path, Some(token), body).await
}

/// A new account's session token.
async fn account(name: &str) -> String {
    let username = format!("{name}{}", std::process::id());
    let mut body = serde_json::json!({ "username": username, "password": PASSWORD, "password_confirmation": PASSWORD, "display_name": name });
    let health = call(reqwest::Method::GET, "/health", None, serde_json::Value::Null).await;
    if health["auth"]["bootstrap"] == true {
        body["invite_code"] = std::env::var("DISSONANCE_SETUP_CODE").expect("DISSONANCE_SETUP_CODE for an empty database").into();
    }
    call(reqwest::Method::POST, "/auth/password/register", None, body).await;
    let login = serde_json::json!({ "username": username, "password": PASSWORD });
    call(reqwest::Method::POST, "/auth/password/login", None, login).await["token"].as_str().expect("token").to_string()
}

async fn wait_for(what: &str, mut f: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !f() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn has(store: &Store, channel: &str, text: &str) -> bool {
    store.messages(&format!("channel:{channel}")).iter().any(|m| m.content == text && !m.pending && !m.failed)
}

async fn say(token: &str, channel: &str, text: &str) {
    post(&format!("/api/channels/{channel}/messages"), token, serde_json::json!({ "content": text })).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn the_overlays_chat_is_live_beside_the_open_one() {
    std::env::set_var("DISSONANCE_PROFILE", "e2e");
    let (ana, bruno) = (account("ana").await, account("bruno").await);
    let server = post("/api/servers", &ana, serde_json::json!({ "name": "Overlay e2e" })).await["data"]["id"].as_str().unwrap().to_string();
    post(&format!("/api/servers/{server}/channels"), &ana, serde_json::json!({ "name": "estrategias", "type": "text" })).await;
    let code = post(&format!("/api/servers/{server}/invites"), &ana, serde_json::json!({})).await["data"]["code"].as_str().unwrap().to_string();
    post("/api/servers/join", &bruno, serde_json::json!({ "code": code })).await;
    let list = call(reqwest::Method::GET, &format!("/api/servers/{server}/channels"), Some(&ana), serde_json::Value::Null).await;
    let channels: Vec<_> = list["data"].as_array().unwrap().iter().flat_map(|c| c["channels"].as_array().unwrap().clone()).collect();
    let id = |name: &str| channels.iter().find(|c| c["name"] == name).expect(name)["id"].as_str().unwrap().to_string();
    let (geral, side) = (id("geral"), id("estrategias"));
    say(&bruno, &side, "antes").await;

    let (events, _keep) = std::sync::mpsc::channel();
    let store = Arc::new(Store::new(events, false, false));
    store.set_base_url(base());
    let core = dissonance_core::spawn(store.clone(), tokio::runtime::Handle::current());
    let send = |cmd: Cmd| core.cmd_tx.send(cmd).unwrap();
    send(Cmd::Authenticate { base_url: base(), token: ana.clone() });
    wait_for("the session", || matches!(store.conn(), ConnState::Online) && store.me().is_some()).await;
    send(Cmd::SelectServer { server_id: server.clone(), channel_id: Some(geral.clone()) });
    let s = store.clone();
    let open = format!("channel:{geral}");
    wait_for("the open channel", || s.active_topic_key().as_deref() == Some(open.as_str())).await;

    // Opened: what was there, then what comes, with the app's channel still live.
    send(Cmd::OverlayChat { key: Some(format!("channel:{side}")) });
    wait_for("the overlay's history", || has(&store, &side, "antes")).await;
    tokio::time::sleep(Duration::from_millis(800)).await; // the join's answer
    say(&bruno, &side, "ao vivo").await;
    say(&bruno, &geral, "no app").await;
    wait_for("a message in the overlay's chat", || has(&store, &side, "ao vivo")).await;
    wait_for("a message in the app's chat", || has(&store, &geral, "no app")).await;

    // Written from the overlay: it goes there, and only there.
    send(Cmd::SendTo { key: format!("channel:{side}"), text: "da sobreposição".into() });
    wait_for("my message", || has(&store, &side, "da sobreposição")).await;
    assert!(!has(&store, &geral, "da sobreposição"));
    let seen = call(reqwest::Method::GET, &format!("/api/channels/{side}/messages?limit=10"), Some(&bruno), serde_json::Value::Null).await;
    assert!(seen.to_string().contains("da sobreposição"));

    // The app goes into that channel and back: the overlay doesn't lose it.
    for channel in [&side, &geral] {
        send(Cmd::SelectServer { server_id: server.clone(), channel_id: Some(channel.clone()) });
        let key = format!("channel:{channel}");
        wait_for("the app to change channel", || store.active_topic_key().as_deref() == Some(key.as_str())).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    say(&bruno, &side, "ainda aqui").await;
    wait_for("the overlay after the app came and went", || has(&store, &side, "ainda aqui")).await;

    // Closed: what comes there is unread again; the app's channel is still live.
    send(Cmd::OverlayChat { key: None });
    wait_for("the overlay to close", || store.overlay_chat().is_none()).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    say(&bruno, &side, "depois").await;
    say(&bruno, &geral, "fim").await;
    wait_for("the app's chat after it closed", || has(&store, &geral, "fim")).await;
    tokio::time::sleep(Duration::from_millis(700)).await;
    // It still arrives (the account hears of every channel), but as something I have not seen.
    assert!(store.unread_for(&format!("channel:{side}")) > 0, "read while not on screen");
    println!("ok");
}
