//! Two-factor sign-in through the real session actor, against a
//! running backend and an account that already has two-factor on:
//!
//!   DISSONANCE_URL=http://localhost:4000 DISSONANCE_2FA_USER=ana \
//!   DISSONANCE_2FA_PASSWORD='…' DISSONANCE_2FA_BACKUP=xxxx-xxxx \
//!     cargo test -p dissonance-core --test two_factor_e2e -- --ignored --nocapture
//!
//! Spends the backup code. Runs under DISSONANCE_PROFILE=e2e so the real
//! keychain session is never touched.

use dissonance_core::cmd::{Cmd, ConnState, CoreEvent, TwoFactorEvent};
use dissonance_core::Store;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"))
}

fn next(events: &std::sync::mpsc::Receiver<CoreEvent>, secs: u64, mut want: impl FnMut(&CoreEvent) -> bool) -> CoreEvent {
    let deadline = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < deadline {
        if let Ok(e) = events.recv_timeout(Duration::from_millis(200)) {
            if want(&e) {
                return e;
            }
        }
    }
    panic!("timed out");
}

#[test]
#[ignore]
fn signs_in_with_the_second_step() {
    std::env::set_var("DISSONANCE_PROFILE", "e2e");
    let base = std::env::var("DISSONANCE_URL").unwrap_or_else(|_| "http://localhost:4000".into());
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (evt_tx, events) = std::sync::mpsc::channel();
    let store = Arc::new(Store::new(evt_tx, false, false));
    store.set_base_url(base.clone());
    let core = dissonance_core::spawn(store.clone(), rt.handle().clone());

    core.cmd_tx
        .send(Cmd::PasswordLogin { base_url: base.clone(), username: env("DISSONANCE_2FA_USER"), password: env("DISSONANCE_2FA_PASSWORD") })
        .unwrap();
    let challenge = match next(&events, 15, |e| matches!(e, CoreEvent::LoginTwoFactor { .. } | CoreEvent::LoginError { .. })) {
        CoreEvent::LoginTwoFactor { challenge } => challenge,
        other => panic!("expected the second step, got {other:?}"),
    };
    assert!(!matches!(store.conn(), ConnState::Online), "no session before the code");

    // A wrong code: refused, the step stays.
    core.cmd_tx.send(Cmd::PasswordLoginVerify { base_url: base.clone(), challenge: challenge.clone(), code: "000000".into(), username: env("DISSONANCE_2FA_USER"), trust_device: false }).unwrap();
    match next(&events, 15, |e| matches!(e, CoreEvent::LoginError { .. } | CoreEvent::LoginStepGone { .. })) {
        CoreEvent::LoginError { message, .. } => println!("wrong code: {message}"),
        other => panic!("expected a refusal, got {other:?}"),
    }

    // The backup code signs in.
    core.cmd_tx.send(Cmd::PasswordLoginVerify { base_url: base.clone(), challenge, code: env("DISSONANCE_2FA_BACKUP"), username: env("DISSONANCE_2FA_USER"), trust_device: false }).unwrap();
    next(&events, 15, |e| matches!(e, CoreEvent::LoginFinished { ok: true }));
    let deadline = Instant::now() + Duration::from_secs(20);
    while !(matches!(store.conn(), ConnState::Online) && store.me().is_some()) {
        assert!(Instant::now() < deadline, "never came online");
        std::thread::sleep(Duration::from_millis(100));
    }
    println!("signed in as {:?}", store.me().map(|m| m.username));

    // The settings see it on, with one backup code fewer.
    core.cmd_tx.send(Cmd::LoadTwoFactor).unwrap();
    match next(&events, 15, |e| matches!(e, CoreEvent::TwoFactor(_))) {
        CoreEvent::TwoFactor(TwoFactorEvent::Status { enabled, backup_codes_left }) => {
            assert!(enabled);
            println!("backup codes left: {backup_codes_left}");
        }
        other => panic!("expected the status, got {other:?}"),
    }
}
