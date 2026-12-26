//! End-to-end encrypted direct messages against a running backend: the shared crate,
//! this app's store and the real server, together (docs/e2ee.md, step 5).
//!
//!   # backend with REGISTRATION=open; on an empty database the first account needs the
//!   # setup code from the backend log
//!   DISSONANCE_URL=http://localhost:4000 DISSONANCE_SETUP_CODE=<code> \
//!     cargo test -p dissonance-core --test e2ee_messages_e2e -- --ignored --nocapture
//!
//! Every "app" here is a session of its own with its own store, as a second computer
//! would be. Nothing touches the keychain or the real app's files.

use dissonance_core::api::ApiClient;
use dissonance_core::e2ee::vault::{Body, NoticeKind, Vault};
use dissonance_core::e2ee::{server, E2eeError, Engine, Update};
use dissonance_e2ee::engine::Server as _;
use dissonance_e2ee::Envelope;

fn base() -> String {
    std::env::var("DISSONANCE_URL").unwrap_or_else(|_| "http://localhost:4000".into())
}

const PASSWORD: &str = "correct horse battery";

struct Account {
    id: String,
    username: String,
}

/// One signed-in app: a session, and the device that lives in it.
struct App {
    api: ApiClient,
    engine: Engine,
    user: String,
}

async fn post(path: &str, body: serde_json::Value) -> serde_json::Value {
    let response = reqwest::Client::new().post(format!("{}{path}", base())).json(&body).send().await.expect("backend reachable");
    let status = response.status();
    let json: serde_json::Value = response.json().await.unwrap_or_default();
    assert!(status.is_success(), "{path}: {status} {json}");
    json
}

async fn register(name: &str) -> Account {
    let username = format!("{name}{}", uuid::Uuid::new_v4().simple().to_string().get(..10).unwrap());
    let mut body = serde_json::json!({
        "username": username, "password": PASSWORD, "password_confirmation": PASSWORD, "display_name": name,
    });
    // An empty database: the first account needs the setup code.
    let health: serde_json::Value = reqwest::get(format!("{}/health", base())).await.unwrap().json().await.unwrap();
    if health["auth"]["bootstrap"] == true {
        body["invite_code"] = std::env::var("DISSONANCE_SETUP_CODE").expect("DISSONANCE_SETUP_CODE for an empty database").into();
    }
    let created = post("/auth/password/register", body).await;
    Account { id: created["userId"].as_str().expect("userId").to_string(), username }
}

/// A new session of the account, as another computer signing in.
async fn sign_in(account: &Account) -> ApiClient {
    let session = post("/auth/password/login", serde_json::json!({ "username": account.username, "password": PASSWORD })).await;
    ApiClient::new(&base(), session["token"].as_str().expect("token")).unwrap()
}

async fn app_with(account: &Account, vault: Vault) -> App {
    open_app(account, sign_in(account).await, vault).await
}

/// The app starting on a session it already has (a restart), or on a new one.
async fn open_app(account: &Account, api: ApiClient, vault: Vault) -> App {
    let engine = dissonance_core::e2ee::open(&api, vault, &account.id).await.expect("device opens");
    App { api, engine, user: account.id.clone() }
}

async fn app(account: &Account) -> App {
    app_with(account, Vault::in_memory(&[3; 32]).unwrap()).await
}

impl App {
    /// What opening the conversation does: catches up, and checks the group's devices.
    async fn sync(&mut self, conversation: &str) -> Vec<Update> {
        self.engine.check(&server(&self.api), conversation).await.expect("sync")
    }

    async fn say(&mut self, conversation: &str, text: &str) -> String {
        let updates = self.engine.send(&server(&self.api), conversation, &Envelope::text(text), None).await.expect("send").updates;
        // The message it just sent is among what changed, with the id the server gave it.
        updates
            .iter()
            .find_map(|u| match u {
                Update::Message(m) if m.author == self.user && text_of(&m.body) == text => Some(m.message_id.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("the sent message is not in {updates:?}"))
    }

    /// The texts this app has of the conversation, in order.
    fn texts(&self, conversation: &str) -> Vec<String> {
        self.engine.store().messages(conversation).unwrap().iter().map(|m| text_of(&m.body)).collect()
    }
}

fn text_of(body: &Body) -> String {
    match body {
        Body::Text { text, edited: false, .. } => text.clone(),
        Body::Text { text, edited: true, .. } => format!("{text} (edited)"),
        Body::Unsupported { .. } => "<unsupported>".into(),
        Body::Unreadable => "<unreadable>".into(),
    }
}

fn texts_in(updates: &[Update]) -> Vec<String> {
    updates.iter().filter_map(|u| if let Update::Message(m) = u { Some(text_of(&m.body)) } else { None }).collect()
}

fn notices_in(updates: &[Update]) -> Vec<NoticeKind> {
    updates.iter().filter_map(|u| if let Update::Notice(n) = u { Some(n.kind.clone()) } else { None }).collect()
}

async fn conversation_between(ana: &Account, bruno: &Account) -> String {
    let (ana_api, bruno_api) = (sign_in(ana).await, sign_in(bruno).await);
    ana_api.send_friend_request(&bruno.id).await.expect("friend request");
    let requests = bruno_api.friend_requests().await.expect("requests");
    let request = requests.incoming.iter().find(|r| r.user.id == ana.id).expect("the request arrived");
    bruno_api.accept_friend_request(&request.id).await.expect("accept");
    ana_api.dm_open(&bruno.id).await.expect("open the conversation").id
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a running backend (see the top of the file)"]
async fn encrypted_direct_messages_end_to_end() {
    let (ana, bruno) = (register("ana").await, register("bruno").await);
    let conv = conversation_between(&ana, &bruno).await;
    let conv = conv.as_str();

    // Ana's store is a file, so her app can be closed and opened again later.
    let dir = std::env::temp_dir().join(format!("dissonance-e2ee-e2e-{}", uuid::Uuid::new_v4().simple()));
    let store = dir.join("e2ee.db");
    let mut ana_pc = app_with(&ana, Vault::open(&store, &[5; 32]).unwrap()).await;
    let mut bruno_pc = app(&bruno).await;

    // -- turning it on -------------------------------------------------------------------
    assert!(ana_pc.sync(conv).await.is_empty(), "nothing to read in a conversation that is not encrypted");
    ana_pc.engine.enable(&server(&ana_pc.api), conv, false).await.expect("encryption turns on");
    let state = server(&ana_pc.api).state(conv).await.unwrap().expect("the server marks it encrypted");
    assert_eq!((state.generation, state.epoch), (0, 1));
    // Turning it on again is not a second group: it only catches up.
    bruno_pc.engine.enable(&server(&bruno_pc.api), conv, false).await.expect("joins the group that exists");
    println!("ok  encryption on; the second device joined by welcome");

    // Plain text is refused from now on.
    let plain = dissonance_core::models::ChannelMessageIn { content: "em claro".into(), reply_to_id: None, attachments: None };
    assert!(ana_pc.api.dm_send(conv, &plain).await.is_err());

    // -- messages ------------------------------------------------------------------------
    let first = ana_pc.say(conv, "até as 9 ☕").await;
    assert_eq!(texts_in(&bruno_pc.sync(conv).await), ["até as 9 ☕"]);
    bruno_pc.say(conv, "combinado").await;
    assert_eq!(texts_in(&ana_pc.sync(conv).await), ["combinado"]);
    assert_eq!(ana_pc.texts(conv), ["até as 9 ☕", "combinado"]);
    assert_eq!(bruno_pc.texts(conv), ["até as 9 ☕", "combinado"]);
    // The server has rows for them, without the text.
    let history = bruno_pc.api.dm_messages(conv, None).await.unwrap();
    assert_eq!(history.messages.len(), 2);
    assert!(history.messages.iter().all(|m| !m.content.contains("combinado") && !m.content.contains("até as 9")));
    println!("ok  messages both ways; the server holds no text");

    // -- an edit, by its author only ------------------------------------------------------
    let edit = Envelope::Edit { target: first.clone(), text: "até as 10".into() };
    ana_pc.engine.send(&server(&ana_pc.api), conv, &edit, None).await.expect("the author edits");
    assert_eq!(texts_in(&bruno_pc.sync(conv).await), ["até as 10 (edited)"]);
    assert_eq!(ana_pc.texts(conv), ["até as 10 (edited)", "combinado"]);
    let forged = Envelope::Edit { target: first.clone(), text: "nunca disse isso".into() };
    assert!(matches!(bruno_pc.engine.send(&server(&bruno_pc.api), conv, &forged, None).await, Err(E2eeError::Server(_))));
    assert_eq!(bruno_pc.texts(conv)[0], "até as 10 (edited)");
    println!("ok  an edit reaches the other side; someone else's edit is refused");

    // -- both write at the same moment ----------------------------------------------------
    let (from_ana, from_bruno) = (Envelope::text("ao mesmo tempo, da Ana"), Envelope::text("ao mesmo tempo, do Bruno"));
    let (ana_api, bruno_api) = (server(&ana_pc.api), server(&bruno_pc.api));
    let (a, b) = tokio::join!(
        ana_pc.engine.send(&ana_api, conv, &from_ana, None),
        bruno_pc.engine.send(&bruno_api, conv, &from_bruno, None),
    );
    (a.expect("ana sends"), b.expect("bruno sends"));
    ana_pc.sync(conv).await;
    bruno_pc.sync(conv).await;
    assert_eq!(ana_pc.texts(conv), bruno_pc.texts(conv), "both read the server's order");
    assert_eq!(ana_pc.texts(conv).len(), 4);
    println!("ok  simultaneous messages end in the same order on both sides");

    // -- a new device of Ana's ------------------------------------------------------------
    let mut ana_laptop = app(&ana).await;
    assert!(ana_laptop.sync(conv).await.is_empty(), "it joins with nobody's help, and has no history");
    assert!(ana_laptop.texts(conv).is_empty());
    let laptop = ana_laptop.engine.device_id().to_string();
    for other in [&mut ana_pc, &mut bruno_pc] {
        let notices = notices_in(&other.sync(conv).await);
        assert_eq!(notices, [NoticeKind::DeviceAdded { user: ana.id.clone(), device: laptop.clone(), by: format!("{}/{laptop}", ana.id) }]);
    }
    ana_laptop.say(conv, "do laptop").await;
    assert_eq!(texts_in(&bruno_pc.sync(conv).await), ["do laptop"]);
    assert_eq!(texts_in(&ana_pc.sync(conv).await), ["do laptop"]);
    bruno_pc.say(conv, "bem-vindo, laptop").await;
    assert_eq!(texts_in(&ana_laptop.sync(conv).await), ["bem-vindo, laptop"]);
    println!("ok  a new device joins from outside; the others are told; it reads from then on");

    // -- the app closes and opens again ---------------------------------------------------
    let pc = ana_pc.engine.device_id().to_string();
    let session = ApiClient::new(&base(), ana_pc.api.token()).unwrap();
    drop(ana_pc);
    let mut ana_pc = open_app(&ana, session, Vault::open(&store, &[5; 32]).unwrap()).await;
    assert_eq!(ana_pc.engine.device_id(), pc, "the same device");
    assert_eq!(ana_pc.texts(conv).len(), 5, "its messages are still there");
    bruno_pc.say(conv, "depois de reabrir").await;
    assert_eq!(texts_in(&ana_pc.sync(conv).await), ["bem-vindo, laptop", "depois de reabrir"]);
    ana_pc.say(conv, "ainda sou eu").await;
    assert_eq!(texts_in(&bruno_pc.sync(conv).await), ["ainda sou eu"]);
    println!("ok  a restart keeps the device, its place in the group and its messages");

    // -- the session ends, and Ana signs in again on the same computer ---------------------
    ana_pc.api.logout().await.expect("the session ends");
    drop(ana_pc);
    let mut ana_pc = app_with(&ana, Vault::open(&store, &[5; 32]).unwrap()).await;
    assert_eq!(ana_pc.engine.device_id(), pc, "the same device, under a new session");
    bruno_pc.say(conv, "de volta?").await;
    ana_pc.sync(conv).await;
    assert_eq!(ana_pc.texts(conv).last().map(String::as_str), Some("de volta?"));
    ana_pc.say(conv, "de volta").await;
    bruno_pc.sync(conv).await;
    assert_eq!(bruno_pc.texts(conv).last().map(String::as_str), Some("de volta"));
    println!("ok  signing in again on the same computer continues as the same device");

    // -- a device signs out ---------------------------------------------------------------
    ana_laptop.engine.sign_out(&server(&ana_laptop.api)).await.expect("signs out");
    // It asked to leave. The next app that catches up commits it; the other one sees it.
    let seen = [notices_in(&bruno_pc.sync(conv).await), notices_in(&ana_pc.sync(conv).await)].concat();
    assert!(seen.iter().any(|n| matches!(n, NoticeKind::DeviceRemoved { device, .. } if *device == laptop)), "{seen:?}");
    let listed = server(&bruno_pc.api).devices(conv).await.unwrap().devices;
    assert!(!listed.iter().any(|d| d.identity.device == laptop));
    // Bruno wrote while the group was changing: his app catches up and sends again.
    bruno_pc.say(conv, "sem o laptop").await;
    assert_eq!(texts_in(&ana_pc.sync(conv).await), ["sem o laptop"]);
    println!("ok  signing out leaves the group; a message sent across the change still arrives");

    // -- a device whose session just ends (no goodbye) -------------------------------------
    let phone_store = dir.join("phone.db");
    let mut bruno_phone = app_with(&bruno, Vault::open(&phone_store, &[6; 32]).unwrap()).await;
    bruno_phone.sync(conv).await;
    ana_pc.sync(conv).await;
    bruno_pc.sync(conv).await;
    let phone = bruno_phone.engine.device_id().to_string();
    server(&bruno_phone.api).delete_device().await.unwrap();
    // Nothing in the sequence says so: a catch-up in the background does not notice.
    assert!(ana_pc.engine.sync(&server(&ana_pc.api), conv).await.unwrap().is_empty());
    // The server no longer lists it: whoever opens the conversation next removes it.
    let seen = [notices_in(&ana_pc.sync(conv).await), notices_in(&bruno_pc.sync(conv).await)].concat();
    assert!(seen.iter().any(|n| matches!(n, NoticeKind::DeviceRemoved { device, .. } if *device == phone)), "{seen:?}");
    ana_pc.say(conv, "sem o celular").await;
    assert_eq!(texts_in(&bruno_pc.sync(conv).await), ["sem o celular"]);
    println!("ok  a device the server stops listing is removed by the others");

    // -- and that device comes back: it finds itself removed, and joins again ---------------
    drop(bruno_phone);
    let mut bruno_phone = app_with(&bruno, Vault::open(&phone_store, &[6; 32]).unwrap()).await;
    assert_eq!(bruno_phone.engine.device_id(), phone);
    let back = bruno_phone.sync(conv).await;
    assert!(notices_in(&back).contains(&NoticeKind::Rejoined), "{back:?}");
    // What was said while it was out is not for it; what comes next is.
    assert!(!bruno_phone.texts(conv).contains(&"sem o celular".to_string()));
    ana_pc.sync(conv).await;
    ana_pc.say(conv, "o celular voltou").await;
    assert_eq!(texts_in(&bruno_phone.sync(conv).await), ["o celular voltou"]);
    bruno_phone.say(conv, "voltei").await;
    assert_eq!(texts_in(&bruno_pc.sync(conv).await), ["o celular voltou", "voltei"]);
    println!("ok  a removed device that comes back joins again and reads from then on");

    // -- a reset: a new group for the same conversation ------------------------------------
    ana_pc.engine.enable(&server(&ana_pc.api), conv, true).await.expect("reset");
    assert_eq!(server(&ana_pc.api).state(conv).await.unwrap().unwrap().generation, 1);
    bruno_pc.sync(conv).await;
    ana_pc.say(conv, "grupo novo").await;
    assert_eq!(texts_in(&bruno_pc.sync(conv).await), ["grupo novo"]);
    bruno_pc.say(conv, "recebido").await;
    assert_eq!(texts_in(&ana_pc.sync(conv).await), ["recebido"]);
    // What each one had read before is still on its device.
    assert!(ana_pc.texts(conv).contains(&"até as 10 (edited)".to_string()));
    println!("ok  a reset starts a new group; earlier messages stay on the devices");

    // -- files ------------------------------------------------------------------------------
    // Ana's app seals two files and uploads the sealed bytes; the server never sees what they are.
    let photo: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
    let files = vec![
        ("praia.png".to_string(), photo.clone(), Some("image/png".to_string())),
        ("notas.txt".to_string(), "até as 9 ☕".as_bytes().to_vec(), None),
    ];
    let sealed = match dissonance_core::e2ee::glue::seal_and_upload(&ana_pc.api, &files).await {
        Ok(sealed) => sealed,
        Err(_) => panic!("the sealed files upload"),
    };
    let updates = ana_pc.engine.send(&server(&ana_pc.api), conv, &Envelope::Text { text: "fotos".into(), attachments: sealed }, None).await.expect("sends").updates;
    let message_id = updates.iter().find_map(|u| if let Update::Message(m) = u { Some(m.message_id.clone()) } else { None }).expect("the message");

    // What the server keeps: opaque uploads tied to the message, with no name or type of theirs.
    let history = bruno_pc.api.dm_messages(conv, None).await.unwrap();
    let kept = history.messages.iter().find(|m| m.id == message_id).expect("in the history");
    assert_eq!(kept.attachments.len(), 2);
    assert!(kept.attachments.iter().all(|a| a.content_type.as_deref() == Some("application/octet-stream") && a.filename.as_deref() == Some("encrypted.bin")));

    // Bruno's app reads the message, and the files open with what it carried.
    bruno_pc.sync(conv).await;
    let mut shown = vec![kept.clone()];
    dissonance_core::e2ee::glue::show_with(&bruno_pc.engine, conv, &mut shown);
    let [image, text] = shown[0].attachments.as_slice() else { panic!("{:?}", shown[0].attachments) };
    assert_eq!((image.filename.as_deref(), image.content_type.as_deref(), image.size), (Some("praia.png"), Some("image/png"), Some(200_000)));
    assert_eq!((text.filename.as_deref(), text.content_type.as_deref()), (Some("notas.txt"), Some("application/octet-stream")));
    let open = |a: &dissonance_core::models::Attachment| {
        let url = format!("{}{}", base(), a.url);
        let file = a.sealed.clone().expect("a sealed file");
        async move { dissonance_core::e2ee::glue::open_file(&url, &file).await }
    };
    assert_eq!(&*open(image).await.expect("the picture opens"), photo.as_slice());
    assert_eq!(&*open(text).await.expect("the text opens"), "até as 9 ☕".as_bytes());
    // Another file under the same key and hash is refused.
    let swapped = dissonance_core::models::Attachment { url: text.url.clone(), ..image.clone() };
    assert!(open(&swapped).await.is_err());
    println!("ok  files: sealed, uploaded as opaque bytes, opened by the other side; a swapped file is refused");

    let _ = std::fs::remove_dir_all(&dir);
}
