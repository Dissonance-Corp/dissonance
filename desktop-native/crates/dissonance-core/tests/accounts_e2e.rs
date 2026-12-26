//! Password accounts through the real session actor, against a running
//! backend on a FRESH database (the first account becomes admin):
//!
//!   # backend: MIX_ENV=dev DATABASE_URL=…/dissonance_e2e mix phx.server
//!   DISSONANCE_URL=http://localhost:4000 DISSONANCE_SETUP_CODE=<from the backend log> \
//!     cargo test -p dissonance-core --test accounts_e2e -- --ignored --nocapture
//!
//! Runs under DISSONANCE_PROFILE=e2e so the real keychain session is never
//! touched.

use dissonance_core::cmd::{Cmd, ConnState, CoreEvent};
use dissonance_core::Store;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn base() -> String {
    std::env::var("DISSONANCE_URL").unwrap_or_else(|_| "http://localhost:4000".into())
}

struct Client {
    store: Arc<Store>,
    tx: dissonance_core::CmdTx,
    events: Receiver<CoreEvent>,
}

fn client(rt: &tokio::runtime::Runtime) -> Client {
    let (evt_tx, events) = std::sync::mpsc::channel();
    let store = Arc::new(Store::new(evt_tx, false, false));
    store.set_base_url(base());
    let core = dissonance_core::spawn(store.clone(), rt.handle().clone());
    Client { store, tx: core.cmd_tx, events }
}

impl Client {
    /// Waits for Online + /api/me, or returns the first LoginError.
    fn signed_in(&self, secs: u64) -> Result<dissonance_core::models::Me, String> {
        let deadline = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < deadline {
            while let Ok(e) = self.events.try_recv() {
                if let CoreEvent::LoginError { message, fields, .. } = e {
                    return Err(format!("{message} {fields:?}"));
                }
            }
            if matches!(self.store.conn(), ConnState::Online) {
                if let Some(me) = self.store.me() {
                    return Ok(me);
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Err("timed out".into())
    }

    fn invite(&self) -> String {
        self.tx.send(Cmd::CreateAccountInvite { max_uses: 1, expires_in_hours: 1, note: None }).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if let Ok(CoreEvent::InviteCreated { code }) = self.events.recv_timeout(Duration::from_millis(200)) {
                return code;
            }
        }
        panic!("no invite created");
    }

    fn register(&self, username: &str, invite: Option<String>) {
        self.tx
            .send(Cmd::Register {
                base_url: base(),
                username: username.into(),
                email: format!("{username}@example.test"),
                password: "correct horse battery".into(),
                password_confirmation: "correct horse battery".into(),
                display_name: Some(format!("{username} (e2e)")),
                invite_code: invite,
            })
            .unwrap();
    }
}

#[test]
#[ignore]
fn bootstrap_invite_register_login() {
    std::env::set_var("DISSONANCE_PROFILE", "e2e");
    let rt = tokio::runtime::Runtime::new().unwrap();
    let suffix = std::process::id();

    // 1. First account on a fresh server: the setup code from the backend log, becomes admin.
    let admin = client(&rt);
    let admin_name = format!("founder{suffix}");
    admin.register(&admin_name, std::env::var("DISSONANCE_SETUP_CODE").ok());
    let me = admin.signed_in(30).expect("bootstrap register");
    println!("1. bootstrap: {} role={} username={:?}", me.display_name, me.role, me.username);
    assert_eq!(me.role, "admin");
    assert_eq!(me.username.as_deref(), Some(admin_name.as_str()));

    // 2. Admin mints an invite.
    let code = admin.invite();
    println!("2. invite: {code}");

    // 3. A friend registers with it (fresh client = fresh session).
    let friend = client(&rt);
    let friend_name = format!("friend{suffix}");
    friend.register(&friend_name, Some(code.clone()));
    let fme = friend.signed_in(30).expect("invite register");
    println!("3. friend: {} role={}", fme.display_name, fme.role);
    assert_eq!(fme.role, "member");

    // 4. The invite is single-use.
    let third = client(&rt);
    third.register(&format!("third{suffix}"), Some(code));
    let err = third.signed_in(15).expect_err("reused invite must fail");
    println!("4. reuse refused: {err}");
    assert!(err.contains("already used"), "{err}");

    // 5. Wrong password → inline error; 6. right one signs in.
    let again = client(&rt);
    again
        .tx
        .send(Cmd::PasswordLogin { base_url: base(), username: admin_name.clone(), password: "nope nope nope".into() })
        .unwrap();
    let err = again.signed_in(15).expect_err("wrong password must fail");
    println!("5. wrong password: {err}");
    assert!(err.contains("wrong username or password"));
    again
        .tx
        .send(Cmd::PasswordLogin {
            base_url: base(),
            username: admin_name.to_uppercase(),
            password: "correct horse battery".into(),
        })
        .unwrap();
    let me2 = again.signed_in(30).expect("password login");
    println!("6. login ok: {} ({})", me2.display_name, me2.role);
    assert_eq!(me2.id, me.id);

    dissonance_core::secrets::clear_token();
}
